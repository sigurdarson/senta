//! Runs the git command-line tool (decision 0010). Never through a shell, always in the repository it
//! is given, and always with long paths allowed, which Windows needs for deep dependency folders
//! (finding 0029) and other platforms ignore.

use std::path::Path;
use std::process::{Command, Stdio};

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
    let mut command = Command::new("git");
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
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}
