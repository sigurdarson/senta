//! Spike 1: prepare and run a fixture project in a fresh isolated working copy from a recipe,
//! repeatedly, and check that stopping leaves no process, port, or file behind.
//!
//! Usage: environment-recipe-spike <fixture> <cycles> <port>

mod tree;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Recipe {
    fixture: &'static str,
    /// The dev server, run with Node directly, given the port.
    start: fn(u16) -> Vec<String>,
}

const RECIPES: &[Recipe] = &[
    Recipe {
        fixture: "vite-react",
        start: |port| {
            vec![
                "node_modules/vite/bin/vite.js".into(),
                "--host".into(),
                "127.0.0.1".into(),
                "--port".into(),
                port.to_string(),
                "--strictPort".into(),
            ]
        },
    },
    Recipe {
        fixture: "next-app",
        start: |port| {
            vec![
                "node_modules/next/dist/bin/next".into(),
                "dev".into(),
                "-H".into(),
                "127.0.0.1".into(),
                "-p".into(),
                port.to_string(),
            ]
        },
    },
];

const READY_TIMEOUT: Duration = Duration::from_secs(120);
const STOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Cycle {
    worktree_ms: u128,
    install_ms: u128,
    ready_ms: u128,
    stop_ms: u128,
    forced: bool,
    problems: Vec<String>,
}

fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{what} failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// Git in the repository. On Windows, long paths must be allowed explicitly, or deep dependency
/// folders such as those Next.js installs cannot be deleted (paths over 260 characters).
fn git(repo: &Path) -> Command {
    let mut command = Command::new("git");
    command.current_dir(repo);
    if cfg!(windows) {
        command.args(["-c", "core.longpaths=true"]);
    }
    command
}

fn http_ok(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    if stream
        .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut head = [0_u8; 16];
    stream.read(&mut head).is_ok_and(|n| head[..n].starts_with(b"HTTP/1.1 200"))
}

fn port_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn cycle(repo: &Path, recipe: &Recipe, index: usize, port: u16) -> Cycle {
    let mut result = Cycle::default();
    let copy = std::env::temp_dir().join(format!("senta-spike-{}-{index}", std::process::id()));
    let project = copy.join("fixtures").join(recipe.fixture);

    let started = Instant::now();
    if let Err(e) = run(
        git(repo)
            .args(["worktree", "add", "--detach", "--quiet"])
            .arg(&copy)
            .arg("HEAD"),
        "git worktree add",
    ) {
        result.problems.push(e);
        return result;
    }
    result.worktree_ms = started.elapsed().as_millis();

    let started = Instant::now();
    let prepared = std::fs::copy(project.join(".env.example"), project.join(".env.local"))
        .map_err(|e| format!("copy env: {e}"))
        .and_then(|_| {
            run(
                tree::pnpm(&["install", "--frozen-lockfile", "--prefer-offline"]).current_dir(&project),
                "pnpm install",
            )
        });
    result.install_ms = started.elapsed().as_millis();

    if let Err(e) = prepared {
        result.problems.push(e);
    } else {
        let mut command = Command::new("node");
        command
            .current_dir(&project)
            .args((recipe.start)(port))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let started = Instant::now();
        match tree::spawn(command) {
            Err(e) => result.problems.push(format!("start: {e}")),
            Ok(mut running) => {
                let deadline = started + READY_TIMEOUT;
                while !http_ok(port) && Instant::now() < deadline {
                    running.observe();
                    std::thread::sleep(Duration::from_millis(100));
                }
                result.ready_ms = started.elapsed().as_millis();
                // Dev servers may start helpers after the first page; keep watching briefly.
                for _ in 0..10 {
                    running.observe();
                    std::thread::sleep(Duration::from_millis(100));
                }
                if Instant::now() >= deadline {
                    result.problems.push("not ready in time".into());
                }
                let stopping = Instant::now();
                let stopped = tree::stop(running, STOP_GRACE);
                result.stop_ms = stopping.elapsed().as_millis();
                result.forced = stopped.forced;
                for survivor in stopped.survivors {
                    result.problems.push(format!("survived stopping: {survivor}"));
                }
                if !port_free(port) {
                    result.problems.push(format!("port {port} still in use"));
                }
            }
        }
    }

    if let Err(e) = run(
        git(repo)
            .args(["worktree", "remove", "--force"])
            .arg(&copy),
        "git worktree remove",
    ) {
        result.problems.push(e);
    }
    if copy.exists() {
        result.problems.push(format!("{} still exists", copy.display()));
        let _ = std::fs::remove_dir_all(&copy);
    }
    let _ = run(Command::new("git").current_dir(repo).args(["worktree", "prune"]), "git worktree prune");
    result
}

fn summary(name: &str, mut values: Vec<u128>) -> String {
    values.sort_unstable();
    if values.is_empty() {
        return format!("{name}: no data");
    }
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    format!("{name}: median {} ms, p90 {} ms, max {} ms", at(0.5), at(0.9), values[values.len() - 1])
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fixture = args.first().map(String::as_str).unwrap_or("vite-react");
    let cycles: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(5);
    let port: u16 = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(41_000);
    let Some(recipe) = RECIPES.iter().find(|r| r.fixture == fixture) else {
        eprintln!("unknown fixture {fixture}");
        std::process::exit(2);
    };
    let repo: PathBuf = std::env::current_dir().expect("current directory");

    let mut results = Vec::new();
    for index in 1..=cycles {
        let result = cycle(&repo, recipe, index, port);
        println!(
            "{fixture} cycle {index}/{cycles}: worktree {} ms, install {} ms, ready {} ms, stop {} ms{}{}",
            result.worktree_ms,
            result.install_ms,
            result.ready_ms,
            result.stop_ms,
            if result.forced { ", forced" } else { "" },
            if result.problems.is_empty() { String::new() } else { format!(", PROBLEMS: {}", result.problems.join("; ")) }
        );
        results.push(result);
    }
    let failed = results.iter().filter(|r| !r.problems.is_empty()).count();
    let forced = results.iter().filter(|r| r.forced).count();
    println!("== {fixture} on {}: {cycles} cycles, {failed} with problems, {forced} forced stops", std::env::consts::OS);
    println!("   {}", summary("worktree", results.iter().map(|r| r.worktree_ms).collect()));
    println!("   {}", summary("install", results.iter().map(|r| r.install_ms).collect()));
    println!("   {}", summary("ready", results.iter().map(|r| r.ready_ms).collect()));
    println!("   {}", summary("stop", results.iter().map(|r| r.stop_ms).collect()));
    if failed > 0 {
        std::process::exit(1);
    }
}
