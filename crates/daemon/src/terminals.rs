//! Terminals in sessions' copies, owned by the daemon so they keep running when the window closes
//! (decision 0052).
//!
//! What a terminal prints goes to every client as it comes, in batches, and the most recent part is
//! kept in memory so a client that opens the terminal later sees where it is. It is never written
//! to disk or a log: a terminal shows whatever its programs print, secrets included, as a terminal
//! window would.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use protocol::{DaemonMessage, TerminalInfo};
use tokio::sync::{broadcast, mpsc};
use variations::{Processes, Store, Terminal};

/// How much recent output is kept per terminal, for a client that opens it later.
const KEPT_OUTPUT: usize = 256 * 1024;
/// The most output sent in one message.
const BATCH: usize = 64 * 1024;
/// How often a terminal's process tree is looked at (decision 0034).
const OBSERVE_EVERY: Duration = Duration::from_secs(2);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Open {
    session: String,
    terminal: Arc<Mutex<Option<Terminal>>>,
    input: std_mpsc::Sender<Vec<u8>>,
    kept: Arc<Mutex<VecDeque<u8>>>,
}

pub struct Terminals {
    store: Arc<Mutex<Store>>,
    events: broadcast::Sender<DaemonMessage>,
    open: Mutex<HashMap<String, Open>>,
}

impl Terminals {
    pub fn new(store: Arc<Mutex<Store>>, events: broadcast::Sender<DaemonMessage>) -> Arc<Self> {
        Arc::new(Self {
            store,
            events,
            open: Mutex::new(HashMap::new()),
        })
    }

    /// Every open terminal, for a client that has just connected.
    pub fn list(&self) -> Vec<TerminalInfo> {
        let mut all: Vec<TerminalInfo> = lock(&self.open)
            .iter()
            .map(|(id, open)| TerminalInfo {
                id: id.clone(),
                session: open.session.clone(),
            })
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    /// Opens a terminal for `session` in `dir`.
    pub async fn open(
        self: &Arc<Self>,
        request: u32,
        session: &str,
        dir: &Path,
        cols: u16,
        rows: u16,
    ) -> Result<(), String> {
        let store = Arc::clone(&self.store);
        let at = dir.to_path_buf();
        let (terminal, io) = tokio::task::spawn_blocking(move || {
            Processes::new(&lock(&store))
                .open_terminal(&at, cols, rows)
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;
        let id = terminal.id().to_owned();
        let terminal = Arc::new(Mutex::new(Some(terminal)));
        let kept = Arc::new(Mutex::new(VecDeque::new()));
        let (input, typed) = std_mpsc::channel::<Vec<u8>>();
        let mut writer = io.input;
        std::thread::spawn(move || {
            for bytes in typed {
                if writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    return;
                }
            }
        });
        let (chunks, mut received) = mpsc::unbounded_channel::<Vec<u8>>();
        let mut output = io.output;
        // Read until the output ends, as it must be, so the terminal can always close.
        std::thread::spawn(move || {
            let mut buffer = vec![0_u8; 16 * 1024];
            while let Ok(read) = output.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                let _ = chunks.send(buffer[..read].to_vec());
            }
        });
        lock(&self.open).insert(
            id.clone(),
            Open {
                session: session.to_owned(),
                terminal: Arc::clone(&terminal),
                input,
                kept: Arc::clone(&kept),
            },
        );
        let this = Arc::clone(self);
        let (forward_id, forward_kept) = (id.clone(), Arc::clone(&kept));
        tokio::spawn(async move {
            let mut text = Utf8::default();
            while let Some(first) = received.recv().await {
                // Everything already waiting goes out in one message, up to a limit.
                let mut batch = first;
                while batch.len() < BATCH {
                    match received.try_recv() {
                        Ok(more) => batch.extend(more),
                        Err(_) => break,
                    }
                }
                {
                    let mut kept = lock(&forward_kept);
                    kept.extend(&batch);
                    let excess = kept.len().saturating_sub(KEPT_OUTPUT);
                    kept.drain(..excess);
                }
                let data = text.decode(&batch);
                if !data.is_empty() {
                    let _ = this.events.send(DaemonMessage::TerminalOutput {
                        terminal: forward_id.clone(),
                        data,
                    });
                }
            }
            // The output ended: the shell exited, or the terminal was closed.
            this.close(&forward_id).await;
        });
        tokio::spawn(Arc::clone(self).watch(id.clone(), Arc::clone(&terminal)));
        let _ = self.events.send(DaemonMessage::TerminalOpened {
            request,
            terminal: TerminalInfo {
                id,
                session: session.to_owned(),
            },
        });
        Ok(())
    }

    pub fn input(&self, terminal: &str, data: String) -> Result<(), String> {
        let open = lock(&self.open);
        let found = open
            .get(terminal)
            .ok_or_else(|| format!("no terminal {terminal}"))?;
        found
            .input
            .send(data.into_bytes())
            .map_err(|_| "the terminal has closed".to_owned())
    }

    pub fn resize(&self, terminal: &str, cols: u16, rows: u16) -> Result<(), String> {
        let open = lock(&self.open);
        let found = open
            .get(terminal)
            .ok_or_else(|| format!("no terminal {terminal}"))?;
        lock(&found.terminal)
            .as_ref()
            .map_or(Ok(()), |running| running.resize(cols, rows))
            .map_err(|e| e.to_string())
    }

    /// What a terminal printed recently.
    pub fn attach(&self, terminal: &str) -> Result<String, String> {
        let open = lock(&self.open);
        let found = open
            .get(terminal)
            .ok_or_else(|| format!("no terminal {terminal}"))?;
        let kept: Vec<u8> = lock(&found.kept).iter().copied().collect();
        // Kept output may start in the middle of a character; what cannot be read is dropped.
        Ok(Utf8::default().decode(&kept))
    }

    /// Closes a terminal and stops what runs in it. Closing one already closed does nothing.
    pub async fn close(&self, terminal: &str) {
        let Some(open) = lock(&self.open).remove(terminal) else {
            return;
        };
        let running = lock(&open.terminal).take();
        if let Some(running) = running {
            let store = Arc::clone(&self.store);
            let stopped = tokio::task::spawn_blocking(move || {
                Processes::new(&lock(&store)).close_terminal(running)
            })
            .await;
            match stopped {
                Ok(Ok(stopped)) if !stopped.survivors.is_empty() => eprintln!(
                    "daemon: {} process(es) of a terminal survived being stopped",
                    stopped.survivors.len()
                ),
                Ok(Ok(_)) => {}
                Ok(Err(error)) => eprintln!("daemon: could not close a terminal: {error}"),
                Err(error) => eprintln!("daemon: could not close a terminal: {error}"),
            }
        }
        let _ = self.events.send(DaemonMessage::TerminalClosed {
            terminal: terminal.to_owned(),
            session: open.session,
        });
    }

    /// Closes every terminal of a session, as it is discarded.
    pub async fn close_session(&self, session: &str) {
        let ids: Vec<String> = lock(&self.open)
            .iter()
            .filter(|(_, open)| open.session == session)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            self.close(&id).await;
        }
    }

