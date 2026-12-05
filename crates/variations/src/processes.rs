//! Process trees the daemon starts in a copy, and stops as a whole (decision 0034).
//!
//! Each tree is contained by the platform: a process group on macOS and Linux, a job object on
//! Windows. A group does not hold a descendant that detaches into its own group or session, so the
//! daemon also records every descendant it sees and stops any that outlive their group (finding 0029).
//! Every process in a tree also carries a marker in its environment, which children inherit even
//! when they detach. After a stop, any process still carrying the tree's marker is stopped too: this
//! catches helpers started during shutdown that leave the group and are orphaned before they could
//! be seen, such as the telemetry uploader Next.js starts. Every tree is recorded in the store while
//! it runs, so a tree left by a crashed daemon is stopped on the next start.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use process_wrap::std::{ChildWrapper, CommandWrap};

use crate::platform;
use crate::store::{ProcessRecord, Store, StoreError};

/// What to run: a program with arguments, in a folder, with extra environment values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub dir: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

#[derive(Debug)]
pub enum ProcessError {
    Store(StoreError),
    Start(std::io::Error),
    Random(getrandom::Error),
}

impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(f, "{error}"),
            Self::Start(error) => write!(f, "could not start the process: {error}"),
            Self::Random(error) => write!(f, "could not create an identifier: {error}"),
        }
    }
}

impl From<StoreError> for ProcessError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// The standard input and output of a tree's first process, for a program the daemon talks to, such
/// as an agent. Its error output is still discarded until transcripts can redact it.
#[derive(Debug)]
pub struct Pipes {
    pub stdin: std::process::ChildStdin,
    pub stdout: std::process::ChildStdout,
}

/// A running tree.
#[derive(Debug)]
pub struct Running {
    id: String,
    child: Box<dyn ChildWrapper>,
    seen: BTreeSet<u32>,
}

impl Running {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The tree's first process.
    #[must_use]
    pub fn leader(&self) -> u32 {
        self.child.id()
    }

    /// Records the tree's current descendants. Call it regularly, so that a descendant which later
    /// detaches from the group is still known when the tree is stopped.
    pub fn observe(&mut self) {
        self.seen.extend(platform::descendants(self.child.id()));
    }

    /// The memory the whole tree holds now, including descendants that left its group.
    ///
    /// # Errors
    /// If the operating system will not report its processes.
    pub fn memory(&self) -> Result<u64, crate::resources::ResourceError> {
        crate::resources::tree_memory(self.child.id(), &self.seen)
    }

    /// Whether the tree's first process has exited.
    pub fn has_exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

/// How a stop went.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stopped {
    /// The tree did not stop when asked within the grace period, and was killed.
    pub forced: bool,
    /// Descendants that had left the tree's group and were stopped one by one.
    pub escaped: Vec<u32>,
    /// Processes still alive afterwards. Must be empty; anything here is a leak to report.
    pub survivors: Vec<u32>,
    /// How the tree's first process ended, if that could be read.
    pub exit: Option<std::process::ExitStatus>,
}

/// The environment variable that marks every process of a tree with the tree's id.
pub(crate) const MARKER: &str = "SENTA_PROCESS_TREE";

/// Processes whose environment carries `id` as the tree marker. Only the marker is compared; no
/// other value from any process's environment is kept or shown.
pub(crate) fn marked_processes(id: &str) -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut system) = System::new() else {
        return vec![];
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
    );
    let wanted = format!("{MARKER}={id}");
    let me = std::process::id();
    system
        .processes()
        .iter()
        .filter(|(pid, process)| {
            pid.as_u32() != me && process.environ().iter().any(|entry| *entry == *wanted)
        })
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

