//! Agent sessions the daemon runs, each in its own copy of a project (decisions 0040 to 0042).
//!
//! Starting a session makes a copy, starts the agent in it as a supervised process tree, and opens an
//! Agent Client Protocol session whose working folder is the copy. Everything a session does is sent
//! to every connected client as it happens, and kept in the session's transcript, both redacted
//! (decision 0045). The copy is snapshotted as the
//! session starts and after every turn that changed it, and can be put back at any snapshot
//! (decision 0044).
//!
//! The store, copies and process trees are used from blocking tasks, since git and process control
//! block, and the daemon runs on a single thread.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agents::acp::{
    AgentNotification, AgentRequest, AgentResponse, CancelNotification, ClientRequest,
    ClientResponse, ContentBlock, ContentChunk, Error as AcpError, InitializeRequest,
    NewSessionRequest, PromptRequest, RequestPermissionOutcome, SessionId, SessionUpdate,
    StopReason, TextContent, ToolCallStatus,
};
use agents::{Incoming, Link, ProtocolVersion, permission};
use protocol::{DaemonMessage, Session, Snapshot, ToolStatus, TranscriptEntry, TurnOutcome};
use tokio::sync::{broadcast, mpsc, watch};
use variations::{Copies, Processes, Running, Snapshots, Store, command_spec};

use crate::Hold;
use crate::transcript::{self, Transcript};

/// How long an agent has to start and open a session. Generous, because an agent installed through a
/// package runner may first be downloaded.
const AGENT_START: Duration = Duration::from_secs(120);
/// How long an agent has to exit when asked, before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// How often an agent's process tree is looked at, so a process that leaves it is still known.
const OBSERVE_EVERY: Duration = Duration::from_secs(2);
/// Told to an agent with its next prompt after its copy was restored, since what it remembers of the
/// files may no longer be true.
const RESTORED_NOTE: &str = "Since your last turn, the files in your working folder were restored \
to an earlier snapshot by the person you are working with. Read files again before relying on what \
you remember of them.";
/// How many events a slow client may fall behind before it is disconnected. It then reconnects and
/// is sent the current state.
const EVENT_BACKLOG: usize = 1024;

/// The agents a person can start, by name, as the command that starts each.
pub fn default_agents() -> BTreeMap<String, Vec<String>> {
    // The adapter Claude's makers maintain (decision 0040). It is the person's own install.
    BTreeMap::from([("claude".to_owned(), vec!["claude-agent-acp".to_owned()])])
}

type Tree = Arc<Mutex<Option<Running>>>;
type Shared<T> = Arc<Mutex<T>>;

struct Live {
    info: Session,
    copy: PathBuf,
    transcript: Shared<Transcript>,
    link: Arc<Link>,
    acp_session: SessionId,
    tree: Tree,
    turns: u32,
    /// Whether the copy was restored since the agent's last turn.
    restored: bool,
}

pub struct Sessions {
    store: Arc<Mutex<Store>>,
    copies_dir: PathBuf,
    snapshots: Arc<Snapshots>,
    transcripts_dir: PathBuf,
    agents: BTreeMap<String, Vec<String>>,
    live: Mutex<HashMap<String, Live>>,
    events: broadcast::Sender<DaemonMessage>,
    holds: Arc<watch::Sender<usize>>,
    closing: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs blocking work, such as git or stopping a process tree, off the daemon's only thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| format!("a background task failed: {e}"))?
}

