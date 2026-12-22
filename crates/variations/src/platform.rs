//! This crate's platform boundary: process groups and signals on macOS and Linux, job objects on
//! Windows, and reading the process table. Nothing else in the crate may assume an operating system.

use std::time::Duration;

use process_wrap::std::{ChildWrapper, CommandWrap, KillOnDrop};

/// `CREATE_NO_WINDOW`: the program gets a console nobody sees, and so does everything it starts.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// A command for `program`. The daemon has no console of its own, so Windows would otherwise open a
/// console window for each program it runs: seen by the person, and slower than running git itself
/// (decision 0067). Everything the daemon starts comes from here or goes through [`contain`].
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    command
}

/// Puts the command's whole process tree under one handle that can stop it as a unit. On Windows the
/// process starts suspended and is assigned to its job before it runs (finding 0029), and the job is
/// closed, ending every process in it, if the daemon dies.
pub fn contain(command: &mut CommandWrap) {
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    command
        .wrap(process_wrap::std::CreationFlags(NO_WINDOW))
        .wrap(process_wrap::std::JobObject);
    command.wrap(KillOnDrop);
}

/// Asks the tree to stop. Background processes on Windows cannot be asked, so there it does nothing
/// and the caller kills the job straight away.
pub fn request_stop(child: &dyn ChildWrapper) -> bool {
    #[cfg(unix)]
    {
        child.signal(rustix::process::Signal::TERM.as_raw()).is_ok()
    }
    #[cfg(windows)]
    {
        let _ = child;
        false
    }
}

/// How long to wait after asking before killing. Zero where asking is not possible.
pub fn grace(requested: Duration) -> Duration {
    if cfg!(windows) {
        Duration::ZERO
    } else {
        requested
    }
}

/// The current descendants of `root`, from the process table. A process that detaches into its own
/// group or session stays in this list, which is how escapees are found. Windows jobs already contain
/// every descendant, so there it returns nothing.
pub fn descendants(root: u32) -> Vec<u32> {
    #[cfg(unix)]
    {
        let Ok(out) = command("ps").args(["-A", "-o", "pid=,ppid="]).output() else {
            return vec![];
        };
        let table: Vec<(u32, u32)> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace().map(str::parse::<u32>);
                Some((parts.next()?.ok()?, parts.next()?.ok()?))
            })
            .collect();
        let mut found = vec![root];
        let mut index = 0;
        while let Some(&parent) = found.get(index) {
            found.extend(
                table
                    .iter()
                    .filter(|(_, ppid)| *ppid == parent)
                    .map(|(pid, _)| *pid),
            );
            index += 1;
        }
        found.remove(0);
        found
    }
    #[cfg(windows)]
    {
        let _ = root;
        vec![]
    }
}

/// Whether a process with this id exists.
pub fn is_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let exists = pid_of(pid).is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok());
        exists
            && command("ps")
                .args(["-o", "stat=", "-p", &pid.to_string()])
                .output()
                .is_ok_and(|out| {
                    let state = String::from_utf8_lossy(&out.stdout);
                    !state.trim().is_empty() && !state.trim_start().starts_with('Z')
                })
    }
    #[cfg(windows)]
    {
        command("tasklist")
            .args(["/NH", "/FI", &format!("PID eq {pid}")])
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
    }
}

/// Kills one process, for a descendant that escaped its group. Windows jobs need no such step.
pub fn kill(pid: u32) {
    #[cfg(unix)]
    if let Some(pid) = pid_of(pid) {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
    }
    #[cfg(windows)]
    let _ = pid;
}

/// Kills a whole process tree left behind by an earlier run of the daemon. On Windows the job usually
/// ended with that daemon; whatever remains is ended by its parent links.
pub fn kill_group(leader: u32) {
    #[cfg(unix)]
    if let Some(pid) = pid_of(leader) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    #[cfg(windows)]
    let _ = command("taskkill")
        .args(["/T", "/F", "/PID", &leader.to_string()])
        .output();
}

/// For tests: starts a process that leaves the caller's process group, as some development tools do
/// with their background helpers. Windows has no equivalent that escapes a job.
#[cfg(test)]
pub fn detach(command: &mut std::process::Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    let _ = command;
}

