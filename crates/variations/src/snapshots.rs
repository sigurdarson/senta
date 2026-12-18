//! Snapshots of a copy, so any agent turn can be undone (decision 0044).
//!
//! Each copy's snapshots are commits in a small repository of their own, in the daemon's data folder,
//! whose working tree is the copy. It writes nothing into the project: no ref, commit or object of
//! the project's own repository changes. It starts from the project's objects, through git's
//! alternates, and then packs the ones its first snapshot needs and stops borrowing, so its history
//! outlives the project being moved or deleted (decision 0059). History is linear. Restoring an
//! earlier snapshot first snapshots the present, so a restore can itself be undone.
//!
//! A snapshot holds what git would track in the copy. Files the project ignores, such as dependencies
//! and the local environment files copied in (decision 0036), are never in a snapshot and are left
//! alone by a restore. Only plumbing commands are used, so no hook or signing configuration of the
//! person's runs. No content conversion runs either, whatever the person's or the project's settings
//! say about line endings or filters, so a restore gives back exactly the bytes that were there.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::git;

/// The branch in each snapshot repository that holds its history.
const BRANCH: &str = "refs/heads/snapshots";
/// Settings for every git command on a snapshot repository: who commits, and no line-ending
/// conversion from the person's settings.
const SETTINGS: [&str; 6] = [
    "-c",
    "user.name=Senta",
    "-c",
    "user.email=snapshots@senta.invalid",
    "-c",
    "core.autocrlf=false",
];
/// Attributes that override any the project sets, so files are stored and restored as they are.
const AS_THEY_ARE: &str = "* -text -eol -filter -ident -working-tree-encoding\n";

/// One snapshot: its commit in the copy's snapshot repository, and what it was taken after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub id: String,
    pub label: String,
}

/// How a file changed between two snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// One file's change between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// Where it was before, if it was renamed.
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    pub additions: u32,
    pub deletions: u32,
    /// Whether its content is not text, in which case it has no patch.
    pub binary: bool,
    /// The change as a unified diff, cut short after `MAX_PATCH_LINES` lines.
    pub patch: String,
    pub truncated: bool,
}

/// How many lines of one file's patch are kept, so a huge generated file cannot flood a client.
pub const MAX_PATCH_LINES: usize = 2000;

/// The snapshot repositories of every copy, kept in one folder the daemon owns.
pub struct Snapshots {
    dir: PathBuf,
}

impl Snapshots {
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Where a copy's snapshots are kept, for another repository to fetch `snapshot` from. Only the
    /// copy's own snapshots are accepted.
    ///
    /// # Errors
    /// If `snapshot` is not one of this copy's snapshots.
    pub fn repository_of(
        &self,
        copy_id: &str,
        copy: &Path,
        snapshot: &str,
    ) -> Result<PathBuf, String> {
        if !self.list(copy_id, copy)?.iter().any(|s| s.id == snapshot) {
            return Err(format!("no snapshot {snapshot} in this session"));
        }
        Ok(self.repository(copy_id))
    }

    fn repository(&self, copy_id: &str) -> PathBuf {
        self.dir.join(format!("{copy_id}.git"))
    }

    fn alternates(&self, copy_id: &str) -> PathBuf {
        self.repository(copy_id)
            .join("objects")
            .join("info")
            .join("alternates")
    }

    /// Why a copy's history cannot be read, if it still borrows from a project that is gone.
    fn borrowed_from_missing(&self, copy_id: &str) -> Option<String> {
        let borrowed = std::fs::read_to_string(self.alternates(copy_id)).ok()?;
        let objects = Path::new(borrowed.lines().next()?.trim());
        (!objects.exists()).then(|| project_gone(&project_of(objects)))
    }

