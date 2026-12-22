//! Agent sessions the daemon runs, each in its own copy of a project (decisions 0040 to 0042).
//!
//! Starting a session makes a copy, starts the agent in it as a supervised process tree, and opens an
//! Agent Client Protocol session whose working folder is the copy. Everything a session does is sent
//! to every connected client as it happens, and kept in the session's transcript, both redacted
//! (decision 0045). The copy is snapshotted as the session starts and after every turn that changed
//! it, and can be put back at any snapshot (decision 0044).
//!
//! A session outlives its agent (decision 0046). It is recorded in the store, so it comes back when
//! the daemon restarts. If its agent is not running, the next prompt starts it again and resumes the
//! agent's own session where the agent can.
//!
//! A session's project can also run in its copy, as a preview, to be seen as the agent changes it
//! (decision 0049).
//!
//! The store, copies and process trees are used from blocking tasks, since git and process control
//! block, and the daemon runs on a single thread.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agents::acp::{
    AgentNotification, AgentRequest, AgentResponse, CancelNotification, ClientCapabilities,
    ClientRequest, ClientResponse, ContentBlock, ContentChunk, Error as AcpError,
    InitializeRequest, LoadSessionRequest, NewSessionRequest, PromptRequest, RequestId,
    RequestPermissionRequest, ResumeSessionRequest, SessionId, SessionUpdate, StateUpdate,
    StopReason, SubagentCapabilities, SubagentUpdate, TextContent, ToolCallStatus,
};
use agents::{Incoming, Link, MaybeUndefined, ProtocolVersion, permission};
use protocol::{
    ChangeKind, ChangedFile, DaemonMessage, FileChange, Preview, Promoted, Session, Snapshot,
    Subagent, SubagentState, ToolStatus, TranscriptEntry, TurnChanges, TurnOutcome,
};
use tokio::sync::{broadcast, mpsc, watch};
use variations::{
    Copies, KeptPoint, Limits, Processes, Running, SessionRecord, Snapshots, Store, command_spec,
};

use crate::Hold;
use crate::asks::{self, Open, Titles};
use crate::terminals::Terminals;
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
/// Told to an agent started again for a session whose earlier conversation it could not bring back.
const CONTINUED_NOTE: &str = "You are continuing earlier work in your working folder, but your \
previous conversation with the person could not be restored. Look at the files to see where things \
stand before relying on any assumption about them.";
/// Told to the agent of a forked session with its first prompt.
const FORKED_NOTE: &str = "Your working folder holds work forked from an earlier session, which \
another agent did. You do not have that conversation. Look at the files to see where things stand.";
/// How many events a slow client may fall behind before it is disconnected. It then reconnects and
/// is sent the current state.
const EVENT_BACKLOG: usize = 1024;

/// The programs the daemon runs for people: the agents they can start, by name, and the GitHub
/// command-line tool, each as a program and its first arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programs {
    pub agents: BTreeMap<String, Vec<String>>,
    pub gh: Vec<String>,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            agents: default_agents(),
            gh: vec!["gh".to_owned()],
        }
    }
}

/// The agents a person can start, by name, as the command that starts each.
pub fn default_agents() -> BTreeMap<String, Vec<String>> {
    // The adapter Claude's makers maintain (decision 0040). It is the person's own install.
    BTreeMap::from([("claude".to_owned(), vec!["claude-agent-acp".to_owned()])])
}

type Tree = Arc<Mutex<Option<Running>>>;
type Shared<T> = Arc<Mutex<T>>;

/// A running agent, connected and in its session.
struct Agent {
    link: Arc<Link>,
    acp_session: SessionId,
    tree: Tree,
}

struct Live {
    info: Session,
    copy: PathBuf,
    transcript: Shared<Transcript>,
    /// The project running in the copy, while the preview runs.
    preview: Option<Tree>,
    /// Whether a preview is being prepared, even if it was stopped meanwhile. Installing cannot be
    /// interrupted, so a new preview waits until it is done rather than install alongside it.
    preparing: bool,
    /// Present while the agent runs.
    agent: Option<Agent>,
    /// Held while the agent is started, so a prompt that comes meanwhile waits for that agent
    /// rather than start another (decision 0068).
    starting: Arc<tokio::sync::Mutex<()>>,
    /// What its agent waits for the person to decide, each also shown in `info`.
    asks: Vec<Open>,
    /// The agent's own id for the session, kept so it can be resumed after the agent restarts.
    agent_session: Option<String>,
    turns: u32,
    /// Notes to give the agent with its next prompt, such as that its files were restored.
    notes: Vec<&'static str>,
    /// Whether the running turn's prompt has reached the agent. Until it has, a cancel is kept
    /// here instead of sent, so it can never reach the agent before the prompt it cancels.
    sent: bool,
    cancelled: bool,
}

impl Live {
    /// Takes the asks that match, so that whoever takes one is the only one to answer it.
    fn take_asks(&mut self, matches: impl Fn(&Open) -> bool) -> Vec<Open> {
        let (taken, left) = std::mem::take(&mut self.asks)
            .into_iter()
            .partition(|ask| matches(ask));
        self.asks = left;
        self.info.asks = self.asks.iter().map(|ask| ask.shown.clone()).collect();
        taken
    }
}

/// The wait for the agent's answer to a turn's prompt, which has already been sent.
type Answering = std::pin::Pin<Box<dyn std::future::Future<Output = agents::link::Answer> + Send>>;

pub struct Sessions {
    store: Arc<Mutex<Store>>,
    /// Where the store is, so long work such as installing a preview's dependencies can use a
    /// connection of its own rather than hold the shared one.
    state_path: PathBuf,
    copies_dir: PathBuf,
    snapshots: Arc<Snapshots>,
    transcripts_dir: PathBuf,
    agents: BTreeMap<String, Vec<String>>,
    gh: Vec<String>,
    live: Mutex<HashMap<String, Live>>,
    events: broadcast::Sender<DaemonMessage>,
    holds: Arc<watch::Sender<usize>>,
    closing: AtomicBool,
    terminals: Arc<Terminals>,
    /// How many times an agent has asked the person, to tell those requests apart.
    asked: AtomicU64,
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

/// The secrets to redact from a session's transcript (decision 0045).
fn secrets_for(project: &Path, copy: &Path) -> Vec<String> {
    let environment = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    transcript::secrets(&[project, copy], environment)
}

impl Sessions {
    pub fn new(
        store: Store,
        state_path: PathBuf,
        copies_dir: PathBuf,
        snapshots: Snapshots,
        transcripts_dir: PathBuf,
        programs: Programs,
        holds: Arc<watch::Sender<usize>>,
    ) -> Arc<Self> {
        let store = Arc::new(Mutex::new(store));
        let events = broadcast::Sender::new(EVENT_BACKLOG);
        Arc::new(Self {
            terminals: Terminals::new(Arc::clone(&store), events.clone()),
            store,
            state_path,
            copies_dir,
            snapshots: Arc::new(snapshots),
            transcripts_dir,
            agents: programs.agents,
            gh: programs.gh,
            live: Mutex::new(HashMap::new()),
            events,
            holds,
            closing: AtomicBool::new(false),
            asked: AtomicU64::new(0),
        })
    }

