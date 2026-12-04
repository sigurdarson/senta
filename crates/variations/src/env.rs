//! Environment values in a copy (decision 0036).
//!
//! A project's local environment files hold values such as keys and passwords. They are not in the
//! repository, so a fresh copy lacks them. They are copied in as files, byte for byte: their
//! contents are never read into the tool, so they cannot reach a log, an error, or anything that
//! syncs. A file is only copied if git ignores it in the copy, so nothing working in the copy can
//! commit it by accident.

use std::path::{Path, PathBuf};

use crate::git;
use crate::platform;

/// Copied to the local file when a project has a committed example and no local file of its own.
const EXAMPLE: &str = ".env.example";
const LOCAL: &str = ".env.local";

/// What was copied, by file name only.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EnvCopy {
    pub copied: Vec<String>,
    /// The local file was made from the committed example, because the project had no local file.
    pub from_example: bool,
}

#[derive(Debug)]
pub enum EnvError {
    /// A file git would not ignore in the copy. It names the file, never its contents.
    NotIgnored(String),
    Io(String, std::io::Error),
}

impl std::fmt::Display for EnvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotIgnored(name) => write!(
                f,
                "{name} holds environment values but git does not ignore it, so it could be committed from a copy. Add it to .gitignore."
            ),
            Self::Io(name, error) => write!(f, "could not copy {name}: {error}"),
        }
    }
}

/// Copies the local environment files of the project at `source` into the same project in a copy
/// at `target`. Files already in the copy, because the repository tracks them, are left alone.
///
/// # Errors
/// If a file to copy is not ignored by git in the copy, or cannot be copied. Nothing is copied
/// unless every file is safe to copy.
pub fn copy_env(source: &Path, target: &Path) -> Result<EnvCopy, EnvError> {
    let mut names: Vec<String> = std::fs::read_dir(source)
        .map_err(|error| EnvError::Io(source.display().to_string(), error))?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(".env") && !target.join(name).exists())
        .collect();
    names.sort();

    let has_local = |names: &[String]| names.iter().any(|name| name == ".env" || name == LOCAL);
    let from_example =
        !has_local(&names) && !target.join(LOCAL).exists() && target.join(EXAMPLE).is_file();
    let mut planned: Vec<(PathBuf, String)> = names
        .iter()
        .map(|name| (source.join(name), name.clone()))
        .collect();
    if from_example {
        planned.push((target.join(EXAMPLE), LOCAL.to_owned()));
    }
    // Check every file before copying any, so a refusal leaves the copy untouched.
    for (_, name) in &planned {
        if !is_ignored(target, name) {
            return Err(EnvError::NotIgnored(name.clone()));
        }
    }
    let mut copy = EnvCopy {
        copied: Vec::new(),
        from_example,
    };
    for (from, name) in planned {
        let to = target.join(&name);
        std::fs::copy(&from, &to).map_err(|error| EnvError::Io(name.clone(), error))?;
        platform::restrict_to_owner(&to).map_err(|error| EnvError::Io(name.clone(), error))?;
        copy.copied.push(name);
    }
    Ok(copy)
}