/// The command line of a running process, used to tell a leftover of ours from an unrelated process
/// that later reused the same id.
pub fn command_of(pid: u32) -> Option<String> {
    #[cfg(unix)]
    let out = command("ps")
        .args(["-o", "command=", "-p", &pid.to_string()])
        .output();
    #[cfg(windows)]
    let out = command("tasklist")
        .args(["/V", "/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
        .output();
    let text = String::from_utf8_lossy(&out.ok()?.stdout).trim().to_owned();
    (!text.is_empty() && !text.starts_with("INFO:")).then_some(text)
}

#[cfg(unix)]
fn pid_of(pid: u32) -> Option<rustix::process::Pid> {
    i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
}

/// A program found on the search path, and any arguments that must come before the caller's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub program: std::path::PathBuf,
    pub prefix: Vec<std::ffi::OsString>,
}

/// Finds a program by name on the search path, without a shell. On Windows, package managers are
/// often installed as command-script shims, which only a shell can run; the shim's real target is
/// read from it and run directly instead (finding 0029).
pub fn resolve_program(name: &str) -> Option<Resolved> {
    let dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map_or_else(Vec::new, |path| std::env::split_paths(&path).collect());
    resolve_in(&dirs, name, cfg!(windows))
}

/// The search behind `resolve_program`, with the folders and platform given, so it can be tested.
pub fn resolve_in(dirs: &[std::path::PathBuf], name: &str, windows: bool) -> Option<Resolved> {
    let direct = |path: std::path::PathBuf| Resolved {
        program: path,
        prefix: vec![],
    };
    for dir in dirs {
        if !windows {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(direct(candidate));
            }
            continue;
        }
        let exe = dir.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(direct(exe));
        }
        for extension in ["cmd", "bat"] {
            let shim = dir.join(format!("{name}.{extension}"));
            let Some(target) = std::fs::read_to_string(&shim)
                .ok()
                .and_then(|text| shim_target(&text))
            else {
                continue;
            };
            let target = dir.join(target);
            let extension = target
                .extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase());
            if matches!(extension.as_deref(), Some("js" | "cjs" | "mjs")) {
                let node = dir.join("node.exe");
                let program = if node.is_file() {
                    node
                } else {
                    std::path::PathBuf::from("node.exe")
                };
                return Some(Resolved {
                    program,
                    prefix: vec![target.into_os_string()],
                });
            }
            let with_exe = target.with_extension("exe");
            let program = if extension.as_deref() == Some("exe") || !with_exe.is_file() {
                target
            } else {
                with_exe
            };
            return Some(direct(program));
        }
    }
    None
}

/// The target a command-script shim made by npm runs: the last quoted path that starts at the
/// shim's own folder. Its folder separators are made to suit the platform reading it.
pub fn shim_target(text: &str) -> Option<String> {
    const MARKER: &str = "\"%dp0%\\";
    let start = text.rfind(MARKER)? + MARKER.len();
    let rest = &text[start..];
    let end = rest.find('"')?;
    let target: Vec<&str> = rest[..end]
        .split('\\')
        .filter(|part| !part.is_empty())
        .collect();
    (!target.is_empty()).then(|| target.join(std::path::MAIN_SEPARATOR_STR))
}

/// Makes a file readable and writable by its owner only, for files that may hold secrets. On
/// Windows, files in the user's own app-data folder are already private to that user, so it only
/// checks the file is there, as setting permissions does elsewhere.
pub fn restrict_to_owner(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
    }
    #[cfg(windows)]
    {
        std::fs::metadata(path).map(drop)
    }
}

/// For tests: whether a process ended because it was killed outright, rather than asked to stop. On
/// Windows every stop is outright.
#[cfg(test)]
pub fn was_killed_outright(status: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::process::ExitStatusExt::signal(&status)
            == Some(rustix::process::Signal::KILL.as_raw())
    }
    #[cfg(windows)]
    {
        !status.success()
    }
}

/// Whether only the owner can read the file. Always true on Windows, for the reason above.
#[cfg(test)]
pub fn is_owner_only(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o777 == 0o600)
    }
    #[cfg(windows)]
    {
        let _ = path;
        true
    }
}
