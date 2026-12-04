//! Phase 2's exit test (decision 0039): every fixture starts, stops, and starts again, several times
//! in a row, from nothing to a running variation and back, leaving no process, port, copy, or git
//! record behind. It works on this repository's own fixtures, in copies made from its HEAD.

#[cfg(test)]
mod exit {
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use variations::{Limits, Store, launch, teardown};

    const CYCLES: usize = 3;

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }

    /// Git's own list of this repository's worktrees.
    fn worktrees(repo: &Path) -> String {
        let mut git = Command::new("git");
        for variable in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
        ] {
            git.env_remove(variable);
        }
        let out = git
            .current_dir(repo)
            .args(["worktree", "list", "--porcelain"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    struct Data(PathBuf);

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cycle_fixture(fixture: &str) {
        let repo = repo();
        let data =
            Data(std::env::temp_dir().join(format!("senta-exit-{fixture}-{}", std::process::id())));
        std::fs::create_dir_all(&data.0).unwrap();
        let store = Store::open(&data.0.join("state.sqlite")).unwrap();
        let copies = data.0.join("copies");
        let project = Path::new("fixtures").join(fixture);
        for cycle in 1..=CYCLES {
            let started = Instant::now();
            let variation = launch(&store, &copies, &repo, &project, "HEAD", Limits::default())
                .unwrap_or_else(|error| panic!("{fixture} cycle {cycle}: launch failed: {error}"));
            let (copy, port, id) = (
                variation.copy.path.clone(),
                variation.port,
                variation.id().to_owned(),
            );
            let timings = variation.timings;
            let down = teardown(&store, &copies, variation, Duration::from_secs(5)).unwrap_or_else(
                |error| panic!("{fixture} cycle {cycle}: teardown failed: {error}"),
            );
            println!(
                "{fixture} cycle {cycle}: copy {} ms, env {} ms, install {} ms, ready {} ms, stop {} ms, escaped {}, total {} ms",
                timings.copy.as_millis(),
                timings.env.as_millis(),
                timings.install.as_millis(),
                timings.ready.as_millis(),
                down.took.as_millis(),
                down.stopped.escaped.len(),
                started.elapsed().as_millis()
            );
            assert_eq!(
                down.stopped.survivors,
                Vec::<u32>::new(),
                "{fixture} cycle {cycle}: processes survived"
            );
            assert!(
                TcpListener::bind(("127.0.0.1", port)).is_ok(),
                "{fixture} cycle {cycle}: port {port} still in use"
            );
            assert!(
                !copy.exists(),
                "{fixture} cycle {cycle}: copy {} still exists",
                copy.display()
            );
            assert!(
                !worktrees(&repo).contains(&id),
                "{fixture} cycle {cycle}: git still records the copy"
            );
            assert_eq!(
                store.copies().unwrap(),
                Vec::new(),
                "{fixture} cycle {cycle}: the store still records a copy"
            );
            assert_eq!(
                store.processes().unwrap(),
                Vec::new(),
                "{fixture} cycle {cycle}: the store still records a process"
            );
        }
    }

    #[test]
    fn vite_fixture_starts_stops_and_restarts_cleanly() {
        cycle_fixture("vite-react");
    }

    #[test]
    fn next_fixture_starts_stops_and_restarts_cleanly() {
        cycle_fixture("next-app");
    }
}
