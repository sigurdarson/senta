//! Promotion: a kept point becomes a branch in the person's project, pushed, ready for a pull request
//! (decision 0054). This is the one place the tool writes to the project's own repository.
//!
//! The branch holds one new commit: the kept point's files, on top of the commit the session's copy
//! was made at. The snapshots in between are not carried over, so reviewers see one change, made
//! the person's way: with their name and email, and their signing if they sign commits.

use std::path::Path;

use crate::copies::Copies;
use crate::git;
use crate::snapshots::Snapshots;

/// Where a kept point was promoted to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promotion {
    pub branch: String,
    pub commit: String,
}

/// A temporary name in the project for the snapshot history while the commit is made.
const PROMOTING: &str = "refs/senta/promoting";
/// The longest part of a branch name made from a kept point's name.
const MAX_SLUG: usize = 48;

/// A branch-name part from a kept point's name: lower case letters, digits and dashes.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed: String = out.trim_end_matches('-').chars().take(MAX_SLUG).collect();
    let trimmed = trimmed.trim_end_matches('-').to_owned();
    if trimmed.is_empty() {
        "change".to_owned()
    } else {
        trimmed
    }
}

/// The branch the pull request asks to merge into: `base` if the project's remote has a branch of
/// that name, otherwise the remote's default branch.
///
/// # Errors
/// If the remote cannot be asked.
pub fn base_branch(repo: &Path, base: &str) -> Result<String, String> {
    let named = base.strip_prefix("origin/").unwrap_or(base);
    let found = git::run(repo, &["ls-remote", "--heads", "origin", named])?;
    if !named.is_empty() && named != "HEAD" && !found.trim().is_empty() {
        return Ok(named.to_owned());
    }
    let symbolic = git::run(repo, &["ls-remote", "--symref", "origin", "HEAD"])?;
    symbolic
        .lines()
        .find_map(|line| line.strip_prefix("ref: refs/heads/"))
        .and_then(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .ok_or_else(|| "the project's remote has no default branch".to_owned())
}

/// Makes the promotion branch in `repo` from snapshot `snapshot` of a copy: one commit with the
/// snapshot's files on top of the copy's commit, named `<prefix>/<slug>`, with a number added if
/// that name is taken here or on the remote. `message` is the commit message.
///
/// # Errors
/// If the snapshot is not the copy's, or git refuses, for example because the person's identity is
/// not set. Nothing is left behind if it fails.
pub fn make_branch(
    repo: &Path,
    snapshots: &Snapshots,
    copy_id: &str,
    copy: &Path,
    snapshot: &str,
    branch: (&str, &str),
    message: &str,
) -> Result<Promotion, String> {
    let (prefix, name) = branch;
    let base = Copies::commit_of(copy).map_err(|e| e.to_string())?;
    let source = snapshots.repository_of(copy_id, copy, snapshot)?;
    git::run(
        repo,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            &source.to_string_lossy(),
            &format!("refs/heads/snapshots:{PROMOTING}"),
        ],
    )?;
    let made = (|| {
        let tree = git::run(repo, &["rev-parse", &format!("{snapshot}^{{tree}}")])?;
        let commit = git::run(
            repo,
            &["commit-tree", tree.trim(), "-p", &base, "-m", message],
        )?;
        let branch = free_name(repo, &format!("{prefix}/{}", slug(name)))?;
        // Created only if the name is still free, so nothing of the person's is ever moved.
        git::run(
            repo,
            &[
                "update-ref",
                &format!("refs/heads/{branch}"),
                commit.trim(),
                "0000000000000000000000000000000000000000",
            ],
        )?;
        Ok(Promotion {
            branch,
            commit: commit.trim().to_owned(),
        })
    })();
    let _ = git::run(repo, &["update-ref", "-d", PROMOTING]);
    made
}