impl Sessions {
    pub fn new(
        store: Store,
        copies_dir: PathBuf,
        snapshots: Snapshots,
        transcripts_dir: PathBuf,
        agents: BTreeMap<String, Vec<String>>,
        holds: Arc<watch::Sender<usize>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(Mutex::new(store)),
            copies_dir,
            snapshots: Arc::new(snapshots),
            transcripts_dir,
            agents,
            live: Mutex::new(HashMap::new()),
            events: broadcast::Sender::new(EVENT_BACKLOG),
            holds,
            closing: AtomicBool::new(false),
        })
    }

    /// What a client that has just connected needs to see.
    pub fn state(&self) -> DaemonMessage {
        let mut sessions: Vec<Session> = lock(&self.live)
            .values()
            .map(|live| live.info.clone())
            .collect();
        sessions.sort_by(|a, b| a.id.cmp(&b.id));
        DaemonMessage::State {
            agents: self.agents.keys().cloned().collect(),
            sessions,
        }
    }

    /// Events for every client. Subscribe before reading the state, so nothing falls in between.
    pub fn subscribe(&self) -> broadcast::Receiver<DaemonMessage> {
        self.events.subscribe()
    }

    /// Records an entry in a session's transcript and sends what it shows, redacted, to every client.
    fn emit(&self, session: &str, transcript: &Mutex<Transcript>, entry: TranscriptEntry) {
        let shown = lock(transcript).record(entry);
        self.send_entries(session, shown);
    }

    fn send_entries(&self, session: &str, entries: Vec<(u32, TranscriptEntry)>) {
        for (index, entry) in entries {
            let _ = self.events.send(DaemonMessage::Transcript {
                session: session.to_owned(),
                index,
                entry,
            });
        }
    }

    /// A live session's transcript so far.
    pub fn history(&self, session: &str) -> Result<Vec<TranscriptEntry>, String> {
        // Only the id of a running session is used to find a file, never one a client made up.
        if !lock(&self.live).contains_key(session) {
            return Err(format!("no session {session}"));
        }
        transcript::read(&transcript::path(&self.transcripts_dir, session))
    }

    /// Starts `agent` in a new copy of `project` at `base`.
    pub async fn start(
        self: &Arc<Self>,
        request: u32,
        project: String,
        base: String,
        agent: String,
    ) -> Result<(), String> {
        let command = self
            .agents
            .get(&agent)
            .cloned()
            .ok_or_else(|| format!("no agent named {agent}"))?;
        if self.closing.load(Ordering::SeqCst) {
            return Err("the daemon is stopping".to_owned());
        }
        let parts = Parts {
            store: Arc::clone(&self.store),
            copies_dir: self.copies_dir.clone(),
            snapshots: Arc::clone(&self.snapshots),
            transcripts_dir: self.transcripts_dir.clone(),
        };
        let (repo, at, name) = (PathBuf::from(&project), base.clone(), agent.clone());
        let Prepared {
            copy,
            first,
            transcript,
            running,
            pipes,
        } = blocking(move || parts.prepare(&repo, &at, &name, &command)).await?;

        let tree: Tree = Arc::new(Mutex::new(Some(running)));
        tokio::spawn(observe(Arc::clone(&tree)));
        let (link, incoming) = Link::new(pipes.stdout, pipes.stdin);
        let link = Arc::new(link);
        let transcript = Arc::new(Mutex::new(transcript));
        tokio::spawn(Arc::clone(self).serve_agent(
            copy.id.clone(),
            copy.path.clone(),
            Arc::clone(&transcript),
            Arc::clone(&link),
            incoming,
        ));
        let opened = match tokio::time::timeout(AGENT_START, open(&link, &copy.path)).await {
            Ok(opened) => opened,
            Err(_) => Err(format!(
                "the agent did not open a session within {} s",
                AGENT_START.as_secs()
            )),
        };
        let acp_session = match opened {
            Ok(acp_session) if !self.closing.load(Ordering::SeqCst) => acp_session,
            failed => {
                self.stop_tree(&tree).await;
                let _ = self.remove_copy(&copy.id).await;
                return Err(failed
                    .err()
                    .unwrap_or_else(|| "the daemon is stopping".to_owned()));
            }
        };
        let info = Session {
            id: copy.id.clone(),
            agent,
            project,
            base,
            busy: false,
            snapshots: vec![snapshot(first)],
        };
        lock(&self.live).insert(
            copy.id,
            Live {
                info: info.clone(),
                copy: copy.path,
                transcript,
                link,
                acp_session,
                tree,
                turns: 0,
                restored: false,
            },
        );
        let _ = self.events.send(DaemonMessage::SessionStarted {
            request,
            session: info,
        });
        Ok(())
    }

    /// Sends a prompt. The turn runs on its own; its end is announced to every client.
    pub fn prompt(self: &Arc<Self>, session: &str, text: String) -> Result<(), String> {
        let (link, acp_session, copy, transcript, turn, restored) = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if found.info.busy {
                return Err("a turn is already running in this session".to_owned());
            }
            found.info.busy = true;
            found.turns += 1;
            (
                Arc::clone(&found.link),
                found.acp_session.clone(),
                found.copy.clone(),
                Arc::clone(&found.transcript),
                found.turns,
                std::mem::take(&mut found.restored),
            )
        };
        self.emit(
            session,
            &transcript,
            TranscriptEntry::Prompt { text: text.clone() },
        );
        // A running turn keeps the daemon from stopping when idle (decision 0041).
        let hold = Hold::new(Arc::clone(&self.holds));
        let this = Arc::clone(self);
        let session = session.to_owned();
        tokio::spawn(async move {
            let _hold = hold;
            let mut prompt = Vec::new();
            if restored {
                prompt.push(ContentBlock::Text(TextContent::new(RESTORED_NOTE)));
            }
            prompt.push(ContentBlock::Text(TextContent::new(text)));
            let request = PromptRequest::new(acp_session, prompt);
            let outcome = match link.request(ClientRequest::PromptRequest(request)).await {
                Ok(AgentResponse::PromptResponse(response)) => outcome(response.stop_reason),
                Ok(_) => TurnOutcome::Failed {
                    reason: "the agent sent an unexpected answer".to_owned(),
                },
                Err(error) => TurnOutcome::Failed {
                    reason: error.to_string(),
                },
            };
            // Snapshotted before the turn is announced as over, so a client never sees a finished
            // turn without its snapshot. A cancelled or failed turn may still have changed files.
            let snapshots = Arc::clone(&this.snapshots);
            let id = session.clone();
            let taken =
                blocking(move || snapshots.snapshot(&id, &copy, &format!("turn {turn}"))).await;
            // Text held back in case it was the start of a secret is shown as the turn ends.
            let rest = lock(&transcript).flush();
            this.send_entries(&session, rest);
            let outcome = lock(&transcript).outcome(outcome);
            this.finish(&session, taken.map(|taken| taken.into_iter().collect()));
            let _ = this
                .events
                .send(DaemonMessage::TurnEnded { session, outcome });
        });
        Ok(())
    }

    /// Records snapshots that were taken, tells every client, and ends the session's busy state.
    fn finish(&self, session: &str, taken: Result<Vec<variations::Snapshot>, String>) {
        let taken = taken.unwrap_or_else(|error| {
            eprintln!("daemon: could not snapshot a session: {error}");
            vec![]
        });
        let made: Vec<Snapshot> = taken.into_iter().map(snapshot).collect();
        if let Some(live) = lock(&self.live).get_mut(session) {
            live.info.snapshots.extend(made.iter().cloned());
            live.info.busy = false;
        }
        for snapshot in made {
            let _ = self.events.send(DaemonMessage::Snapshot {
                session: session.to_owned(),
                snapshot,
            });
        }
    }

    /// Puts a session's copy back as it was at `target`, one of its snapshots.
    pub async fn restore(&self, session: &str, target: &str) -> Result<(), String> {
        let (copy, label) = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if found.info.busy {
                return Err("a turn is running in this session".to_owned());
            }
            let label = found
                .info
                .snapshots
                .iter()
                .find(|snapshot| snapshot.id == target)
                .map(|snapshot| snapshot.label.clone())
                .ok_or_else(|| format!("no snapshot {target} in this session"))?;
            found.info.busy = true;
            (found.copy.clone(), label)
        };
        let snapshots = Arc::clone(&self.snapshots);
        let (id, to) = (session.to_owned(), target.to_owned());
        let restored = blocking(move || {
            snapshots.restore(
                &id,
                &copy,
                &to,
                &format!("before restoring {label}"),
                &format!("restored {label}"),
            )
        })
        .await;
        let error = restored.as_ref().err().cloned();
        if error.is_none()
            && let Some(live) = lock(&self.live).get_mut(session)
        {
            live.restored = true;
        }
        self.finish(session, restored);
        if let Some(error) = error {
            return Err(error);
        }
        let _ = self.events.send(DaemonMessage::Restored {
            session: session.to_owned(),
            snapshot: target.to_owned(),
        });
        Ok(())
    }

    /// Removes a copy, its snapshots and its transcript.
    async fn remove_copy(&self, id: &str) -> Result<(), String> {
        let store = Arc::clone(&self.store);
        let snapshots = Arc::clone(&self.snapshots);
        let transcript_path = transcript::path(&self.transcripts_dir, id);
        let (copies_dir, id) = (self.copies_dir.clone(), id.to_owned());
        blocking(move || {
            transcript::remove(&transcript_path)?;
            snapshots.remove(&id)?;
            Copies::new(&lock(&store), copies_dir)
                .remove(&id)
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Asks the agent to end the current turn early. The turn's end is announced as usual.
    pub fn cancel(&self, session: &str) -> Result<(), String> {
        let live = lock(&self.live);
        let found = live
            .get(session)
            .ok_or_else(|| format!("no session {session}"))?;
        found
            .link
            .notify(&agents::acp::ClientNotification::CancelNotification(
                CancelNotification::new(found.acp_session.clone()),
            ));
        Ok(())
    }

    /// Stops a session's agent and removes its copy.
    pub async fn discard(&self, session: &str) -> Result<(), String> {
        let live = lock(&self.live)
            .remove(session)
            .ok_or_else(|| format!("no session {session}"))?;
        self.stop_tree(&live.tree).await;
        let removed = self.remove_copy(session).await;
        let _ = self.events.send(DaemonMessage::SessionEnded {
            session: session.to_owned(),
            reason: "discarded".to_owned(),
        });
        removed
    }

    /// Stops every agent, as the daemon stops. Their copies are kept, still recorded (decision 0041).
    pub async fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let all: Vec<Live> = lock(&self.live).drain().map(|(_, live)| live).collect();
        for live in all {
            self.stop_tree(&live.tree).await;
        }
    }

    async fn stop_tree(&self, tree: &Tree) {
        let Some(running) = lock(tree).take() else {
            return;
        };
        let store = Arc::clone(&self.store);
        let stopped = blocking(move || {
            Processes::new(&lock(&store))
                .stop(running, STOP_GRACE)
                .map_err(|e| e.to_string())
        })
        .await;
        match stopped {
            Ok(stopped) if !stopped.survivors.is_empty() => {
                eprintln!(
                    "daemon: {} process(es) of an agent survived being stopped",
                    stopped.survivors.len()
                );
            }
            Ok(_) => {}
            Err(error) => eprintln!("daemon: could not stop an agent: {error}"),
        }
    }

    /// Answers what the agent asks and passes on what it reports, until its output ends.
    async fn serve_agent(
        self: Arc<Self>,
        session: String,
        copy: PathBuf,
        transcript: Shared<Transcript>,
        link: Arc<Link>,
        mut incoming: mpsc::UnboundedReceiver<Incoming>,
    ) {
        while let Some(message) = incoming.recv().await {
            match message {
                Incoming::Request {
                    id,
                    request: AgentRequest::RequestPermissionRequest(asked),
                } => {
                    let answer = permission::answer(&asked, &copy);
                    let allowed = permission::judge(&asked, &copy) == permission::Verdict::Allow
                        && matches!(answer.outcome, RequestPermissionOutcome::Selected(_));
                    link.respond(&id, Ok(ClientResponse::RequestPermissionResponse(answer)));
                    self.emit(
                        &session,
                        &transcript,
                        TranscriptEntry::Permission {
                            tool_call: asked.tool_call.tool_call_id.to_string(),
                            title: asked.tool_call.fields.title.clone(),
                            allowed,
                        },
                    );
                }
                // No other capability is offered, so the agent should not ask for one.
                Incoming::Request { id, .. } => {
                    link.respond(&id, Err(AcpError::method_not_found()));
                }
                Incoming::Notification(AgentNotification::SessionNotification(notification)) => {
                    if let Some(entry) = entry(notification.update) {
                        self.emit(&session, &transcript, entry);
                    }
                }
                Incoming::Notification(_) => {}
            }
        }
        // The agent's output ended: it exited or is about to. Its copy is kept.
        let ended = lock(&self.live).remove(&session);
        if let Some(live) = ended {
            self.stop_tree(&live.tree).await;
            let _ = self.events.send(DaemonMessage::SessionEnded {
                session,
                reason: "the agent exited".to_owned(),
            });
        }
    }
}

/// What starting a session needs from the daemon, to use off its thread.
struct Parts {
    store: Arc<Mutex<Store>>,
    copies_dir: PathBuf,
    snapshots: Arc<Snapshots>,
    transcripts_dir: PathBuf,
}

/// A copy with its first snapshot, an empty transcript, and its agent started.
struct Prepared {
    copy: variations::CopyRecord,
    first: variations::Snapshot,
    transcript: Transcript,
    running: Running,
    pipes: variations::Pipes,
}

impl Parts {
    /// Makes a copy of `repo` at `at`, snapshots it, starts its transcript and starts the agent in it.
    /// If any step fails, everything made so far is removed again.
    fn prepare(
        &self,
        repo: &Path,
        at: &str,
        name: &str,
        command: &[String],
    ) -> Result<Prepared, String> {
        let store = lock(&self.store);
        let copies = Copies::new(&store, self.copies_dir.clone());
        let copy = copies.create(repo, at).map_err(|e| e.to_string())?;
        let transcript_path = transcript::path(&self.transcripts_dir, &copy.id);
        let started = self
            .snapshots
            .start(&copy.id, &copy.path, "start")
            .map_err(|e| format!("could not take the first snapshot: {e}"))
            .and_then(|first| {
                let environment = std::env::vars_os().filter_map(|(name, value)| {
                    Some((name.into_string().ok()?, value.into_string().ok()?))
                });
                let secrets = transcript::secrets(&[repo, &copy.path], environment);
                Transcript::create(&transcript_path, secrets).map(|t| (first, t))
            })
            .and_then(|(first, transcript)| {
                command_spec(command, copy.path.clone())
                    .map_err(|e| e.to_string())
                    .and_then(|spec| {
                        Processes::new(&store)
                            .start_piped(&spec)
                            .map_err(|e| e.to_string())
                    })
                    .map(|(running, pipes)| (first, transcript, running, pipes))
            });
        match started {
            Ok((first, transcript, running, pipes)) => Ok(Prepared {
                copy,
                first,
                transcript,
                running,
                pipes,
            }),
            Err(error) => {
                let _ = transcript::remove(&transcript_path);
                let _ = self.snapshots.remove(&copy.id);
                let _ = copies.remove(&copy.id);
                Err(format!("could not start {name}: {error}"))
            }
        }
    }
}

/// Opens the protocol connection and a session in `copy`.
async fn open(link: &Link, copy: &Path) -> Result<SessionId, String> {
    let initialize = ClientRequest::InitializeRequest(InitializeRequest::new(ProtocolVersion::V1));
    match link.request(initialize).await {
        Ok(AgentResponse::InitializeResponse(response))
            if response.protocol_version == ProtocolVersion::V1 => {}
        Ok(AgentResponse::InitializeResponse(_)) => {
            return Err("the agent does not speak version 1 of the protocol".to_owned());
        }
        Ok(_) => return Err("the agent sent an unexpected answer".to_owned()),
        Err(error) => return Err(error.to_string()),
    }
    let new = ClientRequest::NewSessionRequest(NewSessionRequest::new(copy));
    match link.request(new).await {
        Ok(AgentResponse::NewSessionResponse(response)) => Ok(response.session_id),
        Ok(_) => Err("the agent sent an unexpected answer".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// Records an agent's descendants regularly, until its tree is stopped (decision 0034).
async fn observe(tree: Tree) {
    loop {
        tokio::time::sleep(OBSERVE_EVERY).await;
        let tree = Arc::clone(&tree);
        let running = tokio::task::spawn_blocking(move || {
            lock(&tree).as_mut().map(Running::observe).is_some()
        })
        .await
        .unwrap_or(false);
        if !running {
            return;
        }
    }
}

fn snapshot(taken: variations::Snapshot) -> Snapshot {
    Snapshot {
        id: taken.id,
        label: taken.label,
    }
}

fn outcome(stop: StopReason) -> TurnOutcome {
    match stop {
        StopReason::EndTurn => TurnOutcome::Completed,
        StopReason::Cancelled => TurnOutcome::Cancelled,
        StopReason::Refusal => TurnOutcome::Refused,
        StopReason::MaxTokens | StopReason::MaxTurnRequests => TurnOutcome::Limit,
        _ => TurnOutcome::Failed {
            reason: "the agent ended the turn for an unknown reason".to_owned(),
        },
    }
}

fn text(chunk: ContentChunk) -> Option<String> {
    match chunk.content {
        ContentBlock::Text(text) => Some(text.text),
        _ => None,
    }
}

fn status(status: ToolCallStatus) -> ToolStatus {
    match status {
        ToolCallStatus::InProgress => ToolStatus::InProgress,
        ToolCallStatus::Completed => ToolStatus::Completed,
        ToolCallStatus::Failed => ToolStatus::Failed,
        _ => ToolStatus::Pending,
    }
}

/// The transcript entry for what an agent reported, if it is one a person needs to see.
fn entry(update: SessionUpdate) -> Option<TranscriptEntry> {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            text(chunk).map(|text| TranscriptEntry::AgentText { text })
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            text(chunk).map(|text| TranscriptEntry::AgentThought { text })
        }
        SessionUpdate::ToolCall(call) => Some(TranscriptEntry::ToolCall {
            id: call.tool_call_id.to_string(),
            title: call.title,
            status: status(call.status),
        }),
        SessionUpdate::ToolCallUpdate(update) => Some(TranscriptEntry::ToolCallUpdate {
            id: update.tool_call_id.to_string(),
            title: update.fields.title,
            status: update.fields.status.map(status),
        }),
        // The person's own prompt is recorded when it is sent; the rest is not shown yet.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::acp::{ToolCall, ToolCallUpdate, ToolCallUpdateFields};

    #[test]
    fn agent_reports_become_transcript_entries() {
        let chunk = |text: &str| ContentChunk::new(ContentBlock::Text(TextContent::new(text)));
        assert_eq!(
            entry(SessionUpdate::AgentMessageChunk(chunk("hi"))),
            Some(TranscriptEntry::AgentText { text: "hi".into() })
        );
        assert_eq!(
            entry(SessionUpdate::ToolCall(ToolCall::new("t", "Edit a.ts"))),
            Some(TranscriptEntry::ToolCall {
                id: "t".into(),
                title: "Edit a.ts".into(),
                status: ToolStatus::Pending,
            })
        );
        assert_eq!(
            entry(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "t",
                ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
            ))),
            Some(TranscriptEntry::ToolCallUpdate {
                id: "t".into(),
                title: None,
                status: Some(ToolStatus::Completed),
            })
        );
        assert_eq!(entry(SessionUpdate::UserMessageChunk(chunk("me"))), None);
    }

    #[test]
    fn only_a_finished_turn_counts_as_completed() {
        assert_eq!(outcome(StopReason::EndTurn), TurnOutcome::Completed);
        assert_eq!(outcome(StopReason::Cancelled), TurnOutcome::Cancelled);
        assert_eq!(outcome(StopReason::Refusal), TurnOutcome::Refused);
        assert_eq!(outcome(StopReason::MaxTokens), TurnOutcome::Limit);
    }
}
