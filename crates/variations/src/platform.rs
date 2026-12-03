//! This crate's platform boundary: process groups and signals on macOS and Linux, job objects on
//! Windows, and reading the process table. Nothing else in the crate may assume an operating system.

use std::time::Duration;

use process_wrap::std::{ChildWrapper, CommandWrap, KillOnDrop};

/// Puts the command's whole process tree under one handle that can stop it as a unit. On Windows the
/// process starts suspended and is assigned to its job before it runs (finding 0029), and the job is
/// closed, ending every process in it, if the daemon dies.
pub fn contain(command: &mut CommandWrap) {
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(process_wrap::std::JobObject);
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
        let Ok(out) = std::process::Command::new("ps")
            .args(["-A", "-o", "pid=,ppid="])
            .output()
        else {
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
            && std::process::Command::new("ps")
                .args(["-o", "stat=", "-p", &pid.to_string()])
                .output()
                .is_ok_and(|out| {
                    let state = String::from_utf8_lossy(&out.stdout);
                    !state.trim().is_empty() && !state.trim_start().starts_with('Z')
                })
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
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
    let _ = std::process::Command::new("taskkill")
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
    let out = std::process::Command::new("ps")
        .args(["-o", "command=", "-p", &pid.to_string()])
        .output();
    #[cfg(windows)]
    let out = std::process::Command::new("tasklist")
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
