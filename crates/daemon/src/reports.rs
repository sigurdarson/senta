//! Writes a local report when the daemon panics. Nothing is uploaded. See docs/decisions/0027.
//!
//! Reports share their format and file naming with the desktop app's, so both sort by time in the
//! same folder and are pruned together.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const REDACTED: &str = "[redacted]";

/// Installs a panic hook that writes a report into `dir`, then runs the default hook as before.
/// `secrets`, such as the connection token, are redacted from every report.
pub fn install(dir: PathBuf, secrets: Vec<String>) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = panic_message(info.payload());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let report = Report {
            time: SystemTime::now(),
            message: &message,
            location: location.as_deref(),
            backtrace: &backtrace,
        };
        if let Err(error) = write_report(&dir, &report, &secrets) {
            eprintln!("daemon: could not write a panic report: {error}");
        }
        default_hook(info);
    }));
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic without a message".to_owned()
    }
}

pub struct Report<'a> {
    pub time: SystemTime,
    pub message: &'a str,
    pub location: Option<&'a str>,
    pub backtrace: &'a str,
}

/// Writes one report file and returns its path.
pub fn write_report(
    dir: &Path,
    report: &Report<'_>,
    secrets: &[String],
) -> std::io::Result<PathBuf> {
    let time = iso8601(report.time);
    let json = serde_json::json!({
        "source": "daemon",
        "time": time,
        "daemonVersion": env!("CARGO_PKG_VERSION"),
        "platform": crate::platform::name(),
        "message": report.message,
        "location": report.location,
        "stack": report.backtrace,
    });
    let text = serde_json::to_string_pretty(&json).map_err(std::io::Error::other)?;
    let name = format!(
        "{}-daemon-{}.json",
        time.replace([':', '.'], "-"),
        std::process::id()
    );
    let path = dir.join(name);
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, redact(&text, secrets) + "\n")?;
    Ok(path)
}

/// Replaces every occurrence of each non-empty secret.
pub fn redact(text: &str, secrets: &[String]) -> String {
    secrets
        .iter()
        .filter(|secret| !secret.is_empty())
        .fold(text.to_owned(), |result, secret| {
            result.replace(secret.as_str(), REDACTED)
        })
}

/// Formats a time as UTC with milliseconds, such as `2026-12-02T10:20:30.456Z`, the same form the
/// desktop app writes. Times before 1970 are written as the epoch.
pub fn iso8601(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since_epoch.as_secs();
    let days = seconds / 86_400;
    let second_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let mut out = String::with_capacity(24);
    let _ = write!(
        out,
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        second_of_day / 3600,
        (second_of_day % 3600) / 60,
        second_of_day % 60,
        since_epoch.subsec_millis()
    );
    out
}

/// Converts days since 1970-01-01 to a calendar date, using Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(millis: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(millis)
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("senta-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn formats_known_times() {
        assert_eq!(iso8601(at(0)), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso8601(at(951_782_400_000)), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso8601(at(1_796_206_830_456)), "2026-12-02T10:20:30.456Z");
        assert_eq!(iso8601(at(4_107_542_399_999)), "2100-02-28T23:59:59.999Z");
        assert_eq!(iso8601(at(4_107_542_400_000)), "2100-03-01T00:00:00.000Z");
    }

    #[test]
    fn redacts_every_occurrence_and_ignores_empty_secrets() {
        let secrets = vec!["abc".to_owned(), String::new()];
        assert_eq!(redact("abc and abc", &secrets), "[redacted] and [redacted]");
        assert_eq!(redact("unchanged", &[String::new()]), "unchanged");
    }

    #[test]
    fn writes_a_redacted_report_named_like_the_apps() {
        let dir = TempDir::new("daemon-report");
        let token = "f".repeat(64);
        let message = format!("failed with {token}");
        let path = write_report(
            &dir.0,
            &Report {
                time: at(1_796_206_830_456),
                message: &message,
                location: Some("src/main.rs:1:1"),
                backtrace: "frames",
            },
            std::slice::from_ref(&token),
        )
        .unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("2026-12-02T10-20-30-456Z-daemon-"),
            "{name}"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(&token), "{text}");
        let report: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(report["source"], "daemon");
        assert_eq!(report["message"], "failed with [redacted]");
        assert_eq!(report["location"], "src/main.rs:1:1");
    }

    #[test]
    fn a_panic_writes_a_report() {
        let dir = TempDir::new("daemon-panic");
        install(dir.0.clone(), vec!["secret-token".to_owned()]);
        let result = std::panic::catch_unwind(|| panic!("test panic with secret-token"));
        let _ = std::panic::take_hook();
        assert!(result.is_err());
        let reports: Vec<_> = std::fs::read_dir(&dir.0).unwrap().collect();
        assert_eq!(reports.len(), 1);
        let path = reports.into_iter().next().unwrap().unwrap().path();
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("test panic with [redacted]"), "{text}");
        assert!(!text.contains("secret-token"), "{text}");
    }
}