/// Stops what a tree left behind once its first process is gone: descendants that were seen and
/// are still alive, which had left the tree's group, and any process carrying the tree's marker.
/// Returns the processes it stopped, and those still alive afterwards, which must be none.
pub(crate) fn sweep(id: &str, seen: &BTreeSet<u32>) -> (Vec<u32>, Vec<u32>) {
    // A detached descendant outlives its group; the recorded ids catch it.
    let deadline = Instant::now() + AFTER_KILL;
    let mut alive: Vec<u32> = seen
        .iter()
        .copied()
        .filter(|pid| platform::is_alive(*pid))
        .collect();
    for pid in &alive {
        platform::kill(*pid);
    }
    // A helper started during shutdown may have left the group and been orphaned before it was
    // ever seen; its inherited marker still identifies it.
    for pid in marked_processes(id) {
        if !alive.contains(&pid) {
            platform::kill(pid);
            alive.push(pid);
        }
    }
    let escaped = alive.clone();
    while !alive.is_empty() && Instant::now() < deadline {
        std::thread::sleep(POLL);
        alive.retain(|pid| platform::is_alive(*pid));
    }
    (escaped, alive)
}

pub struct Processes<'a> {
    store: &'a Store,
}

const POLL: Duration = Duration::from_millis(20);
const AFTER_KILL: Duration = Duration::from_secs(2);

impl<'a> Processes<'a> {
    #[must_use]
    pub fn new(store: &'a Store) -> Self {
        Self { store }
    }

    /// Records a tree started some other way, such as a terminal, so recovery can find it.
    pub(crate) fn store_process(&self, record: &ProcessRecord) -> Result<(), ProcessError> {
        Ok(self.store.insert_process(record)?)
    }

    pub(crate) fn forget_process(&self, id: &str) -> Result<(), ProcessError> {
        Ok(self.store.delete_process(id)?)
    }

    /// Starts `spec` as a contained tree and records it.
    ///
    /// # Errors
    /// If the process cannot be started or recorded. A tree that started is stopped again.
    pub fn start(&self, spec: &Spec) -> Result<Running, ProcessError> {
        self.spawn(spec, false)
    }

    /// Starts `spec` as a contained tree, like [`Self::start`], with its standard input and output
    /// connected to the daemon.
    ///
    /// # Errors
    /// If the process cannot be started or recorded. A tree that started is stopped again.
    pub fn start_piped(&self, spec: &Spec) -> Result<(Running, Pipes), ProcessError> {
        let mut running = self.spawn(spec, true)?;
        let stdin = running.child.stdin().take();
        let stdout = running.child.stdout().take();
        if let (Some(stdin), Some(stdout)) = (stdin, stdout) {
            return Ok((running, Pipes { stdin, stdout }));
        }
        let _ = self.stop(running, Duration::ZERO);
        Err(ProcessError::Start(std::io::Error::other(
            "the process started without pipes",
        )))
    }

    fn spawn(&self, spec: &Spec, piped: bool) -> Result<Running, ProcessError> {
        let id = new_id()?;
        let io = || {
            if piped {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            }
        };
        let mut command = CommandWrap::with_new(&spec.program, |command| {
            // Output is discarded until transcripts arrive in Phase 3, where it must be redacted
            // before it is shown or stored, since development servers can print environment values.
            command
                .args(&spec.args)
                .current_dir(&spec.dir)
                .stdin(io())
                .stdout(io())
                .stderr(std::process::Stdio::null());
            for (key, value) in &spec.env {
                command.env(key, value);
            }
            command.env(MARKER, &id);
        });
        platform::contain(&mut command);
        let child = command.spawn().map_err(ProcessError::Start)?;
        let mut running = Running {
            id,
            child,
            seen: BTreeSet::new(),
        };
        let record = ProcessRecord {
            id: running.id.clone(),
            leader: running.leader(),
            program: program_name(&spec.program),
            started_at_ms: now_ms(),
        };
        if let Err(error) = self.store.insert_process(&record) {
            let _ = running.child.kill();
            return Err(error.into());
        }
        Ok(running)
    }

    /// Stops the whole tree: asks it to stop, waits up to `grace`, then kills it, then stops any
    /// descendant that escaped the group. With no grace it is killed without being asked. The tree
    /// is forgotten afterwards.
    ///
    /// # Errors
    /// If the record cannot be removed from the store. The tree is stopped regardless.
    pub fn stop(&self, mut running: Running, grace: Duration) -> Result<Stopped, ProcessError> {
        running.observe();
        let mut stopped = Stopped::default();
        let grace = platform::grace(grace);
        // No grace means kill at once. Asking first would let a quick process exit on its own,
        // and the outcome would depend on timing.
        let asked = !grace.is_zero() && platform::request_stop(running.child.as_ref());
        let deadline = Instant::now() + grace;
        while asked && !running.has_exited() && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        if !running.has_exited() {
            stopped.forced = true;
            let _ = running.child.kill();
        }
        stopped.exit = running.child.wait().ok();
        (stopped.escaped, stopped.survivors) = sweep(&running.id, &running.seen);
        self.store.delete_process(&running.id)?;
        Ok(stopped)
    }