    /// Makes a copy's history its own: packs every object it uses, including those borrowed from
    /// the project, and stops borrowing. Returns whether there was anything to do. Histories started
    /// before decision 0059 borrowed for good; this moves them over once.
    ///
    /// # Errors
    /// If the project it borrows from is gone, or the objects cannot be packed.
    pub fn keep_own_history(&self, copy_id: &str, copy: &Path) -> Result<bool, String> {
        let alternates = self.alternates(copy_id);
        if !alternates.exists() {
            return Ok(false);
        }
        if let Some(gone) = self.borrowed_from_missing(copy_id) {
            return Err(gone);
        }
        // Without `-l`, objects borrowed through the alternates are packed too.
        self.git(copy_id, copy, &["repack", "-a", "-d", "-q"])?;
        std::fs::remove_file(&alternates)
            .map_err(|e| format!("could not remove {}: {e}", alternates.display()))?;
        Ok(true)
    }

    fn git(&self, copy_id: &str, copy: &Path, args: &[&str]) -> Result<String, String> {
        if let Some(gone) = self.borrowed_from_missing(copy_id) {
            return Err(gone);
        }
        self.git_anyway(copy_id, copy, args)
    }

    /// Runs git on a copy's history even if it borrows from a project that is gone, for what needs
    /// only its own commits, such as listing them.
    fn git_anyway(&self, copy_id: &str, copy: &Path, args: &[&str]) -> Result<String, String> {
        let git_dir = format!("--git-dir={}", self.repository(copy_id).display());
        let work_tree = format!("--work-tree={}", copy.display());
        let mut all: Vec<&str> = SETTINGS.to_vec();
        all.extend([git_dir.as_str(), work_tree.as_str()]);
        all.extend(args);
        git::run(copy, &all).map(|out| out.trim().to_owned())
    }

    /// Starts a copy's history with a first snapshot of the copy as it is now, labelled `label`.
    ///
    /// # Errors
    /// If the repository cannot be made or the copy cannot be read.
    pub fn start(&self, copy_id: &str, copy: &Path, label: &str) -> Result<Snapshot, String> {
        let repository = self.repository(copy_id);
        self.remove(copy_id)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        git::run(
            &self.dir,
            &["init", "--quiet", "--bare", &repository.to_string_lossy()],
        )?;
        // The project's own objects, found through the copy, which is one of its worktrees.
        let common = git::run(
            copy,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let objects = Path::new(common.trim()).join("objects");
        let alternates = self.alternates(copy_id);
        std::fs::write(&alternates, format!("{}\n", objects.display()))
            .map_err(|e| format!("could not write {}: {e}", alternates.display()))?;
        let info = repository.join("info");
        std::fs::create_dir_all(&info).map_err(|e| e.to_string())?;
        let attributes = info.join("attributes");
        std::fs::write(&attributes, AS_THEY_ARE)
            .map_err(|e| format!("could not write {}: {e}", attributes.display()))?;
        // Starting from the copy's commit means only files that differ from it are stored.
        let base = git::run(copy, &["rev-parse", "HEAD"])?;
        self.git(copy_id, copy, &["read-tree", base.trim()])?;
        let first = self
            .take(copy_id, copy, label, true)?
            .ok_or_else(|| "the first snapshot was not made".to_owned())?;
        self.keep_own_history(copy_id, copy)?;
        Ok(first)
    }

    /// Takes a snapshot of the copy, labelled `label`. Returns `None` if nothing changed since the
    /// last one.
    ///
    /// # Errors
    /// If the copy cannot be read or the snapshot cannot be written.
    pub fn snapshot(
        &self,
        copy_id: &str,
        copy: &Path,
        label: &str,
    ) -> Result<Option<Snapshot>, String> {
        self.take(copy_id, copy, label, false)
    }

    fn take(
        &self,
        copy_id: &str,
        copy: &Path,
        label: &str,
        always: bool,
    ) -> Result<Option<Snapshot>, String> {
        self.git(copy_id, copy, &["add", "--all"])?;
        let tree = self.git(copy_id, copy, &["write-tree"])?;
        let parent = self
            .git(copy_id, copy, &["rev-parse", "--verify", "--quiet", BRANCH])
            .ok();
        if let Some(parent) = &parent {
            let parent_tree =
                self.git(copy_id, copy, &["rev-parse", &format!("{parent}^{{tree}}")])?;
            if parent_tree == tree && !always {
                return Ok(None);
            }
        }
        let mut args = vec!["commit-tree", "--no-gpg-sign", tree.as_str(), "-m", label];
        if let Some(parent) = &parent {
            args.extend(["-p", parent.as_str()]);
        }
        let id = self.git(copy_id, copy, &args)?;
        self.git(copy_id, copy, &["update-ref", BRANCH, &id])?;
        Ok(Some(Snapshot {
            id,
            label: label.to_owned(),
        }))
    }

    /// A copy's snapshots, oldest first.
    ///
    /// # Errors
    /// If the history cannot be read.
    pub fn list(&self, copy_id: &str, copy: &Path) -> Result<Vec<Snapshot>, String> {
        if self
            .git_anyway(copy_id, copy, &["rev-parse", "--verify", "--quiet", BRANCH])
            .is_err()
        {
            return Ok(vec![]);
        }
        let log = self.git_anyway(
            copy_id,
            copy,
            &["log", "--reverse", "--format=%H %s", BRANCH],
        )?;
        Ok(log
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(id, label)| Snapshot {
                id: id.to_owned(),
                label: label.to_owned(),
            })
            .collect())
    }

