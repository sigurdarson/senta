//! A session's transcript, with secrets redacted before anything is shown or stored (decision 0045).
//!
//! The secrets are values the daemon can know: those in the project's and the copy's environment
//! files, and those of the daemon's own environment variables whose names say they are secret. Every
//! entry passes through here before it reaches a client or the transcript file, so no other path can
//! skip redaction. An agent streams text in parts, and a secret can be split between two parts, so
//! the end of the text that could be the start of a secret is held back until the next part shows
//! whether it is one.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use protocol::{ChangedFile, TranscriptEntry, TurnChanges, TurnOutcome};

use crate::platform;

/// What a secret is replaced with.
pub const REDACTED: &str = "[redacted]";
/// Shorter values are not treated as secrets: redacting every `true` or `3000` would make transcripts
/// unreadable, and values that short are not credentials.
const MIN_SECRET_LEN: usize = 6;
/// Names of environment variables whose values are treated as secret, matched anywhere in the name.
const SECRET_NAMES: &[&str] = &[
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "AUTH",
    "CREDENTIAL",
    "PRIVATE",
];

/// The secrets to redact for a session: values in the environment files of `folders`, and secret
/// variables in `environment`. Longest first, so a secret containing another is redacted whole.
pub fn secrets(
    folders: &[&Path],
    environment: impl Iterator<Item = (String, String)>,
) -> Vec<String> {
    let mut found: Vec<String> = environment
        .filter(|(name, _)| {
            let name = name.to_ascii_uppercase();
            SECRET_NAMES.iter().any(|part| name.contains(part))
        })
        .map(|(_, value)| value)
        .collect();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_env = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".env"));
            if is_env
                && path.is_file()
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                found.extend(env_values(&text));
            }
        }
    }
    found.retain(|value| value.chars().count() >= MIN_SECRET_LEN);
    found.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found.dedup();
    found
}

/// The values in an environment file: `NAME=value` lines, with an optional `export`, and quotes
/// around the value removed. Comments and blank lines are skipped.
fn env_values(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.strip_prefix("export ").unwrap_or(line).split_once('='))
        .map(|(_, value)| {
            let value = value.trim();
            let unquoted = ['"', '\''].iter().find_map(|quote| {
                value
                    .strip_prefix(*quote)
                    .and_then(|rest| rest.strip_suffix(*quote))
            });
            unquoted.unwrap_or(value).to_owned()
        })
        .collect()
}

/// Replaces every secret in `text`.
fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for secret in secrets {
        if out.contains(secret.as_str()) {
            out = out.replace(secret.as_str(), REDACTED);
        }
    }
    out
}

/// Text streamed in parts, redacted as it arrives.
#[derive(Default)]
struct Stream {
    pending: String,
}

impl Stream {
    /// Adds a part and returns what can be shown now. The longest end of the text that is the start
    /// of some secret is kept back.
    fn push(&mut self, part: &str, secrets: &[String]) -> String {
        self.pending.push_str(part);
        self.pending = redact(&self.pending, secrets);
        let held = held_back(&self.pending, secrets);
        let shown = self.pending.len() - held;
        let out = self.pending[..shown].to_owned();
        self.pending.drain(..shown);
        out
    }

    /// Everything still held back, as the stream ends.
    fn flush(&mut self, secrets: &[String]) -> String {
        let out = redact(&self.pending, secrets);
        self.pending.clear();
        out
    }
}

/// The length in bytes of the longest end of `text` that is the start of a secret, but not all of it.
fn held_back(text: &str, secrets: &[String]) -> usize {
    let mut longest = 0;
    for secret in secrets {
        for (start, _) in text.char_indices() {
            let end = &text[start..];
            if end.len() <= longest {
                break;
            }
            if end.len() < secret.len() && secret.starts_with(end) {
                longest = end.len();
                break;
            }
        }
    }
    longest
}

/// The streamed text and thought of one agent: the session's own, or one of its sub-agents. Each
/// keeps its own, so text streamed by two agents at once is never joined (decision 0058).
#[derive(Default)]
struct Lane {
    text: Stream,
    thought: Stream,
}

