//! The daemon's platform boundary. Nothing else in the daemon may assume an operating system, a path
//! format, a shell, or symlink behavior. A test in tools/platform enforces this.

/// The name of the operating system, for messages and reports only. Never branch on it elsewhere.
pub fn name() -> &'static str {
    std::env::consts::OS
}

/// Where the daemon keeps its own data, such as its state database and the copies it owns, when no
/// folder is given on the command line. Follows each platform's convention for per-user app data.
pub fn default_data_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    const APP: &str = "senta";
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|dir| dir.join(APP))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library").join("Application Support").join(APP))
    } else {
        var("XDG_DATA_HOME")
            .or_else(|| var("HOME").map(|home| home.join(".local").join("share")))
            .map(|dir| dir.join(APP))
    }
}

/// A path as a person knows it. Windows puts a prefix before a path it has resolved, which only
/// programs need.
pub fn shown(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        without_prefix(&text)
    } else {
        text.into_owned()
    }
}

fn without_prefix(path: &str) -> String {
    path.strip_prefix(r"\\?\UNC\").map_or_else(
        || path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
        |share| format!(r"\\{share}"),
    )
}

/// Creates a new file that only the current user can read or write, failing if it exists. Owner-only
/// from the moment it exists, so its contents are never readable by anyone else, even briefly. On
/// Windows, files in the per-user app-data folder are already private to their owner.
pub fn create_owner_only(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Opens a file for appending, creating it readable and writable by the current user only if it does
/// not exist. See [`create_owner_only`] for Windows.
pub fn append_owner_only(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// For tests: whether only the owner may read or write the file. Always true on Windows, see above.
#[cfg(test)]
pub fn is_owner_only(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o777 == 0o600)
    }
    #[cfg(windows)]
    {
        path.exists()
    }
}

/// Returns when the operating system asks the daemon to stop, so it can stop what it runs first: a
/// termination, interrupt or hangup signal on macOS and Linux; a Ctrl-C, Ctrl-Break, close, logoff
/// or shutdown on Windows. Never returns if it cannot listen. A process killed outright runs
/// nothing, and the next start's recovery stops what it left (decision 0034).
pub async fn termination() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hangup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::hangup()),
        ) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
            _ = hangup.recv() => {}
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
        let (Ok(mut c), Ok(mut brk), Ok(mut close), Ok(mut logoff), Ok(mut shutdown)) = (
            ctrl_c(),
            ctrl_break(),
            ctrl_close(),
            ctrl_logoff(),
            ctrl_shutdown(),
        ) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = c.recv() => {}
            _ = brk.recv() => {}
            _ = close.recv() => {}
            _ = logoff.recv() => {}
            _ = shutdown.recv() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resolved_windows_path_is_shown_without_its_prefix() {
        for (resolved, shown) in [
            (r"\\?\C:\work\a.txt", r"C:\work\a.txt"),
            (r"\\?\UNC\server\share\a.txt", r"\\server\share\a.txt"),
            (r"C:\work\a.txt", r"C:\work\a.txt"),
        ] {
            assert_eq!(without_prefix(resolved), shown);
        }
    }
}