    /// Brings back the sessions an earlier run recorded, with their agents not running. Each starts
    /// its agent again with its next prompt. Returns how many.
    pub async fn load(&self) -> Result<usize, String> {
        let store = Arc::clone(&self.store);
        let snapshots = Arc::clone(&self.snapshots);
        let transcripts_dir = self.transcripts_dir.clone();
        let loaded = blocking(move || {
            let store = lock(&store);
            let mut loaded = Vec::new();
            for record in store.sessions().map_err(|e| e.to_string())? {
                let Some(copy) = store.copy(&record.id).map_err(|e| e.to_string())? else {
                    continue;
                };
                let kept = store.kept(&record.id).map_err(|e| e.to_string())?;
                // Histories started before decision 0059 borrowed the project's objects; they stop
                // now, while the project is still there.
                match snapshots.keep_own_history(&record.id, &copy.path) {
                    Ok(true) => eprintln!(
                        "daemon: session {} now keeps its own snapshot history",
                        record.id
                    ),
                    Ok(false) => {}
                    Err(reason) => eprintln!("daemon: session {}: {reason}", record.id),
                }
                let taken: Vec<Snapshot> = snapshots
                    .list(&record.id, &copy.path)?
                    .into_iter()
                    .map(|taken| {
                        let mut shown = snapshot(taken);
                        if let Some(point) = kept.iter().find(|point| point.snapshot == shown.id) {
                            shown.kept = Some(point.name.clone());
                            shown.promoted = point.promoted_branch.clone().map(|branch| Promoted {
                                branch,
                                url: point.promoted_url.clone(),
                            });
                        }
                        shown
                    })
                    .collect();
                let secrets = secrets_for(Path::new(&record.project), &copy.path);
                let path = transcript::path(&transcripts_dir, &record.id);
                let subagents =
                    transcript::read(&path).map_or_else(|_| vec![], |entries| announced(&entries));
                let transcript = Transcript::open(&path, secrets)?;
                loaded.push((record, copy.path, taken, transcript, subagents));
            }
            Ok(loaded)
        })
        .await?;
        let count = loaded.len();
        let mut live = lock(&self.live);
        for (record, copy, taken, transcript, subagents) in loaded {
            let info = Session {
                id: record.id.clone(),
                agent: record.agent,
                project: record.project,
                base: record.base,
                busy: false,
                active: false,
                forked_from: record.forked_from,
                title: record.title,
                preview: Preview::Stopped,
                snapshots: taken,
                asks: vec![],
                subagents,
            };
            live.insert(
                record.id,
                Live {
                    info,
                    copy,
                    transcript: Arc::new(Mutex::new(transcript)),
                    preview: None,
                    preparing: false,
                    agent: None,
                    starting: Arc::default(),
                    asks: vec![],
                    agent_session: record.agent_session,
                    turns: record.turns,
                    notes: vec![],
                    sent: false,
                    cancelled: false,
                },
            );
        }
        Ok(count)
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
            terminals: self.terminals.list(),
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

    /// Tells every client how a session stands now.
    fn changed(&self, session: &str) {
        let info = lock(&self.live).get(session).map(|live| live.info.clone());
        if let Some(session) = info {
            let _ = self.events.send(DaemonMessage::SessionChanged { session });
        }
    }

    /// What changed in a session's copy from snapshot `from` to snapshot `to`, redacted like its
    /// transcript (decision 0051).
    pub async fn changes(
        &self,
        session: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<FileChange>, String> {
        let (copy, transcript) = {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            (found.copy.clone(), Arc::clone(&found.transcript))
        };
        let snapshots = Arc::clone(&self.snapshots);
        let (id, from, to) = (session.to_owned(), from.to_owned(), to.to_owned());
        let changes = blocking(move || snapshots.changes(&id, &copy, &from, &to)).await?;
        let transcript = lock(&transcript);
        Ok(changes
            .into_iter()
            .map(|change| FileChange {
                path: transcript.redact(&change.path),
                old_path: change.old_path.map(|path| transcript.redact(&path)),
                kind: match change.kind {
                    variations::ChangeKind::Added => ChangeKind::Added,
                    variations::ChangeKind::Modified => ChangeKind::Modified,
                    variations::ChangeKind::Deleted => ChangeKind::Deleted,
                    variations::ChangeKind::Renamed => ChangeKind::Renamed,
                },
                additions: change.additions,
                deletions: change.deletions,
                binary: change.binary,
                patch: transcript.redact(&change.patch),
                truncated: change.truncated,
            })
            .collect())
    }

    /// What a turn changed, from the snapshot before it to the one it took, without the patches.
    async fn turn_changes(&self, session: &str, from: String, to: &str) -> Option<TurnChanges> {
        match self.changes(session, &from, to).await {
            Ok(files) => Some(TurnChanges {
                from,
                to: to.to_owned(),
                files: files
                    .into_iter()
                    .map(|file| ChangedFile {
                        path: file.path,
                        kind: file.kind,
                        additions: file.additions,
                        deletions: file.deletions,
                    })
                    .collect(),
            }),
            Err(error) => {
                eprintln!("daemon: could not list what a turn changed: {error}");
                None
            }
        }
    }

    /// A session's transcript so far.
    pub fn history(&self, session: &str) -> Result<Vec<TranscriptEntry>, String> {
        // Only the id of a known session is used to find a file, never one a client made up.
        if !lock(&self.live).contains_key(session) {
            return Err(format!("no session {session}"));
        }
        transcript::read(&transcript::path(&self.transcripts_dir, session))
    }

    fn command(&self, agent: &str) -> Result<Vec<String>, String> {
        self.agents
            .get(agent)
            .cloned()
            .ok_or_else(|| format!("no agent named {agent}"))
    }

    /// Starts `agent` in a new copy of `project` at `base`.
    pub async fn start(
        self: &Arc<Self>,
        request: u32,
        project: String,
        base: String,
        agent: String,
    ) -> Result<(), String> {
        let at = base.clone();
        self.create(request, project, base, at, agent, None).await
    }

    /// Starts a new session from snapshot `target` of `session`: a new copy, at the same commit,
    /// holding that snapshot's files, with the same kind of agent in a new conversation, told where
    /// its work came from. The original session is untouched (decision 0047).
    pub async fn fork(
        self: &Arc<Self>,
        request: u32,
        session: &str,
        target: &str,
    ) -> Result<(), String> {
        let (project, base, agent, from_copy, label) = {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            let label = found
                .info
                .snapshots
                .iter()
                .find(|snapshot| snapshot.id == target)
                .map(|snapshot| snapshot.label.clone())
                .ok_or_else(|| format!("no snapshot {target} in this session"))?;
            (
                found.info.project.clone(),
                found.info.base.clone(),
                found.info.agent.clone(),
                found.copy.clone(),
                label,
            )
        };
        project_there(&project)?;
        let at_copy = from_copy.clone();
        let at = blocking(move || Copies::commit_of(&at_copy).map_err(|e| e.to_string())).await?;
        let from = ForkFrom {
            session: session.to_owned(),
            copy: from_copy,
            snapshot: target.to_owned(),
            label: format!("forked from {label}"),
        };
        self.create(request, project, base, at, agent, Some(from))
            .await
    }

    /// Makes a session: a copy of `project` at commit or branch `at`, shown as made from `base`,
    /// optionally filled from another session's snapshot, with `agent` started in it.
    async fn create(
        self: &Arc<Self>,
        request: u32,
        project: String,
        base: String,
        at: String,
        agent: String,
        fork: Option<ForkFrom>,
    ) -> Result<(), String> {
        let command = self.command(&agent)?;
        if self.closing.load(Ordering::SeqCst) {
            return Err("the daemon is stopping".to_owned());
        }
        let parts = Parts {
            store: Arc::clone(&self.store),
            copies_dir: self.copies_dir.clone(),
            snapshots: Arc::clone(&self.snapshots),
            transcripts_dir: self.transcripts_dir.clone(),
        };
        let forked_from = fork.as_ref().map(|from| from.session.clone());
        let plan = Plan {
            repo: PathBuf::from(&project),
            at,
            base: base.clone(),
            name: agent.clone(),
            command,
            fork,
        };
        let Prepared {
            copy,
            taken,
            transcript,
            running,
            pipes,
        } = blocking(move || parts.prepare(&plan)).await?;
        let transcript = Arc::new(Mutex::new(transcript));
        let connected = self
            .connect(&copy.id, &copy.path, &transcript, running, pipes, None)
            .await;
        let (agent_process, _) = match connected {
            Ok(connected) if !self.closing.load(Ordering::SeqCst) => connected,
            failed => {
                if let Ok((agent_process, _)) = failed.as_ref() {
                    self.stop_tree(&agent_process.tree).await;
                }
                let _ = self.remove_copy(&copy.id).await;
                return Err(failed
                    .err()
                    .unwrap_or_else(|| "the daemon is stopping".to_owned()));
            }
        };
        let agent_session = agent_process.acp_session.to_string();
        self.record_agent_session(&copy.id, &agent_session).await;
        let info = Session {
            id: copy.id.clone(),
            agent,
            project,
            base,
            busy: false,
            active: true,
            forked_from: forked_from.clone(),
            title: None,
            preview: Preview::Stopped,
            snapshots: taken.into_iter().map(snapshot).collect(),
            asks: vec![],
            subagents: vec![],
        };
        lock(&self.live).insert(
            copy.id,
            Live {
                info: info.clone(),
                copy: copy.path,
                transcript,
                preview: None,
                preparing: false,
                agent: Some(agent_process),
                starting: Arc::default(),
                asks: vec![],
                agent_session: Some(agent_session),
                turns: 0,
                notes: if forked_from.is_some() {
                    vec![FORKED_NOTE]
                } else {
                    vec![]
                },
                sent: false,
                cancelled: false,
            },
        );
        let _ = self.events.send(DaemonMessage::SessionStarted {
            request,
            session: info,
        });
        Ok(())
    }

    async fn record_agent_session(&self, id: &str, agent_session: &str) {
        let store = Arc::clone(&self.store);
        let (id, agent_session) = (id.to_owned(), agent_session.to_owned());
        let recorded = blocking(move || {
            lock(&store)
                .set_session_agent_session(&id, &agent_session)
                .map_err(|e| e.to_string())
        })
        .await;
        if let Err(error) = recorded {
            eprintln!("daemon: could not record a session: {error}");
        }
    }

    /// Talks to an agent that was just started in `copy`, and opens its session: the earlier one if
    /// `resume` names it and the agent can bring it back, otherwise a new one. Returns the agent, and
    /// whether the earlier session was brought back. The agent is stopped again if this fails.
    async fn connect(
        self: &Arc<Self>,
        session: &str,
        copy: &Path,
        transcript: &Shared<Transcript>,
        running: Running,
        pipes: variations::Pipes,
        resume: Option<String>,
    ) -> Result<(Agent, bool), String> {
        let tree: Tree = Arc::new(Mutex::new(Some(running)));
        tokio::spawn(observe(Arc::clone(&tree)));
        let (link, incoming) = Link::new(pipes.stdout, pipes.stdin);
        let link = Arc::new(link);
        let replaying = Arc::new(AtomicBool::new(false));
        tokio::spawn(Arc::clone(self).serve_agent(
            Served {
                session: session.to_owned(),
                copy: copy.to_path_buf(),
                transcript: Arc::clone(transcript),
                link: Arc::clone(&link),
                tree: Arc::clone(&tree),
                replaying: Arc::clone(&replaying),
            },
            incoming,
        ));
        let opening = open(&link, copy, resume, &replaying);
        let opened = match tokio::time::timeout(AGENT_START, opening).await {
            Ok(opened) => opened,
            Err(_) => Err(format!(
                "the agent did not open a session within {} s",
                AGENT_START.as_secs()
            )),
        };
        match opened {
            Ok((acp_session, resumed)) => Ok((
                Agent {
                    link,
                    acp_session,
                    tree,
                },
                resumed,
            )),
            Err(error) => {
                self.stop_tree(&tree).await;
                Err(error)
            }
        }
    }

    /// Starts a session's agent unless it is running, as its next prompt needs it, and resumes its
    /// conversation if the agent can.
    pub async fn wake(self: &Arc<Self>, session: &str) -> Result<(), String> {
        let starting = lock(&self.live)
            .get(session)
            .map(|live| Arc::clone(&live.starting))
            .ok_or_else(|| format!("no session {session}"))?;
        let _starting = starting.lock().await;
        let (agent, copy, transcript, resume) = {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if found.agent.is_some() {
                return Ok(());
            }
            (
                found.info.agent.clone(),
                found.copy.clone(),
                Arc::clone(&found.transcript),
                found.agent_session.clone(),
            )
        };
        let command = self.command(&agent)?;
        let store = Arc::clone(&self.store);
        let at = copy.clone();
        let (running, pipes) = blocking(move || {
            command_spec(&command, at)
                .map_err(|e| e.to_string())
                .and_then(|spec| {
                    Processes::new(&lock(&store))
                        .start_piped(&spec)
                        .map_err(|e| e.to_string())
                })
        })
        .await
        .map_err(|e| format!("could not start {agent}: {e}"))?;
        let (agent_process, resumed) = self
            .connect(session, &copy, &transcript, running, pipes, resume)
            .await?;
        let agent_session = agent_process.acp_session.to_string();
        if !resumed {
            self.record_agent_session(session, &agent_session).await;
        }
        let stale = {
            let mut live = lock(&self.live);
            match live.get_mut(session) {
                Some(found) if !self.closing.load(Ordering::SeqCst) => {
                    found.info.active = true;
                    found.agent_session = Some(agent_session);
                    if !resumed {
                        found.notes.push(CONTINUED_NOTE);
                    }
                    found.agent = Some(agent_process);
                    None
                }
                // Discarded, or the daemon is stopping, while the agent started.
                _ => Some(agent_process),
            }
        };
        if let Some(stale) = stale {
            self.stop_tree(&stale.tree).await;
            return Err("the session ended while its agent started".to_owned());
        }
        self.changed(session);
        Ok(())
    }

    /// Sends a prompt. The turn runs on its own; its end is announced to every client. If the agent
    /// is not running, it is started first.
    pub fn prompt(self: &Arc<Self>, session: &str, text: String) -> Result<(), String> {
        let (running, copy, transcript, turn, before) = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if found.info.busy {
                return Err("a turn is already running in this session".to_owned());
            }
            found.info.busy = true;
            found.turns += 1;
            found.sent = false;
            found.cancelled = false;
            (
                found.agent.is_some(),
                found.copy.clone(),
                Arc::clone(&found.transcript),
                found.turns,
                // Nothing else snapshots the copy while the turn runs, so its changes start here.
                found.info.snapshots.last().map(|latest| latest.id.clone()),
            )
        };
        self.emit(
            session,
            &transcript,
            TranscriptEntry::Prompt { text: text.clone() },
        );
        // Until the agent names the session, its first prompt does.
        let untitled = lock(&self.live)
            .get(session)
            .is_some_and(|live| live.info.title.is_none());
        if untitled {
            let provisional = lock(&transcript).redact(&text);
            self.retitle(session, &provisional);
        }
        // With the agent running, the prompt is sent now, before anything else this client sends
        // can be handled, such as a cancel.
        let sent = running.then(|| self.dispatch(session, &text));
        // A running turn keeps the daemon from stopping when idle (decision 0041).
        let hold = Hold::new(Arc::clone(&self.holds));
        let this = Arc::clone(self);
        let session = session.to_owned();
        tokio::spawn(async move {
            let _hold = hold;
            let sent = match sent {
                Some(sent) => sent,
                None => match this.wake(&session).await {
                    Ok(()) => this.dispatch(&session, &text),
                    Err(reason) => Err(TurnOutcome::Failed { reason }),
                },
            };
            let outcome = match sent {
                Ok(answering) => answered(answering.await),
                Err(outcome) => outcome,
            };
            // The agent went on without an answer to anything it still asked for in this turn. What a
            // sub-agent asks outlives the turn, as its work can.
            this.drop_asks(&session, |ask| ask.shown.subagent.is_none());
            // Snapshotted before the turn is announced as over, so a client never sees a finished
            // turn without its snapshot. A cancelled or failed turn may still have changed files.
            let snapshots = Arc::clone(&this.snapshots);
            let store = Arc::clone(&this.store);
            let id = session.clone();
            let taken = blocking(move || {
                let taken = snapshots.snapshot(&id, &copy, &format!("turn {turn}"));
                let _ = lock(&store).set_session_turns(&id, turn);
                taken
            })
            .await;
            // Text held back in case it was the start of a secret is shown as the turn ends.
            let rest = lock(&transcript).flush();
            this.send_entries(&session, rest);
            let outcome = lock(&transcript).outcome(outcome);
            let changes = match (&taken, before) {
                (Ok(Some(to)), Some(from)) => this.turn_changes(&session, from, &to.id).await,
                _ => None,
            };
            this.finish(&session, taken.map(|taken| taken.into_iter().collect()));
            // Recorded once its snapshot is known to every client, so the chat can offer it.
            this.emit(&session, &transcript, TranscriptEntry::TurnEnd { changes });
            let _ = this
                .events
                .send(DaemonMessage::TurnEnded { session, outcome });
        });
        Ok(())
    }

    /// Sends the running turn's prompt, with any notes for the agent first, unless the turn was
    /// cancelled before it could be sent. Returns the wait for the agent's answer.
    fn dispatch(&self, session: &str, text: &str) -> Result<Answering, TurnOutcome> {
        let mut live = lock(&self.live);
        let found = live.get_mut(session).ok_or_else(|| TurnOutcome::Failed {
            reason: "the session ended".to_owned(),
        })?;
        if std::mem::take(&mut found.cancelled) {
            return Err(TurnOutcome::Cancelled);
        }
        let agent = found.agent.as_ref().ok_or_else(|| TurnOutcome::Failed {
            reason: "the session's agent is not running".to_owned(),
        })?;
        let mut prompt: Vec<ContentBlock> = std::mem::take(&mut found.notes)
            .into_iter()
            .map(|note| ContentBlock::Text(TextContent::new(note)))
            .collect();
        prompt.push(ContentBlock::Text(TextContent::new(text)));
        let request = PromptRequest::new(agent.acp_session.clone(), prompt);
        let answering = agent.link.send(&ClientRequest::PromptRequest(request));
        found.sent = true;
        Ok(Box::pin(answering))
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

    /// Marks a snapshot as a point worth keeping, named `name` (decision 0053). Without one, the copy
    /// as it is now is snapshotted first, unless nothing changed since the latest snapshot.
    pub async fn keep(
        &self,
        session: &str,
        target: Option<String>,
        name: &str,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a kept point needs a name".to_owned());
        }
        if name.chars().count() > MAX_KEPT_NAME {
            return Err(format!(
                "a kept point's name can be at most {MAX_KEPT_NAME} characters"
            ));
        }
        let target = match target {
            Some(target) => target,
            None => self.snapshot_now(session, name).await?,
        };
        {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if !found.info.snapshots.iter().any(|s| s.id == target) {
                return Err(format!("no snapshot {target} in this session"));
            }
        }
        let store = Arc::clone(&self.store);
        let (id, point) = (
            session.to_owned(),
            KeptPoint {
                snapshot: target.clone(),
                name: name.to_owned(),
                kept_at_ms: now_ms(),
                promoted_branch: None,
                promoted_url: None,
            },
        );
        blocking(move || lock(&store).keep(&id, &point).map_err(|e| e.to_string())).await?;
        if let Some(live) = lock(&self.live).get_mut(session)
            && let Some(shown) = live.info.snapshots.iter_mut().find(|s| s.id == target)
        {
            shown.kept = Some(name.to_owned());
        }
        self.changed(session);
        Ok(())
    }

    /// Snapshots a session's copy as it is now, for keeping. Returns the latest snapshot if nothing
    /// changed since it.
    async fn snapshot_now(&self, session: &str, name: &str) -> Result<String, String> {
        let (copy, latest) = {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if found.info.busy {
                return Err("a turn is running in this session; keep a snapshot instead".to_owned());
            }
            let latest = found
                .info
                .snapshots
                .last()
                .map(|s| s.id.clone())
                .ok_or_else(|| "the session has no snapshot yet".to_owned())?;
            (found.copy.clone(), latest)
        };
        let snapshots = Arc::clone(&self.snapshots);
        let (id, label) = (session.to_owned(), format!("kept as {name}"));
        let taken = blocking(move || snapshots.snapshot(&id, &copy, &label)).await?;
        let Some(taken) = taken else {
            return Ok(latest);
        };
        let id = taken.id.clone();
        self.finish(session, Ok(vec![taken]));
        Ok(id)
    }

    /// Promotes a kept point (decision 0054): one commit with its files on top of the session's
    /// start, on a branch named after the person's GitHub login and the point's name, pushed, with a
    /// pull request into the branch the session started from, or the remote's default branch.
    pub async fn promote(
        &self,
        session: &str,
        target: &str,
        title: &str,
        body: &str,
    ) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("a pull request needs a title".to_owned());
        }
        let (copy, project, base, name) = {
            let live = lock(&self.live);
            let found = live
                .get(session)
                .ok_or_else(|| format!("no session {session}"))?;
            let name = found
                .info
                .snapshots
                .iter()
                .find(|s| s.id == target)
                .and_then(|s| s.kept.clone())
                .ok_or_else(|| "only a kept point can be promoted; keep it first".to_owned())?;
            (
                found.copy.clone(),
                PathBuf::from(&found.info.project),
                found.info.base.clone(),
                name,
            )
        };
        project_there(&project)?;
        let snapshots = Arc::clone(&self.snapshots);
        let gh = self.gh.clone();
        let (id, at, title, body) = (
            session.to_owned(),
            target.to_owned(),
            title.to_owned(),
            body.trim().to_owned(),
        );
        let (branch, url) = blocking(move || {
            let login = variations::github_login(&gh, &project)?;
            let message = if body.is_empty() {
                title.clone()
            } else {
                format!("{title}\n\n{body}")
            };
            let made = variations::make_branch(
                &project,
                &snapshots,
                &id,
                &copy,
                &at,
                (&login, &name),
                &message,
            )?;
            if let Err(error) = variations::push(&project, &made.branch) {
                variations::forget_branch(&project, &made.branch);
                return Err(format!("could not push: {error}"));
            }
            let opened = variations::base_branch(&project, &base).and_then(|into| {
                variations::open_pull_request(&gh, &project, &made.branch, &into, &title, &body)
            });
            Ok((made.branch, opened))
        })
        .await?;
        let store = Arc::clone(&self.store);
        let (id, at, recorded_branch) = (session.to_owned(), target.to_owned(), branch.clone());
        let recorded_url = url.as_ref().ok().cloned();
        blocking(move || {
            lock(&store)
                .set_promoted(&id, &at, &recorded_branch, recorded_url.as_deref())
                .map_err(|e| e.to_string())
        })
        .await?;
        if let Some(live) = lock(&self.live).get_mut(session)
            && let Some(shown) = live.info.snapshots.iter_mut().find(|s| s.id == target)
        {
            shown.promoted = Some(Promoted {
                branch: branch.clone(),
                url: url.as_ref().ok().cloned(),
            });
        }
        self.changed(session);
        url.map(drop).map_err(|error| {
            format!("{branch} was pushed, but the pull request could not be opened: {error}")
        })
    }

