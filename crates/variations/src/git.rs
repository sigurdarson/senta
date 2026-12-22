//! Runs the git command-line tool (decision 0010). Never through a shell, always in the repository it
//! is given, and always with long paths allowed, which Windows needs for deep dependency folders
//! (finding 0029) and other platforms ignore.

use std::path::Path;
use std::process::Stdio;

use crate::platform;

/// Variables that tell git which repository to use, from `git rev-parse --local-env-vars`. Git sets
/// several of them for hooks, so a daemon or test started from a hook would otherwise act on that
/// hook's repository instead of the one asked for.
const REPOSITORY_VARIABLES: &[&str] = &[
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// Runs `git` in `dir` and returns its standard output.
///
/// # Errors
/// If git cannot be started or exits with a failure, described with its error output.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = platform::command("git");
    for variable in REPOSITORY_VARIABLES {
        command.env_remove(variable);
    }
    let output = command
        .current_dir(dir)
        .args(["-c", "core.longpaths=true"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        // Named by its command alone: the options around it are long, internal paths that bury
        // what went wrong when the reason is shown to a person.
        Err(format!(
            "git {} failed: {}",
            command_of(args),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// The git command among `args`, such as `diff`, past the options before it.
fn command_of<'a>(args: &[&'a str]) -> &'a str {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if *arg == "-c" || *arg == "-C" {
            rest.next();
        } else if !arg.starts_with('-') {
            return arg;
        }
    }
    "command"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_named_by_its_command_not_its_options() {
        assert_eq!(
            command_of(&[
                "-c",
                "user.name=Senta",
                "--git-dir=/a/b.git",
                "--work-tree=/a/copy",
                "diff",
                "--numstat",
            ]),
            "diff"
        );
        assert_eq!(command_of(&["--version"]), "command");
        let dir = std::env::temp_dir();
        let failed = run(&dir, &["--git-dir=/nowhere/at/all.git", "log"]).unwrap_err();
        assert!(failed.starts_with("git log failed: "), "{failed}");
        assert!(!failed.contains("--git-dir"), "{failed}");
    }
}
