//! Runs the git command-line tool (decision 0010). Never through a shell, and always with long paths
//! allowed, which Windows needs for deep dependency folders (finding 0029) and other platforms ignore.

use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `git` in `dir` and returns its standard output.
///
/// # Errors
/// If git cannot be started or exits with a failure, described with its error output.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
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
