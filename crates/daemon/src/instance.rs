//! One daemon per data folder, and the connection file a client finds it by. See docs/decisions/0041.
//!
//! The daemon that holds the lock file owns the folder. The lock is released by the operating system
//! when that daemon exits, even if it is killed, so a lock that is held always means a live daemon.
//! The connection file is only a note of where that daemon listens. It is written once the daemon is
//! listening and removed when it stops. One left by a daemon that was killed is removed by the next
//! daemon as soon as it holds the lock, before anyone can be pointed to it.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use protocol::DaemonReady;

use crate::platform;

const LOCK_FILE: &str = "daemon.lock";
const CONNECTION_FILE: &str = "daemon.json";

/// How long to wait for a daemon that holds the lock to say where it listens. It writes the file
/// after recovering from an earlier run, which is usually quick but can take a while.
const WAIT_FOR_RUNNING: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);

/// The outcome of trying to own a data folder.
pub enum Claim {
    /// This process owns the folder and must serve it.
    Ours(Instance),
    /// Another daemon owns the folder and listens here.
    Running(DaemonReady),
}

/// Ownership of a data folder, held for as long as the daemon runs.
pub struct Instance {
    connection: PathBuf,
    // Dropped after the connection file is removed, so no client is pointed to a daemon that is gone.
    _lock: File,
}

/// Takes ownership of `data_dir`, or finds the daemon that already has it.
pub async fn claim(data_dir: &Path) -> Result<Claim, String> {
    let lock_path = data_dir.join(LOCK_FILE);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| format!("could not open {}: {e}", lock_path.display()))?;
    let connection = data_dir.join(CONNECTION_FILE);
    let deadline = tokio::time::Instant::now() + WAIT_FOR_RUNNING;
    loop {
        match lock.try_lock() {
            Ok(()) => {
                remove(&connection)?;
                return Ok(Claim::Ours(Instance {
                    connection,
                    _lock: lock,
                }));
            }
            Err(TryLockError::WouldBlock) => {
                if let Some(ready) = read(&connection) {
                    return Ok(Claim::Running(ready));
                }
            }
            Err(TryLockError::Error(e)) => {
                return Err(format!("could not lock {}: {e}", lock_path.display()));
            }
        }
        // The owner is still starting, or is stopping and about to release the lock.
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "another daemon owns {} but never said where it listens",
                data_dir.display()
            ));
        }
        tokio::time::sleep(POLL).await;
    }
}

impl Instance {
    /// Records where this daemon listens. The file is written whole under another name, readable by
    /// its owner only, then renamed into place, so a reader never sees it half written.
    pub fn publish(&self, ready: &DaemonReady) -> Result<(), String> {
        let encoded = serde_json::to_vec(ready).map_err(|e| format!("could not encode: {e}"))?;
        let partial = self.connection.with_extension("json.partial");
        remove(&partial)?;
        let written = platform::create_owner_only(&partial)
            .and_then(|mut file| file.write_all(&encoded).and_then(|()| file.sync_all()))
            .and_then(|()| std::fs::rename(&partial, &self.connection));
        written.map_err(|e| format!("could not write {}: {e}", self.connection.display()))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Err(error) = remove(&self.connection) {
            eprintln!("daemon: {error}");
        }
    }
}

fn read(path: &Path) -> Option<DaemonReady> {
    let text = std::fs::read(path).ok()?;
    serde_json::from_slice(&text).ok()
}

fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("could not remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::Token;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("senta-daemon-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ready(port: u16) -> DaemonReady {
        DaemonReady {
            port,
            token: Token("t".repeat(64)),
        }
    }

    fn ours(claim: Claim) -> Instance {
        match claim {
            Claim::Ours(instance) => instance,
            Claim::Running(_) => panic!("expected to own the folder"),
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_second_claim_finds_the_first_daemon() {
        let dir = TempDir::new("second-claim");
        let first = ours(claim(&dir.0).await.unwrap());
        first.publish(&ready(4321)).unwrap();
        match claim(&dir.0).await.unwrap() {
            Claim::Running(found) => assert_eq!(found, ready(4321)),
            Claim::Ours(_) => panic!("two daemons own the same folder"),
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stopped_daemon_leaves_no_connection_file_and_frees_the_folder() {
        let dir = TempDir::new("stopped");
        let first = ours(claim(&dir.0).await.unwrap());
        first.publish(&ready(4321)).unwrap();
        drop(first);
        assert!(!dir.0.join(CONNECTION_FILE).exists());
        ours(claim(&dir.0).await.unwrap());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_connection_file_left_by_a_killed_daemon_is_removed_by_the_next() {
        let dir = TempDir::new("stale");
        std::fs::write(
            dir.0.join(CONNECTION_FILE),
            b"{\"port\":1,\"token\":\"old\"}",
        )
        .unwrap();
        let _next = ours(claim(&dir.0).await.unwrap());
        assert!(!dir.0.join(CONNECTION_FILE).exists());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_connection_file_is_readable_by_its_owner_only_and_replaced_whole() {
        let dir = TempDir::new("owner-only");
        let instance = ours(claim(&dir.0).await.unwrap());
        instance.publish(&ready(1)).unwrap();
        instance.publish(&ready(2)).unwrap();
        let path = dir.0.join(CONNECTION_FILE);
        assert!(platform::is_owner_only(&path));
        assert_eq!(read(&path), Some(ready(2)));
        assert!(!path.with_extension("json.partial").exists());
    }
}
