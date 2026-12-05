//! Isolated working copies of a repository, made with git worktree and owned by the daemon.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::git;
use crate::store::{CopyRecord, CopyState, Store, StoreError};

#[derive(Debug)]
pub enum CopyError {
    Store(StoreError),
    Git(String),
    Io(std::io::Error),
    Random(getrandom::Error),
    NotFound(String),
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(f, "{error}"),
            Self::Git(message) => write!(f, "{message}"),
            Self::Io(error) => write!(f, "file system: {error}"),
            Self::Random(error) => write!(f, "could not create an identifier: {error}"),
            Self::NotFound(id) => write!(f, "no copy with id {id}"),
        }
    }
}

impl From<StoreError> for CopyError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<std::io::Error> for CopyError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// What recovery found and cleaned up on start.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recovery {
    /// Copies whose creation or removal was interrupted, now removed.
    pub finished_interrupted: usize,
    /// Records whose copy no longer existed on disk, now forgotten.
    pub forgot_missing: usize,
    /// Folders in the copies folder that no record owned, now deleted.
    pub deleted_unrecorded: usize,
}

impl Recovery {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The copies the daemon owns, kept in one folder and recorded in the store.
pub struct Copies<'a> {
    store: &'a Store,
    dir: PathBuf,
}

const ID_BYTES: usize = 6;

impl<'a> Copies<'a> {
    /// Copies live in `dir`, which the daemon owns. Anything else in it is removed by recovery.
    #[must_use]
    pub fn new(store: &'a Store, dir: PathBuf) -> Self {
        Self { store, dir }
    }

    /// Makes a fresh copy of `repo` at `base`, records it, and returns its record.
    ///
    /// # Errors
    /// If the copy cannot be made or recorded. Anything made so far is removed again.
    pub fn create(&self, repo: &Path, base: &str) -> Result<CopyRecord, CopyError> {
        std::fs::create_dir_all(&self.dir)?;
        let id = new_id()?;
        let mut record = CopyRecord {
            path: self.dir.join(&id),
            id,
            repo: repo.to_path_buf(),
            base: base.to_owned(),
            state: CopyState::Creating,
            created_at_ms: now_ms(),
        };
        self.store.insert_copy(&record)?;
        let path = record.path.to_string_lossy().into_owned();
        if let Err(error) = git::run(
            repo,
            &["worktree", "add", "--detach", "--quiet", &path, base],
        ) {
            self.discard(&record)?;
            return Err(CopyError::Git(error));
        }
        self.store.set_copy_state(&record.id, CopyState::Ready)?;
        record.state = CopyState::Ready;
        Ok(record)
    }

    /// The commit a copy was made at. Copies are never committed to, so this stays the same.
    ///
    /// # Errors
    /// If git cannot read the copy.
    pub fn commit_of(copy: &Path) -> Result<String, CopyError> {
        git::run(copy, &["rev-parse", "HEAD"])
            .map(|out| out.trim().to_owned())
            .map_err(CopyError::Git)
    }

    /// Removes a copy and forgets it.
    ///
    /// # Errors
    /// If there is no such copy, or it cannot be removed.
    pub fn remove(&self, id: &str) -> Result<(), CopyError> {
        let record = self
            .store
            .copy(id)?
            .ok_or_else(|| CopyError::NotFound(id.to_owned()))?;
        self.store.set_copy_state(id, CopyState::Removing)?;
        self.discard(&record)
    }

    /// Finishes or undoes whatever a crash interrupted, and removes anything the daemon does not own.
    ///
    /// # Errors
    /// If the store cannot be read or a leftover cannot be removed.
    pub fn recover(&self) -> Result<Recovery, CopyError> {
        let mut recovery = Recovery::default();
        let mut repos = BTreeSet::new();
        for record in self.store.copies()? {
            repos.insert(record.repo.clone());
            match record.state {
                CopyState::Creating | CopyState::Removing => {
                    self.discard(&record)?;
                    recovery.finished_interrupted += 1;
                }
                CopyState::Ready if !record.path.exists() => {
                    self.store.delete_copy(&record.id)?;
                    recovery.forgot_missing += 1;
                }
                CopyState::Ready => {}
            }
        }
        let owned: BTreeSet<PathBuf> = self
            .store
            .copies()?
            .into_iter()
            .map(|record| record.path)
            .collect();
        if self.dir.exists() {
            for entry in std::fs::read_dir(&self.dir)? {
                let path = entry?.path();
                if !owned.contains(&path) {
                    std::fs::remove_dir_all(&path)?;
                    recovery.deleted_unrecorded += 1;
                }
            }
        }
        for repo in repos.iter().filter(|repo| repo.exists()) {
            // Forgets git's own records of worktrees whose folders are gone.
            let _ = git::run(repo, &["worktree", "prune"]);
        }
        Ok(recovery)
    }

    /// Removes a copy's folder and git's record of it, then the daemon's record.
    fn discard(&self, record: &CopyRecord) -> Result<(), CopyError> {
        if record.repo.exists() {
            let path = record.path.to_string_lossy().into_owned();
            // May fail if the copy was never made or is already gone; the checks below cover both.
            let _ = git::run(&record.repo, &["worktree", "remove", "--force", &path]);
        }
        if record.path.exists() {
            std::fs::remove_dir_all(&record.path)?;
        }
        if record.repo.exists() {
            let _ = git::run(&record.repo, &["worktree", "prune"]);
        }
        self.store.delete_copy(&record.id)?;
        Ok(())
    }
}