    /// Runs `spec` to completion, such as an install step, and returns how it ended. A run that takes
    /// longer than `timeout` is stopped and reported as timed out.
    ///
    /// # Errors
    /// If it cannot be started or recorded.
    pub fn run(
        &self,
        spec: &Spec,
        timeout: Duration,
    ) -> Result<Option<std::process::ExitStatus>, ProcessError> {
        let mut running = self.start(spec)?;
        let deadline = Instant::now() + timeout;
        while !running.has_exited() && Instant::now() < deadline {
            running.observe();
            std::thread::sleep(Duration::from_millis(50));
        }
        let finished = running.has_exited();
        let stopped = self.stop(running, Duration::ZERO)?;
        Ok(if finished { stopped.exit } else { None })
    }

    /// Stops every tree an earlier run of the daemon left recorded, checking first that the process
    /// is still ours rather than an unrelated one that reused the id. Returns how many it stopped.
    ///
    /// # Errors
    /// If the store cannot be read or written.
    pub fn recover(&self) -> Result<usize, ProcessError> {
        let mut stopped = 0;
        for record in self.store.processes()? {
            let ours = platform::is_alive(record.leader)
                && platform::command_of(record.leader)
                    .is_some_and(|command| command.contains(&record.program));
            if ours {
                platform::kill_group(record.leader);
                stopped += 1;
            }
            self.store.delete_process(&record.id)?;
        }
        Ok(stopped)
    }
}