fn is_ignored(dir: &Path, name: &str) -> bool {
    git::run(dir, &["check-ignore", "--quiet", "--no-index", name]).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::Copies;
    use crate::store::Store;
    use crate::testing::{TempDir, repository};

    const SECRET: &str = "s3cr3t-value-never-shown";

    struct Setup {
        _dir: TempDir,
        repo: PathBuf,
        copy: PathBuf,
    }

    /// A repository with `gitignore` committed, an example file, and these untracked files, plus a
    /// fresh copy of it.
    fn setup(name: &str, gitignore: &str, local_files: &[&str]) -> Setup {
        setup_with(name, gitignore, local_files, false)
    }

    /// With `windows_line_endings`, git converts line endings on checkout, as it does by default on
    /// Windows, so committed files in the copy differ from what was written.
    fn setup_with(
        name: &str,
        gitignore: &str,
        local_files: &[&str],
        windows_line_endings: bool,
    ) -> Setup {
        let dir = TempDir::new(name);
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        repository(&repo);
        if windows_line_endings {
            git::run(&repo, &["config", "core.autocrlf", "true"]).unwrap();
        }
        std::fs::write(repo.join(".gitignore"), gitignore).unwrap();
        std::fs::write(repo.join(EXAMPLE), "API_URL=http://localhost\n").unwrap();
        git::run(&repo, &["add", ".gitignore", EXAMPLE]).unwrap();
        git::run(&repo, &["commit", "--quiet", "--message", "Add ignores"]).unwrap();
        for file in local_files {
            std::fs::write(repo.join(file), format!("TOKEN={SECRET}\n")).unwrap();
        }
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let copy = Copies::new(&store, dir.path().join("copies"))
            .create(&repo, "main")
            .unwrap()
            .path;
        Setup {
            _dir: dir,
            repo,
            copy,
        }
    }

    #[test]
    fn ignored_local_files_are_copied_privately_and_named_without_their_values() {
        let s = setup(
            "env-copy",
            ".env*\n!.env.example\n",
            &[".env.local", ".env.development.local"],
        );
        let copy = copy_env(&s.repo, &s.copy).unwrap();
        assert_eq!(copy.copied, [".env.development.local", ".env.local"]);
        assert!(!copy.from_example);
        assert_eq!(
            std::fs::read_to_string(s.copy.join(LOCAL)).unwrap(),
            format!("TOKEN={SECRET}\n")
        );
        assert!(platform::is_owner_only(&s.copy.join(LOCAL)));
        assert!(!format!("{copy:?}").contains(SECRET));
    }

    #[test]
    fn a_file_git_would_not_ignore_is_refused_and_nothing_is_copied() {
        let s = setup(
            "env-not-ignored",
            ".env.local\n",
            &[".env.local", ".env.staging"],
        );
        let error = copy_env(&s.repo, &s.copy).unwrap_err();
        assert!(matches!(&error, EnvError::NotIgnored(name) if name == ".env.staging"));
        assert!(!error.to_string().contains(SECRET));
        assert!(!format!("{error:?}").contains(SECRET));
        assert!(
            !s.copy.join(LOCAL).exists(),
            "a refusal copies nothing, not even the safe file"
        );
    }

    #[test]
    fn without_a_local_file_the_example_becomes_the_local_file() {
        for windows_line_endings in [false, true] {
            let s = setup_with(
                "env-example",
                ".env*\n!.env.example\n",
                &[],
                windows_line_endings,
            );
            let copy = copy_env(&s.repo, &s.copy).unwrap();
            assert!(copy.from_example);
            assert_eq!(copy.copied, [LOCAL]);
            // A byte-for-byte copy of the copy's own example, whatever line endings git checked out.
            assert_eq!(
                std::fs::read(s.copy.join(LOCAL)).unwrap(),
                std::fs::read(s.copy.join(EXAMPLE)).unwrap()
            );
        }
    }

    #[test]
    fn tracked_files_already_in_the_copy_are_left_alone() {
        let s = setup("env-tracked", ".env.local\n", &[".env.local"]);
        std::fs::write(s.repo.join(".env"), "PUBLIC=1\n").unwrap();
        git::run(&s.repo, &["add", ".env"]).unwrap();
        git::run(&s.repo, &["commit", "--quiet", "--message", "Track .env"]).unwrap();
        git::run(&s.copy, &["checkout", "--quiet", "--detach", "main"]).unwrap();
        let copy = copy_env(&s.repo, &s.copy).unwrap();
        assert_eq!(
            copy.copied,
            [LOCAL],
            "the tracked .env is not copied over the copy's own"
        );
    }

    #[test]
    fn the_fixtures_would_not_leak_their_local_files() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        for fixture in ["vite-react", "next-app"] {
            assert!(
                is_ignored(&fixtures.join(fixture), LOCAL),
                "{fixture} ignores .env.local"
            );
        }
    }
}