/// `wanted`, or `wanted-2`, `wanted-3` and so on: the first name no branch has, here or on the
/// remote.
fn free_name(repo: &Path, wanted: &str) -> Result<String, String> {
    let remote = git::run(repo, &["ls-remote", "--heads", "origin"]).unwrap_or_default();
    for n in 1..100 {
        let name = if n == 1 {
            wanted.to_owned()
        } else {
            format!("{wanted}-{n}")
        };
        let local = git::run(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{name}"),
            ],
        )
        .is_ok();
        let pushed = remote
            .lines()
            .any(|line| line.ends_with(&format!("refs/heads/{name}")));
        if !local && !pushed {
            return Ok(name);
        }
    }
    Err(format!("no free branch name like {wanted}"))
}

/// Pushes a promotion branch to the project's remote. The project's own hooks run, as for any push.
///
/// # Errors
/// If the push fails, with git's reason.
pub fn push(repo: &Path, branch: &str) -> Result<(), String> {
    git::run(
        repo,
        &[
            "push",
            "--quiet",
            "--set-upstream",
            "origin",
            &format!("{branch}:{branch}"),
        ],
    )
    .map(drop)
}

/// Runs the GitHub command-line tool, `gh`, given as a program and its first arguments, in `repo`.
fn gh(command: &[String], repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut words = command.to_vec();
    words.extend(args.iter().map(|arg| (*arg).to_owned()));
    let spec = crate::recipe::command_spec(&words, repo.to_path_buf()).map_err(|e| {
        format!("the GitHub command-line tool is needed to open a pull request: {e}")
    })?;
    let output = std::process::Command::new(&spec.program)
        .args(&spec.args)
        .current_dir(repo)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("could not run the GitHub command-line tool: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "the GitHub command-line tool failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// The person's GitHub login, from the GitHub command-line tool they are signed in to.
///
/// # Errors
/// If the tool is missing or not signed in.
pub fn github_login(command: &[String], repo: &Path) -> Result<String, String> {
    let login = gh(command, repo, &["api", "user", "--jq", ".login"])?;
    if login.is_empty() || !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("the GitHub command-line tool gave no login; is it signed in?".to_owned());
    }
    Ok(login)
}

/// Opens a pull request for `branch` into `base`, and returns its address.
///
/// # Errors
/// If the tool fails, with its reason.
pub fn open_pull_request(
    command: &[String],
    repo: &Path,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
) -> Result<String, String> {
    let out = gh(
        command,
        repo,
        &[
            "pr", "create", "--head", branch, "--base", base, "--title", title, "--body", body,
        ],
    )?;
    out.lines()
        .rev()
        .find(|line| line.starts_with("https://"))
        .map(str::to_owned)
        .ok_or_else(|| format!("the pull request was opened, but its address was not given: {out}"))
}

/// Removes a promotion branch that was made but could not be pushed, so nothing is left behind.
pub fn forget_branch(repo: &Path, branch: &str) {
    let _ = git::run(repo, &["branch", "-D", branch]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::testing::{TempDir, repository};
    use std::path::PathBuf;

    #[test]
    fn names_become_branch_parts() {
        assert_eq!(slug("Header looks right!"), "header-looks-right");
        assert_eq!(slug("  ✨ Ünïcode & spaces  "), "n-code-spaces");
        assert_eq!(slug("!!!"), "change");
        assert_eq!(slug(&"a".repeat(80)).len(), MAX_SLUG);
    }

    struct Setup {
        dir: TempDir,
        repo: PathBuf,
        remote: PathBuf,
        copy: PathBuf,
        id: String,
        snapshots: Snapshots,
    }

    fn setup(name: &str) -> Setup {
        let dir = TempDir::new(name);
        let remote = dir.path().join("remote.git");
        git::run(
            dir.path(),
            &["init", "--quiet", "--bare", &remote.to_string_lossy()],
        )
        .unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        repository(&repo);
        git::run(
            &repo,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        )
        .unwrap();
        git::run(&repo, &["push", "--quiet", "origin", "main"]).unwrap();
        git::run(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]).unwrap();
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let copy = Copies::new(&store, dir.path().join("copies"))
            .create(&repo, "main")
            .unwrap();
        Setup {
            snapshots: Snapshots::new(dir.path().join("snapshots")),
            repo,
            remote,
            copy: copy.path,
            id: copy.id,
            dir,
        }
    }

    #[test]
    fn a_kept_point_becomes_one_commit_on_the_session_start_and_is_pushed() {
        let s = setup("promote");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        std::fs::write(s.copy.join("feature.txt"), "first\n").unwrap();
        s.snapshots.snapshot(&s.id, &s.copy, "turn 1").unwrap();
        std::fs::write(s.copy.join("feature.txt"), "kept\n").unwrap();
        let kept = s
            .snapshots
            .snapshot(&s.id, &s.copy, "turn 2")
            .unwrap()
            .unwrap();
        std::fs::write(s.copy.join("feature.txt"), "later\n").unwrap();
        s.snapshots.snapshot(&s.id, &s.copy, "turn 3").unwrap();
        let main = git::run(&s.repo, &["rev-parse", "main"]).unwrap();

        let made = make_branch(
            &s.repo,
            &s.snapshots,
            &s.id,
            &s.copy,
            &kept.id,
            ("someone", "Feature works!"),
            "Feature works",
        )
        .unwrap();
        assert_eq!(made.branch, "someone/feature-works");
        let parent = git::run(&s.repo, &["rev-parse", &format!("{}^", made.commit)]).unwrap();
        assert_eq!(
            parent, main,
            "one commit, on the commit the session started from"
        );
        let shown = git::run(&s.repo, &["show", &format!("{}:feature.txt", made.branch)]).unwrap();
        assert_eq!(shown, "kept\n", "the kept point's files, not later ones");
        let subject = git::run(&s.repo, &["log", "-1", "--format=%s %an", &made.branch]).unwrap();
        assert_eq!(subject.trim(), "Feature works Test", "made as the person");
        assert_eq!(
            git::run(
                &s.repo,
                &["for-each-ref", "--format=%(refname)", "refs/senta"]
            )
            .unwrap(),
            "",
            "nothing temporary is left in the project"
        );

        push(&s.repo, &made.branch).unwrap();
        let pushed = git::run(&s.remote, &["rev-parse", &made.branch]).unwrap();
        assert_eq!(pushed.trim(), made.commit);
        assert_eq!(base_branch(&s.repo, "HEAD").unwrap(), "main");
        assert_eq!(base_branch(&s.repo, "main").unwrap(), "main");

        // Promoting again under the same name takes the next free one, here and on the remote.
        let again = make_branch(
            &s.repo,
            &s.snapshots,
            &s.id,
            &s.copy,
            &kept.id,
            ("someone", "Feature works!"),
            "Feature works",
        )
        .unwrap();
        assert_eq!(again.branch, "someone/feature-works-2");
        git::run(&s.repo, &["branch", "-D", "someone/feature-works"]).unwrap();
        let third = make_branch(
            &s.repo,
            &s.snapshots,
            &s.id,
            &s.copy,
            &kept.id,
            ("someone", "Feature works!"),
            "Feature works",
        )
        .unwrap();
        assert_eq!(
            third.branch, "someone/feature-works-3",
            "taken on the remote too"
        );
        drop(s.dir);
    }

    #[test]
    fn only_the_copys_own_snapshots_can_be_promoted() {
        let s = setup("promote-foreign");
        s.snapshots.start(&s.id, &s.copy, "start").unwrap();
        let main = git::run(&s.repo, &["rev-parse", "main"]).unwrap();
        assert!(
            make_branch(
                &s.repo,
                &s.snapshots,
                &s.id,
                &s.copy,
                main.trim(),
                ("someone", "x"),
                "x"
            )
            .is_err()
        );
    }
}