    /// Closes every terminal, as the daemon stops.
    pub async fn shutdown(&self) {
        let ids: Vec<String> = lock(&self.open).keys().cloned().collect();
        for id in ids {
            self.close(&id).await;
        }
    }
}

impl Terminals {
    /// Records a terminal's descendants regularly (decision 0034), and closes it once its shell has
    /// exited. Its output ending says so on macOS and Linux, but on Windows the output stays open
    /// until the terminal is closed, so this is what notices there.
    async fn watch(self: Arc<Self>, id: String, terminal: Arc<Mutex<Option<Terminal>>>) {
        loop {
            tokio::time::sleep(OBSERVE_EVERY).await;
            let watched = Arc::clone(&terminal);
            let state = tokio::task::spawn_blocking(move || {
                lock(&watched).as_mut().map(|running| {
                    running.observe();
                    running.has_exited()
                })
            })
            .await
            .unwrap_or(None);
            match state {
                Some(false) => {}
                Some(true) => {
                    self.close(&id).await;
                    return;
                }
                None => return,
            }
        }
    }
}

/// Turns bytes into text as they arrive, keeping a character split between two reads until the rest
/// of it comes. Bytes that are not text at all are replaced, as a terminal would show them.
#[derive(Default)]
struct Utf8 {
    pending: Vec<u8>,
}

impl Utf8 {
    fn decode(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::new();
        let mut rest: &[u8] = &self.pending;
        loop {
            match std::str::from_utf8(rest) {
                Ok(text) => {
                    out.push_str(text);
                    rest = &[];
                    break;
                }
                Err(error) => {
                    let (valid, after) = rest.split_at(error.valid_up_to());
                    out.push_str(std::str::from_utf8(valid).unwrap_or_default());
                    if let Some(bad) = error.error_len() {
                        out.push(char::REPLACEMENT_CHARACTER);
                        rest = &after[bad..];
                    } else {
                        // The start of a character whose rest has not arrived yet.
                        rest = after;
                        break;
                    }
                }
            }
        }
        self.pending = rest.to_vec();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_split_between_reads_comes_out_whole() {
        let mut text = Utf8::default();
        let bytes = "é ✓".as_bytes();
        assert_eq!(text.decode(&bytes[..1]), "");
        assert_eq!(text.decode(&bytes[1..4]), "é ");
        assert_eq!(text.decode(&bytes[4..]), "✓");
        assert_eq!(text.decode(b"a\xffb"), "a\u{fffd}b");
    }
}