impl Lane {
    /// Adds what an agent said, and returns what can be shown now.
    fn record(&mut self, entry: TranscriptEntry, secrets: &[String]) -> Vec<TranscriptEntry> {
        let mut out = Vec::new();
        match entry {
            TranscriptEntry::AgentText { text } => {
                out.extend(flushed(&mut self.thought, secrets, Said::Thought));
                let shown = self.text.push(&text, secrets);
                if !shown.is_empty() {
                    out.push(TranscriptEntry::AgentText { text: shown });
                }
            }
            TranscriptEntry::AgentThought { text } => {
                out.extend(flushed(&mut self.text, secrets, Said::Text));
                let shown = self.thought.push(&text, secrets);
                if !shown.is_empty() {
                    out.push(TranscriptEntry::AgentThought { text: shown });
                }
            }
            other => {
                out.extend(self.flush(secrets));
                out.push(redact_entry(other, secrets));
            }
        }
        out
    }

    /// Everything still held back, as the agent's turn ends.
    fn flush(&mut self, secrets: &[String]) -> Vec<TranscriptEntry> {
        let mut out: Vec<TranscriptEntry> = flushed(&mut self.text, secrets, Said::Text).collect();
        out.extend(flushed(&mut self.thought, secrets, Said::Thought));
        out
    }
}

/// A session's transcript: redacts what is recorded, numbers it, and appends it to the session's
/// file, which only its owner can read.
pub struct Transcript {
    secrets: Vec<String>,
    own: Lane,
    subagents: BTreeMap<String, Lane>,
    file: File,
    next: u32,
}

