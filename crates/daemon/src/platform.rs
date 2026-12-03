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