    /// Names a session, in a few words on one line, records it, and tells every client.
    fn retitle(&self, session: &str, title: &str) {
        let Some(title) = tidy_title(title) else {
            return;
        };
        {
            let mut live = lock(&self.live);
            let Some(found) = live.get_mut(session) else {
                return;
            };
            if found.info.title.as_deref() == Some(title.as_str()) {
                return;
            }
            found.info.title = Some(title.clone());
        }
        if let Err(error) = lock(&self.store).set_session_title(session, &title) {
            eprintln!("daemon: could not record a session's title: {error}");
        }
        self.changed(session);
    }

    /// The sub-agent an agent's session belongs to, or none if it is the session's own.
    fn lane(&self, session: &str, agent_session: &str) -> Option<String> {
        lock(&self.live).get(session).and_then(|found| {
            found
                .info
                .subagents
                .iter()
                .any(|subagent| subagent.id == agent_session)
                .then(|| agent_session.to_owned())
        })
    }

    /// Records a sub-agent the agent started, or what changed about one. `parent` is the sub-agent
    /// that started it, if it was not the session's own agent (decision 0058).
    fn subagent(
        &self,
        session: &str,
        transcript: &Mutex<Transcript>,
        parent: Option<String>,
        update: SubagentUpdate,
    ) {
        let id = update.session_id.to_string();
        let (title, description) = {
            let transcript = lock(transcript);
            let said = |value: MaybeUndefined<String>| match value {
                MaybeUndefined::Value(text) => Some(tidy_title(&transcript.redact(&text))),
                MaybeUndefined::Null => Some(None),
                MaybeUndefined::Undefined => None,
            };
            (said(update.title), said(update.description))
        };
        let state = match update.state {
            MaybeUndefined::Value(state) => Some(subagent_state(&state)),
            MaybeUndefined::Null | MaybeUndefined::Undefined => None,
        };
        let announced = {
            let mut live = lock(&self.live);
            let Some(found) = live.get_mut(session) else {
                return;
            };
            let subagents = &mut found.info.subagents;
            let index = subagents
                .iter()
                .position(|subagent| subagent.id == id)
                .unwrap_or_else(|| {
                    subagents.push(Subagent {
                        id: id.clone(),
                        parent: parent.clone(),
                        title: None,
                        description: None,
                        state: SubagentState::Working,
                    });
                    subagents.len() - 1
                });
            let subagent = &mut subagents[index];
            let before = (subagent.title.clone(), subagent.description.clone());
            if let Some(title) = title {
                subagent.title = title;
            }
            if let Some(description) = description {
                subagent.description = description;
            }
            if let Some(state) = state {
                subagent.state = state;
            }
            let fresh = index + 1 == subagents.len() && before == (None, None);
            let subagent = &subagents[index];
            (fresh || before != (subagent.title.clone(), subagent.description.clone())).then(|| {
                TranscriptEntry::Subagent {
                    id: subagent.id.clone(),
                    title: subagent.title.clone(),
                    description: subagent.description.clone(),
                }
            })
        };
        if let Some(entry) = announced {
            self.emit(session, transcript, from(parent, entry));
        }
        self.changed(session);
    }