    /// What changed from snapshot `from` to snapshot `to`, file by file, in path order. Both must be
    /// this copy's snapshots.
    ///
    /// # Errors
    /// If either is not one of this copy's snapshots, or the history cannot be read.
    pub fn changes(
        &self,
        copy_id: &str,
        copy: &Path,
        from: &str,
        to: &str,
    ) -> Result<Vec<FileChange>, String> {
        let known = self.list(copy_id, copy)?;
        for id in [from, to] {
            if !known.iter().any(|snapshot| snapshot.id == id) {
                return Err(format!("no snapshot {id} in this session"));
            }
        }
        // The same options for both runs, so they list the same files in the same order.
        let common = [
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-M",
            from,
            to,
        ];
        let mut stat_args = vec!["diff", "--numstat", "-z"];
        stat_args.extend(common);
        let stats = self.git(copy_id, copy, &stat_args)?;
        let mut patch_args = vec!["diff", "--patch"];
        patch_args.extend(common);
        let patches = self.git(copy_id, copy, &patch_args)?;
        let entries = numstat(&stats);
        let patches = split_patches(&patches);
        if patches.len() != entries.len() {
            return Err("the two descriptions of the change did not match".to_owned());
        }
        Ok(entries
            .into_iter()
            .zip(patches)
            .map(|(entry, patch)| {
                let kind = if entry.old_path.is_some() {
                    ChangeKind::Renamed
                } else if patch.contains("\nnew file mode ") {
                    ChangeKind::Added
                } else if patch.contains("\ndeleted file mode ") {
                    ChangeKind::Deleted
                } else {
                    ChangeKind::Modified
                };
                let lines: Vec<&str> = patch.lines().collect();
                let truncated = lines.len() > MAX_PATCH_LINES;
                FileChange {
                    path: entry.path,
                    old_path: entry.old_path,
                    kind,
                    additions: entry.additions,
                    deletions: entry.deletions,
                    binary: entry.binary,
                    patch: if entry.binary {
                        String::new()
                    } else {
                        lines[..lines.len().min(MAX_PATCH_LINES)].join("\n")
                    },
                    truncated: truncated && !entry.binary,
                }
            })
            .collect())
    }

    /// Puts the copy back as it was at snapshot `target`. The present is snapshotted first, labelled
    /// `before`, so the restore can be undone; the restored state is then recorded, labelled `after`.
    /// Returns the snapshots made.
    ///
    /// # Errors
    /// If `target` is not one of this copy's snapshots, or the copy cannot be changed.
    pub fn restore(
        &self,
        copy_id: &str,
        copy: &Path,
        target: &str,
        before: &str,
        after: &str,
    ) -> Result<Vec<Snapshot>, String> {
        if !self
            .list(copy_id, copy)?
            .iter()
            .any(|snapshot| snapshot.id == target)
        {
            return Err(format!("no snapshot {target} in this session"));
        }
        let mut made: Vec<Snapshot> = self.snapshot(copy_id, copy, before)?.into_iter().collect();
        // Updates the copy to the target, removing files the target does not have. Files git does
        // not track in the copy are left alone.
        self.git(copy_id, copy, &["read-tree", "-u", "--reset", target])?;
        made.extend(self.take(copy_id, copy, after, true)?);
        Ok(made)
    }

