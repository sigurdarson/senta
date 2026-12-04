//! What the machine can hold (decision 0038): its memory, what each running variation uses, and how
//! many more variations fit while leaving room for the person's own work.

use std::collections::{BTreeSet, HashMap};

use sysinfo::{MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

const GIB: u64 = 1024 * 1024 * 1024;
/// Memory always left free for the person's other work: a quarter of the machine, and at least this.
const MIN_RESERVE: u64 = 2 * GIB;

#[derive(Debug)]
pub struct ResourceError(String);

impl std::fmt::Display for ResourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "could not read the machine's resources: {}", self.0)
    }
}

/// The machine's memory and processors, read now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    pub total_memory: u64,
    pub available_memory: u64,
    pub cpus: usize,
}

impl Machine {
    /// # Errors
    /// If the operating system will not report its memory.
    pub fn read() -> Result<Self, ResourceError> {
        let system = System::new_with_specifics(
            RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
        )
        .map_err(|error| ResourceError(error.to_string()))?;
        Ok(Self {
            total_memory: system.total_memory(),
            available_memory: system.available_memory(),
            cpus: std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
        })
    }

    /// Memory kept free for the person's own work.
    #[must_use]
    pub fn reserve(&self) -> u64 {
        (self.total_memory / 4).max(MIN_RESERVE)
    }

    /// How many more variations of `estimate` bytes each fit in available memory, after the reserve.
    #[must_use]
    pub fn room_for(&self, estimate: u64) -> u64 {
        if estimate == 0 {
            return 0;
        }
        self.available_memory.saturating_sub(self.reserve()) / estimate
    }
}

const MIB: u64 = 1024 * 1024;

/// How much memory one running variation is expected to need before it has been measured. Set from
/// the fixtures' development servers after their first page (Vite about 120 MB, Next.js about
/// 590 MB), with half again as headroom. A project the tool does not recognise is assumed to be large.
#[must_use]
pub fn estimate(framework: Option<crate::recipe::Framework>) -> u64 {
    match framework {
        Some(crate::recipe::Framework::Vite) => 180 * MIB,
        Some(crate::recipe::Framework::NextJs) => 900 * MIB,
        None => GIB,
    }
}

/// The memory a process tree holds now: its first process, every descendant, and any of `also` that
/// are still running, such as descendants that left the tree's group. Each process counts once.
///
/// # Errors
/// If the operating system will not report its processes.
pub fn tree_memory(leader: u32, also: &BTreeSet<u32>) -> Result<u64, ResourceError> {
    let mut system = System::new().map_err(|error| ResourceError(error.to_string()))?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, process) in system.processes() {
        if let Some(parent) = process.parent() {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut counted: BTreeSet<Pid> = BTreeSet::new();
    let mut pending: Vec<Pid> = std::iter::once(leader)
        .chain(also.iter().copied())
        .map(Pid::from_u32)
        .collect();
    while let Some(pid) = pending.pop() {
        if counted.insert(pid) {
            pending.extend(children.get(&pid).into_iter().flatten().copied());
        }
    }
    Ok(counted
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(sysinfo::Process::memory)
        .sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machine_reports_memory_and_processors() {
        let machine = Machine::read().unwrap();
        assert!(machine.total_memory > 0);
        assert!(machine.available_memory > 0 && machine.available_memory <= machine.total_memory);
        assert!(machine.cpus >= 1);
    }

    #[test]
    fn estimates_cover_the_measured_fixtures_with_headroom() {
        use crate::recipe::Framework;
        assert!(estimate(Some(Framework::Vite)) >= 120 * MIB * 3 / 2);
        assert!(estimate(Some(Framework::NextJs)) >= 590 * MIB * 3 / 2);
        assert!(
            estimate(None) >= estimate(Some(Framework::NextJs)),
            "unknown projects are assumed large"
        );
    }

    #[test]
    fn room_is_what_remains_after_the_reserve() {
        let machine = Machine {
            total_memory: 16 * GIB,
            available_memory: 10 * GIB,
            cpus: 8,
        };
        assert_eq!(machine.reserve(), 4 * GIB, "a quarter of 16 GiB");
        assert_eq!(machine.room_for(GIB), 6);
        assert_eq!(machine.room_for(4 * GIB), 1);
        assert_eq!(machine.room_for(0), 0);
        let small = Machine {
            total_memory: 4 * GIB,
            available_memory: 3 * GIB,
            cpus: 2,
        };
        assert_eq!(small.reserve(), 2 * GIB, "never less than 2 GiB");
        assert_eq!(small.room_for(GIB), 1);
        let full = Machine {
            total_memory: 16 * GIB,
            available_memory: GIB,
            cpus: 8,
        };
        assert_eq!(
            full.room_for(GIB),
            0,
            "nothing fits once the reserve is reached"
        );
    }

    fn sleeper_process() -> std::process::Child {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "resources::tests::sleeper", "--test-threads=1"])
            .env("SENTA_SLEEPER", "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    // Measures helper processes of its own, not the test process, whose tree other tests running at
    // the same time change.
    #[test]
    fn a_tree_counts_its_descendants_once() {
        let mut first = sleeper_process();
        let mut second = sleeper_process();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let alone = tree_memory(first.id(), &BTreeSet::new()).unwrap();
        let both = tree_memory(first.id(), &BTreeSet::from([second.id(), first.id()])).unwrap();
        for child in [&mut first, &mut second] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(alone > 0, "a running process uses memory");
        assert!(
            both > alone,
            "the other process's memory is added: {both} > {alone}"
        );
        assert!(
            both < alone * 3,
            "and a process listed twice is counted once: {both} < 3 x {alone}"
        );
    }

    #[test]
    fn sleeper() {
        if std::env::var_os("SENTA_SLEEPER").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
    }
}