    /// Takes the mark off a kept point. The snapshot stays.
    pub async fn unkeep(&self, session: &str, target: &str) -> Result<(), String> {
        if !lock(&self.live).contains_key(session) {
            return Err(format!("no session {session}"));
        }
        let store = Arc::clone(&self.store);
        let (id, at) = (session.to_owned(), target.to_owned());
        blocking(move || lock(&store).unkeep(&id, &at).map_err(|e| e.to_string())).await?;
        if let Some(live) = lock(&self.live).get_mut(session)
            && let Some(shown) = live.info.snapshots.iter_mut().find(|s| s.id == target)
        {
            shown.kept = None;
        }
        self.changed(session);
        Ok(())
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
            && !live.notes.contains(&RESTORED_NOTE)
        {
            live.notes.push(RESTORED_NOTE);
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

    /// Removes a copy, its snapshots and its transcript. Its session record goes with the copy.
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
        let mut live = lock(&self.live);
        let found = live
            .get_mut(session)
            .ok_or_else(|| format!("no session {session}"))?;
        if !found.info.busy {
            return Err("no turn is running in this session".to_owned());
        }
        // A turn whose prompt has not reached the agent yet, for example while the agent starts,
        // ends as cancelled without being sent.
        if !found.sent {
            found.cancelled = true;
            return Ok(());
        }
        if let Some(agent) = &found.agent {
            agent
                .link
                .notify(&agents::acp::ClientNotification::CancelNotification(
                    CancelNotification::new(agent.acp_session.clone()),
                ));
        }
        drop(live);
        // Stopping a turn answers everything its agents wait for, as the protocol asks.
        self.drop_asks(session, |_| true);
        Ok(())
    }

    /// Decides on what an agent asks permission for, or leaves it to the person (decision 0069).
    fn permission(
        &self,
        session: &str,
        copy: &Path,
        transcript: &Mutex<Transcript>,
        link: &Arc<Link>,
        number: RequestId,
        request: RequestPermissionRequest,
    ) {
        let lane = self.lane(session, &request.session_id.to_string());
        let (response, allowed) = match permission::decide(&request, copy) {
            permission::Decision::Allow(response) => (response, true),
            permission::Decision::Refuse(response) => (response, false),
            permission::Decision::Ask => {
                let id = self.asked.fetch_add(1, Ordering::Relaxed).to_string();
                let link = Arc::clone(link);
                let open = Open::new(id, lane, request, number, link, copy, &lock(transcript));
                if let Some(found) = lock(&self.live).get_mut(session) {
                    found.info.asks.push(open.shown.clone());
                    found.asks.push(open);
                } else {
                    open.respond(permission::cancelled());
                }
                self.changed(session);
                return;
            }
        };
        let entry = asks::decided(&request, allowed);
        link.respond(
            &number,
            Ok(ClientResponse::RequestPermissionResponse(response)),
        );
        self.emit(session, transcript, from(lane, entry));
    }

    /// Gives an agent the person's answer to what it asked: one of the options it offered, or none,
    /// which refuses it.
    pub fn answer(&self, session: &str, ask: &str, option: Option<&str>) -> Result<(), String> {
        let (open, response, allowed, transcript) = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            let (response, allowed) = found
                .asks
                .iter()
                .find(|open| open.shown.id == ask)
                .ok_or("the agent no longer waits for an answer to that")?
                .chosen(option)
                .ok_or("the agent did not offer that answer")?;
            let open = found.take_asks(|open| open.shown.id == ask).pop();
            let open = open.ok_or("the agent no longer waits for an answer to that")?;
            (open, response, allowed, Arc::clone(&found.transcript))
        };
        open.respond(response);
        let entry = from(open.shown.subagent.clone(), open.decided(allowed));
        self.emit(session, &transcript, entry);
        self.changed(session);
        Ok(())
    }