    /// Fills a copy whose history was just started with the files of snapshot `target` of another
    /// copy, and records that as a snapshot labelled `label`. The objects it needs are copied into
    /// this copy's own repository, so it keeps working after the other copy is removed.
    ///
    /// # Errors
    /// If `target` is not one of the other copy's snapshots, or the copy cannot be changed.
    pub fn fork(
        &self,
        from_id: &str,
        from_copy: &Path,
        copy_id: &str,
        copy: &Path,
        target: &str,
        label: &str,
    ) -> Result<Snapshot, String> {
        if !self
            .list(from_id, from_copy)?
            .iter()
            .any(|snapshot| snapshot.id == target)
        {
            return Err(format!("no snapshot {target} in that session"));
        }
        let source = self.repository(from_id).to_string_lossy().into_owned();
        let borrowed = "refs/forked/source";
        self.git(
            copy_id,
            copy,
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                &source,
                &format!("{BRANCH}:{borrowed}"),
            ],
        )?;
        self.git(copy_id, copy, &["read-tree", "-u", "--reset", target])?;
        let made = self.take(copy_id, copy, label, true)?;
        // The fork's own snapshot now holds every object it needs; the other history is not kept.
        self.git(copy_id, copy, &["update-ref", "-d", borrowed])?;
        made.ok_or_else(|| "the fork was not recorded".to_owned())
    }

    /// Removes a copy's snapshots.
    ///
    /// # Errors
    /// If the repository exists and cannot be removed.
    pub fn remove(&self, copy_id: &str) -> Result<(), String> {
        let repository = self.repository(copy_id);
        if repository.exists() {
            std::fs::remove_dir_all(&repository)
                .map_err(|e| format!("could not remove {}: {e}", repository.display()))?;
        }
        Ok(())
    }

    /// Removes the snapshots of every copy not in `copies`, as recovery does. Returns how many.
    ///
    /// # Errors
    /// If the folder cannot be read or a repository cannot be removed.
    pub fn retain(&self, copies: &BTreeSet<String>) -> Result<usize, String> {
        if !self.dir.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        let entries = std::fs::read_dir(&self.dir).map_err(|e| e.to_string())?;
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            let owner = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".git"));
            if !owner.is_some_and(|id| copies.contains(id)) {
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                }
                .map_err(|e| format!("could not remove {}: {e}", path.display()))?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// What to say when the project a session was made from is no longer where it was.
#[must_use]
pub fn project_gone(project: &Path) -> String {
    format!(
        "The project this session was made from is no longer at {}.",
        project.display()
    )
}

/// The project whose objects are at `objects`: the folder holding its `.git`, or a bare
/// repository itself.
fn project_of(objects: &Path) -> PathBuf {
    let git_dir = objects.parent().unwrap_or(objects);
    match git_dir.file_name() {
        Some(name) if name == ".git" => git_dir.parent().unwrap_or(git_dir).to_path_buf(),
        _ => git_dir.to_path_buf(),
    }
}

/// One file in `git diff --numstat -z` output.
struct Stat {
    path: String,
    old_path: Option<String>,
    additions: u32,
    deletions: u32,
    binary: bool,
}

/// Reads `git diff --numstat -z`: counts, a tab, then the path ended by a NUL; or, for a rename, an
/// empty path followed by the old and new paths, each ended by a NUL. Binary files count as `-`.
fn numstat(output: &str) -> Vec<Stat> {
    let mut fields = output.split('\0');
    let mut out = Vec::new();
    while let Some(head) = fields.next() {
        let mut parts = head.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (path, old_path) = if path.is_empty() {
            let old = fields.next().unwrap_or_default().to_owned();
            let new = fields.next().unwrap_or_default().to_owned();
            (new, Some(old))
        } else {
            (path.to_owned(), None)
        };
        out.push(Stat {
            path,
            old_path,
            additions: added.parse().unwrap_or(0),
            deletions: deleted.parse().unwrap_or(0),
            binary: added == "-" && deleted == "-",
        });
    }
    out
}