pub(crate) fn program_name(program: &Path) -> String {
    program.file_stem().map_or_else(
        || program.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub(crate) fn new_id() -> Result<String, ProcessError> {
    crate::id::random_hex::<6>().map_err(ProcessError::Random)
}

pub(crate) fn now_ms() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    // The test program itself serves as the processes under test, so no shell is involved and the
    // same tests run on every platform. With HELPER set, the `helper` test below acts out a role.
    const HELPER: &str = "SENTA_PROCESS_HELPER";
    const PIDS: &str = "SENTA_PROCESS_PIDS";

    fn helper_command(role: &str, pids: &Path) -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "processes::tests::helper",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(HELPER, role)
            .env(PIDS, pids)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command
    }

    fn record_pid(pids: &Path) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(pids)
            .unwrap();
        writeln!(file, "{}", std::process::id()).unwrap();
    }

    #[test]
    fn helper() {
        let Ok(role) = std::env::var(HELPER) else {
            return;
        };
        let pids = PathBuf::from(std::env::var(PIDS).unwrap());
        record_pid(&pids);
        let child = match role.as_str() {
            "tree" => Some(helper_command("sleep", &pids).spawn().unwrap()),
            "detach" => {
                let mut command = helper_command("sleep", &pids);
                platform::detach(&mut command);
                Some(command.spawn().unwrap())
            }
            "orphan" => {
                // Starts a detached child and exits at once, as a shutdown helper's parent does.
                let mut command = helper_command("sleep", &pids);
                platform::detach(&mut command);
                drop(command.spawn().unwrap());
                std::process::exit(0);
            }
            _ => None,
        };
        std::thread::sleep(Duration::from_secs(30));
        if let Some(mut child) = child {
            let _ = child.wait();
        }
    }

    fn spec(role: &str, pids: &Path) -> Spec {
        let command = helper_command(role, pids);
        Spec {
            program: std::env::current_exe().unwrap(),
            args: command.get_args().map(OsString::from).collect(),
            dir: std::env::current_dir().unwrap(),
            env: vec![(HELPER.into(), role.into()), (PIDS.into(), pids.into())],
        }
    }

    fn wait_for_pids(pids: &Path, count: usize) -> Vec<u32> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let found: Vec<u32> = std::fs::read_to_string(pids)
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.trim().parse().ok())
                .collect();
            if found.len() >= count || Instant::now() > deadline {
                return found;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn setup(name: &str) -> (TempDir, Store) {
        let dir = TempDir::new(name);
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        (dir, store)
    }

    fn assert_all_gone(pids: &[u32]) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut alive: Vec<u32> = pids.to_vec();
        while !alive.is_empty() && Instant::now() < deadline {
            alive.retain(|pid| platform::is_alive(*pid));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(alive, Vec::<u32>::new(), "processes still alive");
    }

    #[test]
    fn stopping_ends_the_whole_tree_and_forgets_it() {
        let (dir, store) = setup("process-tree");
        let pids = dir.path().join("pids");
        let processes = Processes::new(&store);
        let running = processes.start(&spec("tree", &pids)).unwrap();
        let tree = wait_for_pids(&pids, 2);
        assert_eq!(tree.len(), 2, "the helper and its child both started");
        assert_eq!(store.processes().unwrap().len(), 1);

        let stopped = processes.stop(running, Duration::from_secs(5)).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert_all_gone(&tree);
        assert_eq!(store.processes().unwrap(), Vec::new());
    }

    #[test]
    fn stopping_also_ends_a_descendant_that_left_the_group() {
        let (dir, store) = setup("process-detach");
        let pids = dir.path().join("pids");
        let processes = Processes::new(&store);
        let mut running = processes.start(&spec("detach", &pids)).unwrap();
        let tree = wait_for_pids(&pids, 2);
        assert_eq!(tree.len(), 2);
        running.observe();

        let stopped = processes.stop(running, Duration::from_secs(5)).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert_all_gone(&tree);
    }

    #[test]
    fn stopping_also_ends_a_helper_orphaned_before_it_was_seen() {
        let (dir, store) = setup("process-orphan");
        let pids = dir.path().join("pids");
        let processes = Processes::new(&store);
        let mut running = processes.start(&spec("orphan", &pids)).unwrap();
        let both = wait_for_pids(&pids, 2);
        assert_eq!(
            both.len(),
            2,
            "the helper and its detached child both started"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !running.has_exited() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        // No observe(): the child was orphaned before anything could see it.
        let stopped = processes.stop(running, Duration::from_secs(5)).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert_all_gone(&both);
    }

    #[test]
    fn a_tree_that_does_not_stop_in_time_is_killed() {
        let (dir, store) = setup("process-forced");
        let pids = dir.path().join("pids");
        let processes = Processes::new(&store);
        let running = processes.start(&spec("tree", &pids)).unwrap();
        let tree = wait_for_pids(&pids, 2);

        let stopped = processes.stop(running, Duration::ZERO).unwrap();
        assert!(stopped.forced);
        // Killed outright, never asked first: asking would let it end on its own, depending on timing.
        assert!(
            stopped.exit.is_some_and(platform::was_killed_outright),
            "ended with {:?}",
            stopped.exit
        );
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert_all_gone(&tree);
    }

    #[test]
    fn recovery_stops_a_tree_a_crashed_daemon_left_running() {
        let (dir, store) = setup("process-recover");
        let pids = dir.path().join("pids");
        let processes = Processes::new(&store);
        let running = processes.start(&spec("tree", &pids)).unwrap();
        let tree = wait_for_pids(&pids, 2);
        // As if the daemon died: nothing stops the tree, and its record stays behind.
        std::mem::forget(running);

        assert_eq!(processes.recover().unwrap(), 1);
        assert_all_gone(&tree);
        assert_eq!(store.processes().unwrap(), Vec::new());
    }

    #[test]
    fn recovery_leaves_alone_a_process_that_reused_the_id() {
        let (_dir, store) = setup("process-reused");
        store
            .insert_process(&ProcessRecord {
                id: "old".into(),
                leader: std::process::id(),
                program: "a-program-that-is-not-running".into(),
                started_at_ms: 0,
            })
            .unwrap();
        assert_eq!(Processes::new(&store).recover().unwrap(), 0);
        assert!(
            platform::is_alive(std::process::id()),
            "this process was not touched"
        );
        assert_eq!(store.processes().unwrap(), Vec::new());
    }
}