    /// Stops waiting for the person to decide on the asks that match, without allowing them.
    fn drop_asks(&self, session: &str, matches: impl Fn(&Open) -> bool) {
        let dropped = lock(&self.live)
            .get_mut(session)
            .map_or_else(Vec::new, |found| found.take_asks(matches));
        if dropped.is_empty() {
            return;
        }
        for open in dropped {
            open.respond(permission::cancelled());
        }
        self.changed(session);
    }

    /// Stops a session's agent and removes its copy.
    pub async fn discard(&self, session: &str) -> Result<(), String> {
        let live = lock(&self.live)
            .remove(session)
            .ok_or_else(|| format!("no session {session}"))?;
        if let Some(agent) = live.agent {
            self.stop_tree(&agent.tree).await;
        }
        if let Some(preview) = live.preview {
            self.stop_tree(&preview).await;
        }
        self.terminals.close_session(session).await;
        let removed = self.remove_copy(session).await;
        let _ = self.events.send(DaemonMessage::SessionEnded {
            session: session.to_owned(),
            reason: "discarded".to_owned(),
        });
        removed
    }

    /// Stops every agent, as the daemon stops. Sessions stay recorded, with their copies, and come
    /// back when the daemon next starts (decision 0046).
    pub async fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let trees: Vec<Tree> = lock(&self.live)
            .values_mut()
            .flat_map(|live| {
                let agent = live.agent.take().map(|agent| agent.tree);
                [agent, live.preview.take()]
            })
            .flatten()
            .collect();
        for tree in trees {
            self.stop_tree(&tree).await;
        }
        self.terminals.shutdown().await;
    }

    /// The daemon's terminals, for requests that need no session.
    pub fn terminals(&self) -> &Arc<Terminals> {
        &self.terminals
    }

    /// Opens a terminal in a session's copy.
    pub async fn open_terminal(
        &self,
        request: u32,
        session: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), String> {
        if self.closing.load(Ordering::SeqCst) {
            return Err("the daemon is stopping".to_owned());
        }
        let copy = lock(&self.live)
            .get(session)
            .map(|live| live.copy.clone())
            .ok_or_else(|| format!("no session {session}"))?;
        self.terminals
            .open(request, session, &copy, cols, rows)
            .await
    }

    /// Runs the project in a session's copy. Preparing it, which may install dependencies, runs on
    /// its own; every client is told how it goes.
    pub fn start_preview(self: &Arc<Self>, session: &str) -> Result<(), String> {
        if self.closing.load(Ordering::SeqCst) {
            return Err("the daemon is stopping".to_owned());
        }
        let (copy, project) = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            if matches!(
                found.info.preview,
                Preview::Starting | Preview::Running { .. }
            ) {
                return Err("the preview is already running".to_owned());
            }
            if found.preparing {
                return Err(
                    "the last preview is still being prepared; try again shortly".to_owned(),
                );
            }
            found.preparing = true;
            found.info.preview = Preview::Starting;
            (found.copy.clone(), found.info.project.clone())
        };
        self.changed(session);
        let this = Arc::clone(self);
        let session = session.to_owned();
        tokio::spawn(async move {
            let state = this.state_path.clone();
            let id = session.clone();
            let served = blocking(move || {
                let store = Store::open(&state).map_err(|e| e.to_string())?;
                variations::serve(&store, &id, Path::new(&project), &copy, Limits::default())
                    .map_err(|e| e.to_string())
            })
            .await;
            this.preview_started(&session, served).await;
        });
        Ok(())
    }

    /// Records how starting a preview went. A preview stopped while it started is stopped now.
    async fn preview_started(
        self: &Arc<Self>,
        session: &str,
        served: Result<variations::Served, String>,
    ) {
        let unwanted = {
            let mut live = lock(&self.live);
            if let Some(found) = live.get_mut(session) {
                found.preparing = false;
            }
            match (live.get_mut(session), served) {
                (Some(found), Ok(served))
                    if found.info.preview == Preview::Starting
                        && !self.closing.load(Ordering::SeqCst) =>
                {
                    let tree: Tree = Arc::new(Mutex::new(Some(served.running)));
                    found.info.preview = Preview::Running { url: served.url };
                    found.preview = Some(Arc::clone(&tree));
                    tokio::spawn(Arc::clone(self).watch_preview(session.to_owned(), tree));
                    None
                }
                (Some(found), Err(reason)) if found.info.preview == Preview::Starting => {
                    found.info.preview = Preview::Failed { reason };
                    None
                }
                (_, Ok(served)) => Some(served.running),
                (None, Err(_)) => return,
                (Some(_), Err(_)) => None,
            }
        };
        if let Some(running) = unwanted {
            self.stop_tree(&Arc::new(Mutex::new(Some(running)))).await;
        }
        self.changed(session);
    }

    /// Stops a session's preview.
    pub async fn stop_preview(&self, session: &str) -> Result<(), String> {
        let tree = {
            let mut live = lock(&self.live);
            let found = live
                .get_mut(session)
                .ok_or_else(|| format!("no session {session}"))?;
            found.info.preview = Preview::Stopped;
            found.preview.take()
        };
        // Announced once it has stopped, so a client told it stopped finds nothing answering.
        if let Some(tree) = tree {
            self.stop_tree(&tree).await;
        }
        self.changed(session);
        Ok(())
    }

    /// Records a preview's descendants regularly (decision 0034), and notices when it stops on its
    /// own, such as when the project's server crashes.
    async fn watch_preview(self: Arc<Self>, session: String, tree: Tree) {
        loop {
            tokio::time::sleep(OBSERVE_EVERY).await;
            let watched = Arc::clone(&tree);
            let exited = tokio::task::spawn_blocking(move || {
                lock(&watched).as_mut().map(|running| {
                    running.observe();
                    running.has_exited()
                })
            })
            .await
            .unwrap_or(None);
            match exited {
                // Stopped by the daemon: nothing more to watch.
                None => return,
                Some(false) => {}
                Some(true) => {
                    let ours = {
                        let mut live = lock(&self.live);
                        live.get_mut(&session).is_some_and(|found| {
                            let ours = found
                                .preview
                                .as_ref()
                                .is_some_and(|current| Arc::ptr_eq(current, &tree));
                            if ours {
                                found.preview = None;
                                found.info.preview = Preview::Failed {
                                    reason: "the project stopped on its own".to_owned(),
                                };
                            }
                            ours
                        })
                    };
                    self.stop_tree(&tree).await;
                    if ours {
                        self.changed(&session);
                    }
                    return;
                }
            }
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

    /// Answers what the agent asks and passes on what it reports, until its output ends. While the
    /// agent replays an earlier conversation, what it reports is already in the transcript and is
    /// dropped.
    async fn serve_agent(
        self: Arc<Self>,
        served: Served,
        mut incoming: mpsc::UnboundedReceiver<Incoming>,
    ) {
        let Served {
            session,
            copy,
            transcript,
            link,
            tree,
            replaying,
        } = served;
        let mut titles = Titles::default();
        while let Some(message) = incoming.recv().await {
            match message {
                Incoming::Request {
                    id,
                    request: AgentRequest::RequestPermissionRequest(mut asked),
                } => {
                    titles.fill(&mut asked);
                    self.permission(&session, &copy, &transcript, &link, id, asked);
                }
                Incoming::Withdrawn(id) => {
                    self.drop_asks(&session, |ask| ask.is(&link, &id));
                }
                // No other capability is offered, so the agent should not ask for one.
                Incoming::Request { id, .. } => {
                    link.respond(&id, Err(AcpError::method_not_found()));
                }
                Incoming::Notification(AgentNotification::SessionNotification(notification)) => {
                    // A sub-agent reports on its own session, over the same connection
                    // (decision 0058).
                    let lane = self.lane(&session, &notification.session_id.to_string());
                    titles.note(&notification);
                    match notification.update {
                        // The agent's own name for what the session is about (decision 0055).
                        SessionUpdate::SessionInfoUpdate(info) if lane.is_none() => {
                            if let MaybeUndefined::Value(title) = &info.title {
                                let title = lock(&transcript).redact(title);
                                self.retitle(&session, &title);
                            }
                        }
                        _ if replaying.load(Ordering::SeqCst) => {}
                        SessionUpdate::SubagentUpdate(update) => {
                            self.subagent(&session, &transcript, lane, update);
                        }
                        update => {
                            if let Some(entry) = entry(update) {
                                self.emit(&session, &transcript, from(lane, entry));
                            }
                        }
                    }
                }
                Incoming::Notification(_) => {}
            }
        }
        // The agent's output ended: it exited or is about to. The session stays, and starts its
        // agent again with its next prompt. A newer agent of the same session is left alone.
        let ended = {
            let mut live = lock(&self.live);
            live.get_mut(&session).and_then(|found| {
                let ours = found
                    .agent
                    .as_ref()
                    .is_some_and(|agent| Arc::ptr_eq(&agent.tree, &tree));
                if ours {
                    found.info.active = false;
                    found.take_asks(|_| true);
                    // With its agent gone, none of its sub-agents is working any more.
                    for subagent in &mut found.info.subagents {
                        subagent.state = SubagentState::Idle;
                    }
                    found.agent.take()
                } else {
                    None
                }
            })
        };
        if let Some(agent) = ended {
            self.stop_tree(&agent.tree).await;
            self.changed(&session);
        }
    }
}

/// One running agent, as the task that serves it sees it.
struct Served {
    session: String,
    copy: PathBuf,
    transcript: Shared<Transcript>,
    link: Arc<Link>,
    tree: Tree,
    /// Set while the agent replays an earlier conversation, which is already in the transcript.
    replaying: Arc<AtomicBool>,
}

/// What starting a session needs from the daemon, to use off its thread.
struct Parts {
    store: Arc<Mutex<Store>>,
    copies_dir: PathBuf,
    snapshots: Arc<Snapshots>,
    transcripts_dir: PathBuf,
}

/// Where a fork's files come from: a snapshot of another session.
struct ForkFrom {
    session: String,
    copy: PathBuf,
    snapshot: String,
    /// The label of the fork's own snapshot of those files.
    label: String,
}

/// What a new session is made from.
struct Plan {
    repo: PathBuf,
    /// The commit or branch the copy is made at.
    at: String,
    /// What the session shows it was made from.
    base: String,
    name: String,
    command: Vec<String>,
    fork: Option<ForkFrom>,
}

/// A copy with its first snapshots, an empty transcript, its record, and its agent started.
struct Prepared {
    copy: variations::CopyRecord,
    taken: Vec<variations::Snapshot>,
    transcript: Transcript,
    running: Running,
    pipes: variations::Pipes,
}

impl Parts {
    /// Makes the copy a plan describes, snapshots it, fills it from another session's snapshot for
    /// a fork, starts its transcript, records the session and starts the agent in it. If any step
    /// fails, everything made so far is removed again.
    fn prepare(&self, plan: &Plan) -> Result<Prepared, String> {
        let store = lock(&self.store);
        let copies = Copies::new(&store, self.copies_dir.clone());
        let copy = copies
            .create(&plan.repo, &plan.at)
            .map_err(|e| e.to_string())?;
        let transcript_path = transcript::path(&self.transcripts_dir, &copy.id);
        let record = SessionRecord {
            id: copy.id.clone(),
            agent: plan.name.clone(),
            project: plan.repo.to_string_lossy().into_owned(),
            base: plan.base.clone(),
            agent_session: None,
            turns: 0,
            created_at_ms: copy.created_at_ms,
            forked_from: plan.fork.as_ref().map(|from| from.session.clone()),
            title: None,
        };
        let started = store
            .insert_session(&record)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                self.snapshots
                    .start(&copy.id, &copy.path, "start")
                    .map_err(|e| format!("could not take the first snapshot: {e}"))
            })
            .and_then(|first| {
                let mut taken = vec![first];
                if let Some(from) = &plan.fork {
                    taken.push(self.snapshots.fork(
                        &from.session,
                        &from.copy,
                        &copy.id,
                        &copy.path,
                        &from.snapshot,
                        &from.label,
                    )?);
                }
                Ok(taken)
            })
            .and_then(|taken| {
                Transcript::create(&transcript_path, secrets_for(&plan.repo, &copy.path))
                    .map(|t| (taken, t))
            })
            .and_then(|(taken, transcript)| {
                command_spec(&plan.command, copy.path.clone())
                    .map_err(|e| e.to_string())
                    .and_then(|spec| {
                        Processes::new(&store)
                            .start_piped(&spec)
                            .map_err(|e| e.to_string())
                    })
                    .map(|(running, pipes)| (taken, transcript, running, pipes))
            });
        let name = &plan.name;
        match started {
            Ok((taken, transcript, running, pipes)) => Ok(Prepared {
                copy,
                taken,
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

/// Opens the protocol connection and a session in `copy`: the session named by `resume` if the
/// agent can bring it back, otherwise a new one. Returns its id, and whether it was brought back.
async fn open(
    link: &Link,
    copy: &Path,
    resume: Option<String>,
    replaying: &AtomicBool,
) -> Result<(SessionId, bool), String> {
    // Sub-agents are offered so an agent reports each as its own session, rather than mixing their
    // work into its own (decision 0058).
    let initialize = ClientRequest::InitializeRequest(
        InitializeRequest::new(ProtocolVersion::V1)
            .client_capabilities(ClientCapabilities::new().subagents(SubagentCapabilities::new())),
    );
    let capabilities = match link.request(initialize).await {
        Ok(AgentResponse::InitializeResponse(response))
            if response.protocol_version == ProtocolVersion::V1 =>
        {
            response.agent_capabilities
        }
        Ok(AgentResponse::InitializeResponse(_)) => {
            return Err("the agent does not speak version 1 of the protocol".to_owned());
        }
        Ok(_) => return Err("the agent sent an unexpected answer".to_owned()),
        Err(error) => return Err(error.to_string()),
    };
    if let Some(earlier) = resume {
        let id = SessionId::from(earlier);
        // Resuming does not replay the conversation; loading does, and the replay is dropped.
        if capabilities.session_capabilities.resume.is_some() {
            let request = ResumeSessionRequest::new(id.clone(), copy);
            if let Ok(AgentResponse::ResumeSessionResponse(_)) = link
                .request(ClientRequest::ResumeSessionRequest(request))
                .await
            {
                return Ok((id, true));
            }
        } else if capabilities.load_session {
            replaying.store(true, Ordering::SeqCst);
            let request = LoadSessionRequest::new(id.clone(), copy);
            let loaded = link
                .request(ClientRequest::LoadSessionRequest(request))
                .await;
            replaying.store(false, Ordering::SeqCst);
            if let Ok(AgentResponse::LoadSessionResponse(_)) = loaded {
                return Ok((id, true));
            }
        }
    }
    let new = ClientRequest::NewSessionRequest(NewSessionRequest::new(copy));
    match link.request(new).await {
        Ok(AgentResponse::NewSessionResponse(response)) => Ok((response.session_id, false)),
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
        kept: None,
        promoted: None,
    }
}

/// The longest title a session is shown with.
const MAX_TITLE: usize = 80;

/// The longest name a kept point may have.
const MAX_KEPT_NAME: usize = 100;

fn now_ms() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// How a turn ended, from the agent's answer to its prompt.
fn answered(answer: agents::link::Answer) -> TurnOutcome {
    match answer {
        Ok(AgentResponse::PromptResponse(response)) => outcome(response.stop_reason),
        Ok(_) => TurnOutcome::Failed {
            reason: "the agent sent an unexpected answer".to_owned(),
        },
        Err(error) => TurnOutcome::Failed {
            reason: error.to_string(),
        },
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

/// Whether the project a session was made from is still where it was, which promoting and forking
/// need (decision 0059).
fn project_there(project: impl AsRef<Path>) -> Result<(), String> {
    let project = project.as_ref();
    if project.exists() {
        Ok(())
    } else {
        Err(variations::project_gone(project))
    }
}

/// An entry as it is recorded: the session's own, or one of its sub-agents'.
fn from(lane: Option<String>, entry: TranscriptEntry) -> TranscriptEntry {
    match lane {
        Some(subagent) => TranscriptEntry::FromSubagent {
            subagent,
            entry: Box::new(entry),
        },
        None => entry,
    }
}

/// The sub-agents announced in a transcript, as a session loads. None is working any more, since no
/// agent runs when a session loads.
fn announced(entries: &[TranscriptEntry]) -> Vec<Subagent> {
    let mut subagents: Vec<Subagent> = Vec::new();
    for entry in entries {
        let (parent, announced) = match entry {
            TranscriptEntry::FromSubagent { subagent, entry } => (Some(subagent), &**entry),
            other => (None, other),
        };
        let TranscriptEntry::Subagent {
            id,
            title,
            description,
        } = announced
        else {
            continue;
        };
        if let Some(known) = subagents.iter_mut().find(|known| &known.id == id) {
            known.title.clone_from(title);
            known.description.clone_from(description);
        } else {
            subagents.push(Subagent {
                id: id.clone(),
                parent: parent.cloned(),
                title: title.clone(),
                description: description.clone(),
                state: SubagentState::Idle,
            });
        }
    }
    subagents
}

fn subagent_state(state: &StateUpdate) -> SubagentState {
    match state {
        StateUpdate::Running(_) => SubagentState::Working,
        StateUpdate::Idle(_) => SubagentState::Idle,
        StateUpdate::RequiresAction(_) => SubagentState::Blocked,
        _ => SubagentState::Unknown,
    }
}

/// A title on one line, cut to a length that fits, or none if nothing is left.
fn tidy_title(title: &str) -> Option<String> {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = if title.chars().count() > MAX_TITLE {
        let mut cut: String = title.chars().take(MAX_TITLE - 1).collect();
        cut.push('…');
        cut
    } else {
        title
    };
    (!title.is_empty()).then_some(title)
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
    fn promoting_or_forking_from_a_project_that_is_gone_says_so() {
        let gone = std::env::temp_dir().join(format!("senta-gone-{}", std::process::id()));
        assert_eq!(
            project_there(&gone),
            Err(format!(
                "The project this session was made from is no longer at {}.",
                gone.display()
            ))
        );
        assert_eq!(project_there(std::env::temp_dir()), Ok(()));
    }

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