fn new_id() -> Result<String, CopyError> {
    crate::id::random_hex::<ID_BYTES>().map_err(CopyError::Random)
}

fn now_ms() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, repository};

    struct Setup {
        _dir: TempDir,
        repo: PathBuf,
        copies_dir: PathBuf,
        store: Store,
    }

    fn setup(name: &str) -> Setup {
        let dir = TempDir::new(name);
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        repository(&repo);
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        Setup {
            copies_dir: dir.path().join("copies"),
            repo,
            store,
            _dir: dir,
        }
    }

    fn worktrees(repo: &Path) -> usize {
        git::run(repo, &["worktree", "list", "--porcelain"])
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("worktree "))
            .count()
    }

    #[test]
    fn a_copy_is_created_recorded_and_removed_without_leftovers() {
        let s = setup("copy-lifecycle");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let copy = copies.create(&s.repo, "main").unwrap();
        assert_eq!(copy.state, CopyState::Ready);
        assert!(copy.path.join("README.md").exists());
        assert_eq!(worktrees(&s.repo), 2);
        assert_eq!(
            s.store.copy(&copy.id).unwrap().unwrap().state,
            CopyState::Ready
        );

        copies.remove(&copy.id).unwrap();
        assert!(!copy.path.exists());
        assert_eq!(worktrees(&s.repo), 1);
        assert_eq!(s.store.copies().unwrap(), Vec::<CopyRecord>::new());
    }

    #[test]
    fn a_copy_knows_the_commit_it_was_made_at() {
        let s = setup("copy-commit");
        let copy = Copies::new(&s.store, s.copies_dir.clone())
            .create(&s.repo, "main")
            .unwrap();
        let main = git::run(&s.repo, &["rev-parse", "main"]).unwrap();
        assert_eq!(Copies::commit_of(&copy.path).unwrap(), main.trim());
    }

    #[test]
    fn a_failed_creation_leaves_nothing_behind() {
        let s = setup("copy-failed");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        assert!(matches!(
            copies.create(&s.repo, "no-such-branch"),
            Err(CopyError::Git(_))
        ));
        assert_eq!(s.store.copies().unwrap(), Vec::<CopyRecord>::new());
        assert_eq!(std::fs::read_dir(&s.copies_dir).unwrap().count(), 0);
        assert_eq!(worktrees(&s.repo), 1);
    }

    #[test]
    fn removing_an_unknown_copy_is_an_error() {
        let s = setup("copy-unknown");
        assert!(matches!(
            Copies::new(&s.store, s.copies_dir).remove("nope"),
            Err(CopyError::NotFound(_))
        ));
    }

    #[test]
    fn recovery_finishes_a_creation_a_crash_interrupted() {
        let s = setup("recover-creating");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let copy = copies.create(&s.repo, "main").unwrap();
        // As if the daemon crashed after making the copy but before marking it ready.
        s.store
            .set_copy_state(&copy.id, CopyState::Creating)
            .unwrap();

        let recovery = copies.recover().unwrap();
        assert_eq!(recovery.finished_interrupted, 1);
        assert!(!copy.path.exists());
        assert_eq!(s.store.copies().unwrap(), Vec::<CopyRecord>::new());
        assert_eq!(worktrees(&s.repo), 1);
    }

    #[test]
    fn recovery_finishes_a_removal_a_crash_interrupted() {
        let s = setup("recover-removing");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let copy = copies.create(&s.repo, "main").unwrap();
        s.store
            .set_copy_state(&copy.id, CopyState::Removing)
            .unwrap();

        assert_eq!(copies.recover().unwrap().finished_interrupted, 1);
        assert!(!copy.path.exists());
        assert_eq!(worktrees(&s.repo), 1);
    }

    #[test]
    fn recovery_forgets_copies_that_vanished() {
        let s = setup("recover-missing");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let copy = copies.create(&s.repo, "main").unwrap();
        std::fs::remove_dir_all(&copy.path).unwrap();

        assert_eq!(copies.recover().unwrap().forgot_missing, 1);
        assert_eq!(s.store.copies().unwrap(), Vec::<CopyRecord>::new());
        assert_eq!(worktrees(&s.repo), 1);
    }

    #[test]
    fn recovery_deletes_folders_no_record_owns() {
        let s = setup("recover-unrecorded");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let kept = copies.create(&s.repo, "main").unwrap();
        let stray = s.copies_dir.join("stray");
        std::fs::create_dir_all(stray.join("nested")).unwrap();

        let recovery = copies.recover().unwrap();
        assert_eq!(recovery.deleted_unrecorded, 1);
        assert!(!stray.exists());
        assert!(kept.path.exists(), "a recorded, ready copy is kept");
    }

    #[test]
    fn recovery_with_nothing_to_do_changes_nothing() {
        let s = setup("recover-clean");
        let copies = Copies::new(&s.store, s.copies_dir.clone());
        let copy = copies.create(&s.repo, "main").unwrap();
        assert!(copies.recover().unwrap().is_empty());
        assert!(copy.path.exists());
    }
}
