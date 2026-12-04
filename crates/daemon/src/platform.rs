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
