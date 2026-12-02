//! The daemon's platform boundary. Nothing else in the daemon may assume an operating system, a path
//! format, a shell, or symlink behavior. A test in tools/platform enforces this.

/// The name of the operating system, for messages and reports only. Never branch on it elsewhere.
pub fn name() -> &'static str {
    std::env::consts::OS
}