/// Splits a whole patch into one part per file, each starting at its `diff --git` line.
fn split_patches(output: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for line in output.lines() {
        if line.starts_with("diff --git ") {
            parts.push(String::new());
        }
        if let Some(part) = parts.last_mut() {
            if !part.is_empty() {
                part.push('\n');
            }
            part.push_str(line);
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::Copies;
    use crate::store::Store;
    use crate::testing::{TempDir, repository};

    struct Setup {
        dir: TempDir,
        repo: PathBuf,
        copy: PathBuf,
        id: String,
        snapshots: Snapshots,
    }

    fn setup(name: &str) -> Setup {
        let dir = TempDir::new(name);
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        repository(&repo);
        std::fs::write(repo.join(".gitignore"), ".env\nnode_modules/\n").unwrap();
        std::fs::write(repo.join("keep.txt"), "keep\n").unwrap();
        git::run(&repo, &["add", "."]).unwrap();
        git::run(&repo, &["commit", "--quiet", "-m", "More"]).unwrap();
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let copy = Copies::new(&store, dir.path().join("copies"))
            .create(&repo, "main")
            .unwrap();
        Setup {
            snapshots: Snapshots::new(dir.path().join("snapshots")),
            repo,
            copy: copy.path,
            id: copy.id,
            dir,
        }
    }

    fn project_state(repo: &Path) -> String {
        let refs = git::run(repo, &["for-each-ref"]).unwrap();
        let objects = git::run(repo, &["count-objects", "-v"]).unwrap();
        format!("{refs}\n{objects}")
    }

    fn files_in(s: &Setup, snapshot: &str) -> Vec<String> {
        s.snapshots
            .git(&s.id, &s.copy, &["ls-tree", "-r", "--name-only", snapshot])
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn turns_are_snapshotted_and_any_one_can_be_restored() {
        let s = setup("snapshot-restore");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        // As checked out, which on Windows may have other line endings than were committed.
        let readme = std::fs::read(s.copy.join("README.md")).unwrap();
        assert_eq!(
            files_in(&s, &start.id),
            [".gitignore", "README.md", "keep.txt"]
        );

        std::fs::write(s.copy.join("README.md"), "changed\n").unwrap();
        std::fs::write(s.copy.join("added.txt"), "new\n").unwrap();
        std::fs::remove_file(s.copy.join("keep.txt")).unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        assert_eq!(
            s.snapshots.snapshot(&s.id, &s.copy, "turn 2").unwrap(),
            None,
            "a turn that changed nothing makes no snapshot"
        );

        let made = s
            .snapshots
            .restore(&s.id, &s.copy, &start.id, "before", "restored start")
            .unwrap();
        assert_eq!(
            made.len(),
            1,
            "nothing changed since turn 1, so only the restore is recorded"
        );
        assert_eq!(std::fs::read(s.copy.join("README.md")).unwrap(), readme);
        assert!(
            s.copy.join("keep.txt").exists(),
            "a deleted file comes back"
        );
        assert!(!s.copy.join("added.txt").exists(), "an added file goes");

        s.snapshots
            .restore(&s.id, &s.copy, &turn.id, "before", "restored turn 1")
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(s.copy.join("README.md")).unwrap(),
            "changed\n"
        );
        assert!(s.copy.join("added.txt").exists(), "a restore can be undone");
        let labels: Vec<String> = s
            .snapshots
            .list(&s.id, &s.copy)
            .unwrap()
            .into_iter()
            .map(|snapshot| snapshot.label)
            .collect();
        assert_eq!(
            labels,
            ["start", "turn 1", "restored start", "restored turn 1"]
        );
    }

    #[test]
    fn a_restore_gives_back_exactly_the_bytes_that_were_there() {
        let s = setup("snapshot-bytes");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let readme = std::fs::read(s.copy.join("README.md")).unwrap();
        // As if the person's git converted line endings: by their settings, and by the project's.
        git::run(
            &s.copy,
            &[
                "config",
                "--file",
                &s.snapshots
                    .repository(&s.id)
                    .join("config")
                    .to_string_lossy(),
                "core.autocrlf",
                "true",
            ],
        )
        .unwrap();
        std::fs::write(s.copy.join(".gitattributes"), "* text eol=crlf\n").unwrap();
        std::fs::write(s.copy.join("unix.txt"), "one\ntwo\n").unwrap();
        std::fs::write(s.copy.join("windows.txt"), "one\r\ntwo\r\n").unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        s.snapshots
            .restore(&s.id, &s.copy, &start.id, "before", "restored start")
            .unwrap();
        s.snapshots
            .restore(&s.id, &s.copy, &turn.id, "before", "restored turn 1")
            .unwrap();
        let bytes = |name: &str| std::fs::read(s.copy.join(name)).unwrap();
        assert_eq!(bytes("unix.txt"), b"one\ntwo\n");
        assert_eq!(bytes("windows.txt"), b"one\r\ntwo\r\n");
        assert_eq!(bytes("README.md"), readme);
    }

    #[test]
    fn changes_between_snapshots_are_listed_file_by_file() {
        let s = setup("snapshot-changes");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        // Added to what was checked out, whatever its line endings.
        let mut readme = std::fs::read(s.copy.join("README.md")).unwrap();
        readme.extend_from_slice(b"more\n");
        std::fs::write(s.copy.join("README.md"), readme).unwrap();
        std::fs::write(s.copy.join("new file.txt"), "one\ntwo\n").unwrap();
        std::fs::remove_file(s.copy.join("keep.txt")).unwrap();
        std::fs::write(s.copy.join("image.bin"), [0_u8, 159, 146, 150, 0, 1]).unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        std::fs::rename(s.copy.join("new file.txt"), s.copy.join("renamed.txt")).unwrap();
        let later = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 2")
            .unwrap()
            .unwrap();

        let changes = s
            .snapshots
            .changes(&s.id, &s.copy, &start.id, &turn.id)
            .unwrap();
        let summary: Vec<(&str, ChangeKind, u32, u32, bool)> = changes
            .iter()
            .map(|c| (c.path.as_str(), c.kind, c.additions, c.deletions, c.binary))
            .collect();
        assert_eq!(
            summary,
            [
                ("README.md", ChangeKind::Modified, 1, 0, false),
                ("image.bin", ChangeKind::Added, 0, 0, true),
                ("keep.txt", ChangeKind::Deleted, 0, 1, false),
                ("new file.txt", ChangeKind::Added, 2, 0, false),
            ]
        );
        assert!(changes[0].patch.contains("+more"));
        assert!(changes[1].patch.is_empty(), "a binary file has no patch");

        let renamed = s
            .snapshots
            .changes(&s.id, &s.copy, &turn.id, &later.id)
            .unwrap();
        assert_eq!(renamed.len(), 1);
        assert_eq!(renamed[0].kind, ChangeKind::Renamed);
        assert_eq!(renamed[0].path, "renamed.txt");
        assert_eq!(renamed[0].old_path.as_deref(), Some("new file.txt"));

        assert_eq!(
            s.snapshots
                .changes(&s.id, &s.copy, &turn.id, &turn.id)
                .unwrap(),
            []
        );
        let project_head = git::run(&s.repo, &["rev-parse", "HEAD"]).unwrap();
        assert!(
            s.snapshots
                .changes(&s.id, &s.copy, project_head.trim(), &turn.id)
                .is_err(),
            "only this copy's snapshots"
        );
    }

    #[test]
    fn a_huge_change_is_cut_short() {
        let s = setup("snapshot-huge");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let big: String = (0..MAX_PATCH_LINES * 2).fold(String::new(), |mut text, i| {
            use std::fmt::Write;
            let _ = writeln!(text, "line {i}");
            text
        });
        std::fs::write(s.copy.join("big.txt"), big).unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        let changes = s
            .snapshots
            .changes(&s.id, &s.copy, &start.id, &turn.id)
            .unwrap();
        assert!(changes[0].truncated);
        assert_eq!(changes[0].patch.lines().count(), MAX_PATCH_LINES);
        assert_eq!(
            changes[0].additions,
            u32::try_from(MAX_PATCH_LINES * 2).unwrap()
        );
    }

    #[test]
    fn ignored_files_are_never_snapshotted_or_touched() {
        let s = setup("snapshot-ignored");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        std::fs::write(s.copy.join(".env"), "SECRET=never-in-a-snapshot\n").unwrap();
        std::fs::create_dir_all(s.copy.join("node_modules")).unwrap();
        std::fs::write(s.copy.join("node_modules").join("dep.js"), "x\n").unwrap();
        std::fs::write(s.copy.join("work.txt"), "work\n").unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        assert_eq!(
            files_in(&s, &turn.id),
            [".gitignore", "README.md", "keep.txt", "work.txt"]
        );
        let everything = s
            .snapshots
            .git(&s.id, &s.copy, &["log", "--all", "-p", "--format="])
            .unwrap();
        assert!(!everything.contains("never-in-a-snapshot"));

        s.snapshots
            .restore(&s.id, &s.copy, &start.id, "before", "restored start")
            .unwrap();
        assert!(
            s.copy.join(".env").exists() && s.copy.join("node_modules").join("dep.js").exists()
        );
        assert!(!s.copy.join("work.txt").exists());
    }

    /// Deletes the project, as a person might by accident, leaving the copy and its history.
    fn delete_project(s: &Setup) {
        std::fs::remove_dir_all(&s.repo).unwrap();
    }

    #[test]
    fn the_history_outlives_the_project_it_was_made_from() {
        let s = setup("outlives-project");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        // As the copy was checked out, which on Windows may have CRLF line endings.
        let readme = std::fs::read(s.copy.join("README.md")).unwrap();
        let keep = std::fs::read(s.copy.join("keep.txt")).unwrap();
        std::fs::write(s.copy.join("README.md"), "changed\n").unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        delete_project(&s);
        let changes = s
            .snapshots
            .changes(&s.id, &s.copy, &start.id, &turn.id)
            .unwrap();
        assert_eq!(changes.len(), 1);
        assert!(changes[0].patch.contains("-test") && changes[0].patch.contains("+changed"));
        std::fs::remove_file(s.copy.join("keep.txt")).unwrap();
        s.snapshots
            .restore(&s.id, &s.copy, &start.id, "before", "after")
            .unwrap();
        assert_eq!(std::fs::read(s.copy.join("README.md")).unwrap(), readme);
        assert_eq!(std::fs::read(s.copy.join("keep.txt")).unwrap(), keep);
    }

    #[test]
    fn a_history_that_still_borrows_moves_over_once() {
        let s = setup("moves-over");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        // As a history started before decision 0059 was: borrowing, without the project's objects.
        let objects = s.repo.join(".git").join("objects");
        std::fs::write(
            s.snapshots.alternates(&s.id),
            format!("{}\n", objects.display()),
        )
        .unwrap();
        s.snapshots
            .git(&s.id, &s.copy, &["repack", "-a", "-d", "-l", "-q"])
            .unwrap();
        assert!(s.snapshots.keep_own_history(&s.id, &s.copy).unwrap());
        assert!(
            !s.snapshots.keep_own_history(&s.id, &s.copy).unwrap(),
            "only once"
        );
        delete_project(&s);
        assert_eq!(
            files_in(&s, &start.id),
            [".gitignore", "README.md", "keep.txt"]
        );
    }

    #[test]
    fn a_history_borrowing_from_a_project_that_is_gone_says_so() {
        let s = setup("project-gone");
        let start = s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let gone = s.dir.path().join("deleted").join(".git").join("objects");
        std::fs::write(
            s.snapshots.alternates(&s.id),
            format!("{}\n", gone.display()),
        )
        .unwrap();
        let said = project_gone(&s.dir.path().join("deleted"));
        assert_eq!(
            s.snapshots.changes(&s.id, &s.copy, &start.id, &start.id),
            Err(said.clone())
        );
        assert_eq!(s.snapshots.keep_own_history(&s.id, &s.copy), Err(said));
        assert_eq!(
            s.snapshots.list(&s.id, &s.copy).unwrap(),
            [start],
            "its snapshots are still listed"
        );
    }

    #[test]
    fn the_project_repository_is_never_changed() {
        let s = setup("snapshot-project");
        let before = project_state(&s.repo);
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        std::fs::write(s.copy.join("README.md"), "changed\n").unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        s.snapshots
            .restore(&s.id, &s.copy, &turn.id, "before", "after")
            .unwrap();
        assert_eq!(project_state(&s.repo), before);
    }

    #[test]
    fn only_this_copys_snapshots_can_be_restored() {
        let s = setup("snapshot-unknown");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let project_head = git::run(&s.repo, &["rev-parse", "HEAD"]).unwrap();
        assert!(
            s.snapshots
                .restore(&s.id, &s.copy, project_head.trim(), "before", "after")
                .is_err()
        );
    }

    #[test]
    fn a_fork_starts_from_another_copys_snapshot_and_outlives_it() {
        let s = setup("snapshot-fork");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        std::fs::write(s.copy.join("README.md"), "changed by the agent\n").unwrap();
        std::fs::write(s.copy.join("added.txt"), "new\n").unwrap();
        let turn = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 1")
            .unwrap()
            .unwrap();
        std::fs::write(s.copy.join("later.txt"), "after the fork point\n").unwrap();
        s.snapshots
            .snapshot(&s.id, &s.copy, "turn 2")
            .unwrap()
            .unwrap();

        let store = Store::open(&s.dir.path().join("fork.sqlite")).unwrap();
        let other = Copies::new(&store, s.dir.path().join("forks"))
            .create(&s.repo, "main")
            .unwrap();
        s.snapshots.start(&other.id, &other.path, "start").unwrap();
        let forked = s
            .snapshots
            .fork(
                &s.id,
                &s.copy,
                &other.id,
                &other.path,
                &turn.id,
                "forked from turn 1",
            )
            .unwrap();
        let read = |name: &str| std::fs::read_to_string(other.path.join(name)).ok();
        assert_eq!(read("README.md").as_deref(), Some("changed by the agent\n"));
        assert_eq!(read("added.txt").as_deref(), Some("new\n"));
        assert_eq!(read("later.txt"), None, "only what the snapshot held");
        assert!(
            s.copy.join("later.txt").exists(),
            "the original is untouched"
        );

        s.snapshots.remove(&s.id).unwrap();
        std::fs::write(other.path.join("README.md"), "edited in the fork\n").unwrap();
        let start = s.snapshots.list(&other.id, &other.path).unwrap()[0].clone();
        s.snapshots
            .restore(
                &other.id,
                &other.path,
                &forked.id,
                "before",
                "restored fork",
            )
            .unwrap();
        assert_eq!(read("README.md").as_deref(), Some("changed by the agent\n"));
        s.snapshots
            .restore(
                &other.id,
                &other.path,
                &start.id,
                "before",
                "restored start",
            )
            .unwrap();
        assert_eq!(
            read("added.txt"),
            None,
            "its whole history works without the original"
        );
        let refs = s
            .snapshots
            .git(
                &other.id,
                &other.path,
                &["for-each-ref", "--format=%(refname)"],
            )
            .unwrap();
        assert_eq!(refs, BRANCH);
    }

    #[test]
    fn only_snapshots_of_the_named_copy_can_be_forked() {
        let s = setup("snapshot-fork-unknown");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let project_head = git::run(&s.repo, &["rev-parse", "HEAD"]).unwrap();
        assert!(
            s.snapshots
                .fork(&s.id, &s.copy, &s.id, &s.copy, project_head.trim(), "x")
                .is_err()
        );
    }

    #[test]
    fn recovery_removes_snapshots_of_copies_that_are_gone() {
        let s = setup("snapshot-retain");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        std::fs::create_dir_all(s.snapshots.dir.join("gone.git")).unwrap();
        let kept = BTreeSet::from([s.id.clone()]);
        assert_eq!(s.snapshots.retain(&kept).unwrap(), 1);
        assert!(s.snapshots.repository(&s.id).exists());
        assert!(!s.snapshots.dir.join("gone.git").exists());
        s.snapshots.remove(&s.id).unwrap();
        assert!(!s.snapshots.repository(&s.id).exists());
    }
}