impl Transcript {
    /// Starts an empty transcript at `path`, replacing any there.
    pub fn create(path: &Path, secrets: Vec<String>) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        remove(path)?;
        let file = platform::create_owner_only(path)
            .map_err(|e| format!("could not create {}: {e}", path.display()))?;
        Ok(Self::with(secrets, file, 0))
    }

    /// Opens a transcript kept from an earlier run, to carry on where it ended.
    pub fn open(path: &Path, secrets: Vec<String>) -> Result<Self, String> {
        let kept = read(path).map_or(0, |entries| entries.len());
        let file = platform::append_owner_only(path)
            .map_err(|e| format!("could not open {}: {e}", path.display()))?;
        Ok(Self::with(
            secrets,
            file,
            u32::try_from(kept).unwrap_or(u32::MAX),
        ))
    }

    fn with(secrets: Vec<String>, file: File, next: u32) -> Self {
        Self {
            secrets,
            own: Lane::default(),
            subagents: BTreeMap::new(),
            file,
            next,
        }
    }

    /// Records what happened, and returns what to show, numbered. Streamed text may come out later.
    pub fn record(&mut self, entry: TranscriptEntry) -> Vec<(u32, TranscriptEntry)> {
        let out = match entry {
            TranscriptEntry::FromSubagent { subagent, entry } => {
                let lane = self.subagents.entry(subagent.clone()).or_default();
                lane.record(*entry, &self.secrets)
                    .into_iter()
                    .map(|entry| TranscriptEntry::FromSubagent {
                        subagent: subagent.clone(),
                        entry: Box::new(entry),
                    })
                    .collect()
            }
            other => self.own.record(other, &self.secrets),
        };
        self.write(out)
    }

    /// Ends every stream, as a turn ends, and returns what was still held back.
    pub fn flush(&mut self) -> Vec<(u32, TranscriptEntry)> {
        let mut out = self.own.flush(&self.secrets);
        for (subagent, lane) in &mut self.subagents {
            out.extend(lane.flush(&self.secrets).into_iter().map(|entry| {
                TranscriptEntry::FromSubagent {
                    subagent: subagent.clone(),
                    entry: Box::new(entry),
                }
            }));
        }
        self.write(out)
    }

    /// Text from the session shown outside its transcript, such as its changes, redacted the same
    /// way.
    pub fn redact(&self, text: &str) -> String {
        redact(text, &self.secrets)
    }

    /// A turn's outcome, redacted, since a failure can carry an agent's own words.
    pub fn outcome(&self, outcome: TurnOutcome) -> TurnOutcome {
        match outcome {
            TurnOutcome::Failed { reason } => TurnOutcome::Failed {
                reason: redact(&reason, &self.secrets),
            },
            other => other,
        }
    }

    fn write(&mut self, entries: Vec<TranscriptEntry>) -> Vec<(u32, TranscriptEntry)> {
        entries
            .into_iter()
            .map(|entry| {
                if let Ok(mut line) = serde_json::to_string(&entry) {
                    line.push('\n');
                    if let Err(error) = self.file.write_all(line.as_bytes()) {
                        eprintln!("daemon: could not write a transcript: {error}");
                    }
                }
                let index = self.next;
                self.next += 1;
                (index, entry)
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Said {
    Text,
    Thought,
}

fn flushed(
    stream: &mut Stream,
    secrets: &[String],
    said: Said,
) -> impl Iterator<Item = TranscriptEntry> {
    let text = stream.flush(secrets);
    (!text.is_empty())
        .then_some(match said {
            Said::Text => TranscriptEntry::AgentText { text },
            Said::Thought => TranscriptEntry::AgentThought { text },
        })
        .into_iter()
}

fn redact_entry(entry: TranscriptEntry, secrets: &[String]) -> TranscriptEntry {
    let r = |text: &str| redact(text, secrets);
    match entry {
        TranscriptEntry::Prompt { text } => TranscriptEntry::Prompt { text: r(&text) },
        TranscriptEntry::AgentText { text } => TranscriptEntry::AgentText { text: r(&text) },
        TranscriptEntry::AgentThought { text } => TranscriptEntry::AgentThought { text: r(&text) },
        TranscriptEntry::ToolCall { id, title, status } => TranscriptEntry::ToolCall {
            id,
            title: r(&title),
            status,
        },
        TranscriptEntry::ToolCallUpdate { id, title, status } => TranscriptEntry::ToolCallUpdate {
            id,
            title: title.as_deref().map(r),
            status,
        },
        TranscriptEntry::Permission {
            tool_call,
            title,
            allowed,
        } => TranscriptEntry::Permission {
            tool_call,
            title: title.as_deref().map(r),
            allowed,
        },
        TranscriptEntry::Subagent {
            id,
            title,
            description,
        } => TranscriptEntry::Subagent {
            id,
            title: title.as_deref().map(r),
            description: description.as_deref().map(r),
        },
        TranscriptEntry::FromSubagent { subagent, entry } => TranscriptEntry::FromSubagent {
            subagent,
            entry: Box::new(redact_entry(*entry, secrets)),
        },
        TranscriptEntry::TurnEnd { changes } => TranscriptEntry::TurnEnd {
            changes: changes.map(|changes| TurnChanges {
                files: changes
                    .files
                    .into_iter()
                    .map(|file| ChangedFile {
                        path: r(&file.path),
                        ..file
                    })
                    .collect(),
                ..changes
            }),
        },
    }
}

/// Reads a stored transcript, which was redacted as it was written.
pub fn read(path: &Path) -> Result<Vec<TranscriptEntry>, String> {
    let file = File::open(path).map_err(|e| format!("no transcript: {e}"))?;
    Ok(BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect())
}

pub fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("could not remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Where a session's transcript is kept.
pub fn path(dir: &Path, session: &str) -> PathBuf {
    dir.join(format!("{session}.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "sk-live-0123456789";

    fn secrets() -> Vec<String> {
        vec![SECRET.to_owned(), "hunter22".to_owned()]
    }

    fn texts(entries: &[(u32, TranscriptEntry)]) -> String {
        entries
            .iter()
            .map(|(_, entry)| match entry {
                TranscriptEntry::AgentText { text } => text.clone(),
                _ => String::new(),
            })
            .collect()
    }

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!(
                "senta-transcript-{name}-{}.jsonl",
                std::process::id()
            )))
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_secret_split_across_streamed_parts_is_still_redacted() {
        let file = TempFile::new("split");
        let mut transcript = Transcript::create(&file.0, secrets()).unwrap();
        let mut shown = Vec::new();
        for part in ["the key is sk-li", "ve-01234", "56789 and more"] {
            shown.extend(transcript.record(TranscriptEntry::AgentText { text: part.into() }));
        }
        shown.extend(transcript.flush());
        assert_eq!(texts(&shown), "the key is [redacted] and more");
        let stored = std::fs::read_to_string(&file.0).unwrap();
        assert!(!stored.contains("0123456789") && stored.contains(REDACTED));
        assert!(platform::is_owner_only(&file.0));
        let indexes: Vec<u32> = shown.iter().map(|(index, _)| *index).collect();
        assert_eq!(
            indexes,
            (0..u32::try_from(shown.len()).unwrap()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn text_that_only_looks_like_the_start_of_a_secret_is_shown_once_the_stream_ends() {
        let file = TempFile::new("prefix");
        let mut transcript = Transcript::create(&file.0, secrets()).unwrap();
        let held = transcript.record(TranscriptEntry::AgentText {
            text: "call sk-li".into(),
        });
        assert_eq!(
            texts(&held),
            "call ",
            "the possible start of a secret is held back"
        );
        let flushed = transcript.record(TranscriptEntry::Prompt {
            text: "next".into(),
        });
        assert_eq!(texts(&flushed), "sk-li", "and shown when the text ends");
    }

    #[test]
    fn a_secret_split_while_a_sub_agent_speaks_is_still_redacted() {
        let file = TempFile::new("lanes");
        let mut transcript = Transcript::create(&file.0, secrets()).unwrap();
        let helper = |text: &str| TranscriptEntry::FromSubagent {
            subagent: "helper".into(),
            entry: Box::new(TranscriptEntry::AgentText { text: text.into() }),
        };
        let own = |text: &str| TranscriptEntry::AgentText { text: text.into() };
        let mut shown = Vec::new();
        for entry in [
            own("the key is sk-li"),
            helper("mine is hun"),
            own("ve-0123456789."),
            helper("ter22."),
        ] {
            shown.extend(transcript.record(entry));
        }
        shown.extend(transcript.flush());
        assert_eq!(texts(&shown), "the key is [redacted].");
        let helper_said: String = shown
            .iter()
            .filter_map(|(_, entry)| match entry {
                TranscriptEntry::FromSubagent { subagent, entry } if subagent == "helper" => {
                    match &**entry {
                        TranscriptEntry::AgentText { text } => Some(text.clone()),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        assert_eq!(helper_said, "mine is [redacted].");
        let stored = std::fs::read_to_string(&file.0).unwrap();
        assert!(!stored.contains("0123456789") && !stored.contains("hunter22"));
    }

    #[test]
    fn a_reopened_transcript_carries_on_numbering_where_it_ended() {
        let file = TempFile::new("reopen");
        let mut first = Transcript::create(&file.0, secrets()).unwrap();
        first.record(TranscriptEntry::Prompt { text: "one".into() });
        first.record(TranscriptEntry::Prompt { text: "two".into() });
        drop(first);
        let mut again = Transcript::open(&file.0, secrets()).unwrap();
        let shown = again.record(TranscriptEntry::Prompt {
            text: "three".into(),
        });
        assert_eq!(shown[0].0, 2);
        assert_eq!(read(&file.0).unwrap().len(), 3);
        assert!(platform::is_owner_only(&file.0));
    }

    #[test]
    fn every_kind_of_entry_is_redacted() {
        let file = TempFile::new("kinds");
        let mut transcript = Transcript::create(&file.0, secrets()).unwrap();
        let shown = transcript.record(TranscriptEntry::ToolCall {
            id: "t".into(),
            title: format!("Run curl -H {SECRET}"),
            status: protocol::ToolStatus::Pending,
        });
        assert_eq!(
            shown[0].1,
            TranscriptEntry::ToolCall {
                id: "t".into(),
                title: "Run curl -H [redacted]".into(),
                status: protocol::ToolStatus::Pending,
            }
        );
        let prompt = transcript.record(TranscriptEntry::Prompt {
            text: "use hunter22".into(),
        });
        assert_eq!(
            prompt[0].1,
            TranscriptEntry::Prompt {
                text: "use [redacted]".into()
            }
        );
        assert_eq!(
            transcript.outcome(TurnOutcome::Failed {
                reason: format!("bad {SECRET}")
            }),
            TurnOutcome::Failed {
                reason: "bad [redacted]".into()
            }
        );
        assert_eq!(read(&file.0).unwrap().len(), 2);
    }

    #[test]
    fn secrets_come_from_environment_files_and_secret_variables() {
        let dir = std::env::temp_dir().join(format!("senta-secrets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(".env.local"),
            "# comment\nexport API_URL=\"https://example.invalid\"\nPORT=3000\nDB_PASS='p4ssw0rd!'\n",
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "NOT=from-a-non-env-file\n").unwrap();
        let environment = [
            ("GITHUB_TOKEN".to_owned(), "ghp_abcdefghij".to_owned()),
            ("HOME".to_owned(), "/Users/someone".to_owned()),
            ("SHORT_KEY".to_owned(), "abc".to_owned()),
        ];
        let found = secrets_for(&dir, environment);
        assert_eq!(
            found,
            ["https://example.invalid", "ghp_abcdefghij", "p4ssw0rd!"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn secrets_for(dir: &Path, environment: [(String, String); 3]) -> Vec<String> {
        super::secrets(&[dir], environment.into_iter())
    }
}
