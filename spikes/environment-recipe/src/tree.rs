//! Starting a process so that its whole tree can be stopped later, per platform.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

pub struct Tree {
    pub child: Child,
    /// Every descendant seen while running, whatever process group or session it moved to.
    seen: std::collections::BTreeSet<u32>,
    #[cfg(windows)]
    job: Option<win32job::Job>,
}

pub struct Stopped {
    /// Whether the tree had to be killed after not stopping on request in time.
    pub forced: bool,
    /// Processes of the tree still alive after stopping. Must be empty.
    pub survivors: Vec<String>,
}

#[cfg(unix)]
pub fn spawn(mut command: Command) -> std::io::Result<Tree> {
    use std::os::unix::process::CommandExt;
    // A new process group, led by the child, so the whole tree can be signalled at once.
    command.process_group(0);
    Ok(Tree { child: command.spawn()?, seen: Default::default() })
}

#[cfg(unix)]
pub fn stop(mut tree: Tree, grace: Duration) -> Stopped {
    use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
    let group = Pid::from_child(&tree.child);
    let alive = |tree: &mut Tree| {
        // Reap our direct child so it does not linger as a zombie in the group.
        let _ = tree.child.try_wait();
        test_kill_process_group(group).is_ok()
    };
    let _ = kill_process_group(group, Signal::TERM);
    let deadline = Instant::now() + grace;
    while alive(&mut tree) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let forced = alive(&mut tree);
    if forced {
        let _ = kill_process_group(group, Signal::KILL);
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive(&mut tree) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = tree.child.wait();
    std::thread::sleep(Duration::from_millis(200));
    let mut survivors = escaped(&tree.seen);
    if test_kill_process_group(group).is_ok() {
        survivors.push(format!("process group {}", group.as_raw_nonzero()));
    }
    Stopped { forced, survivors }
}

#[cfg(windows)]
pub fn spawn(mut command: Command) -> std::io::Result<Tree> {
    use std::os::windows::io::AsRawHandle;
    let mut info = win32job::ExtendedLimitInfo::new();
    info.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&info).map_err(std::io::Error::other)?;
    let child = command.spawn()?;
    // Assigned right after spawning. A grandchild started in between would escape the job; the
    // finding notes this race.
    job.assign_process(child.as_raw_handle() as isize).map_err(std::io::Error::other)?;
    Ok(Tree { child, seen: Default::default(), job: Some(job) })
}

#[cfg(windows)]
pub fn stop(mut tree: Tree, _grace: Duration) -> Stopped {
    // Console-less processes on Windows cannot be asked to stop with a signal. Closing the job,
    // created with kill-on-close, terminates every process in it.
    let pids = tree
        .job
        .as_ref()
        .and_then(|job| job.query_process_id_list().ok())
        .unwrap_or_default();
    drop(tree.job.take());
    let _ = tree.child.wait();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut survivors = alive_pids(&pids);
    while !survivors.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        survivors = alive_pids(&pids);
    }
    Stopped { forced: true, survivors }
}

#[cfg(windows)]
fn alive_pids(pids: &[usize]) -> Vec<String> {
    pids.iter()
        .filter(|pid| {
            Command::new("tasklist")
                .args(["/NH", "/FI", &format!("PID eq {pid}")])
                .output()
                .map(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
                .unwrap_or(false)
        })
        .map(|pid| format!("pid {pid}"))
        .collect()
}

/// How to run pnpm. On Windows it is installed as a .cmd shim, which only a shell can run.
pub fn pnpm(args: &[&str]) -> Command {
    if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.arg("/C").arg("pnpm").args(args);
        command
    } else {
        let mut command = Command::new("pnpm");
        command.args(args);
        command
    }
}

impl Tree {
    /// Records the current descendants of the child, so escapees can be checked after stopping.
    pub fn observe(&mut self) {
        let root = self.child.id();
        self.seen.extend(descendants(root));
    }
}

/// Descendants of `root`, from the process table. Unix uses ps; Windows relies on the job instead.
#[cfg(unix)]
fn descendants(root: u32) -> Vec<u32> {
    let Ok(out) = Command::new("ps").args(["-A", "-o", "pid=,ppid="]).output() else {
        return vec![];
    };
    let table: Vec<(u32, u32)> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace().map(|n| n.parse::<u32>());
            Some((parts.next()?.ok()?, parts.next()?.ok()?))
        })
        .collect();
    let mut found = vec![root];
    let mut index = 0;
    while index < found.len() {
        let parent = found[index];
        found.extend(table.iter().filter(|(_, ppid)| *ppid == parent).map(|(pid, _)| *pid));
        index += 1;
    }
    found
}

#[cfg(windows)]
fn descendants(_root: u32) -> Vec<u32> {
    vec![]
}

/// Recorded descendants that are still alive.
#[cfg(unix)]
fn escaped(seen: &std::collections::BTreeSet<u32>) -> Vec<String> {
    use rustix::process::{Pid, test_kill_process};
    seen.iter()
        .filter(|pid| Pid::from_raw(**pid as i32).is_some_and(|pid| test_kill_process(pid).is_ok()))
        .map(|pid| {
            let name = Command::new("ps")
                .args(["-o", "command=", "-p", &pid.to_string()])
                .output()
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
                .unwrap_or_default();
            format!("pid {pid} ({name})")
        })
        .collect()
}
