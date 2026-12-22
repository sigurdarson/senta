//! The headless daemon. It owns all state and all processes. See docs/decisions/0001.
//!
//! It listens for clients on a local WebSocket and writes one line saying where to connect and with
//! which token. It outlives the interface that started it (decision 0041): one daemon runs per data
//! folder, and starting another while it runs prints the running one's line and exits. It stops when
//! a client asks it to, or once it has had no client and no agent turn running for a while, so it
//! never runs on unnoticed. Stopping stops every agent it started, and so does the operating system
//! asking it to stop.

mod asks;
mod handshake;
mod instance;
mod platform;
mod reports;
mod sessions;
mod terminals;
mod token;
mod transcript;

use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use protocol::{ClientMessage, DaemonMessage, DaemonReady, Token};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use variations::{Copies, Processes, Snapshots, Store};

use crate::instance::Claim;
use crate::sessions::Sessions;

/// How long a new connection has to send its hello before it is closed.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the daemon keeps running with no client connected and no agent turn running before it
/// stops itself.
const IDLE_STOP: Duration = Duration::from_mins(10);

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("daemon: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The command line. `--reports-dir <folder>` is where panic reports go. `--data-dir <folder>` is where
/// the daemon keeps its state and copies, defaulting to the platform's app-data folder.
/// `--idle-stop-ms <milliseconds>` replaces the idle period, for tests. `--agent <name>=<program>`
/// adds an agent or replaces one, and may be repeated; tests use it for the fake agent. `--gh <word>`
/// replaces the GitHub command-line tool with a program, and each further `--gh` adds an argument
/// to it; tests use it for a stand-in.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    reports_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    idle_stop: Duration,
    programs: sessions::Programs,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            reports_dir: None,
            data_dir: None,
            idle_stop: IDLE_STOP,
            programs: sessions::Programs::default(),
        }
    }
}

fn options(mut args: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut gh: Option<Vec<String>> = None;
    while let Some(arg) = args.next() {
        let name = arg.to_string_lossy();
        if ![
            "--reports-dir",
            "--data-dir",
            "--idle-stop-ms",
            "--agent",
            "--gh",
        ]
        .contains(&&*name)
        {
            return Err(format!("unknown argument {name}"));
        }
        let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
        if name == "--gh" {
            gh.get_or_insert_with(Vec::new)
                .push(value.to_string_lossy().into_owned());
        } else if name == "--agent" {
            let (agent, program) = value
                .to_str()
                .and_then(|text| text.split_once('='))
                .filter(|(agent, program)| !agent.is_empty() && !program.is_empty())
                .ok_or_else(|| format!("{name} needs <name>=<program>"))?;
            options
                .programs
                .agents
                .insert(agent.to_owned(), vec![program.to_owned()]);
        } else if name == "--idle-stop-ms" {
            let ms = value
                .to_str()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| format!("{name} needs a number of milliseconds"))?;
            options.idle_stop = Duration::from_millis(ms);
        } else if name == "--reports-dir" {
            options.reports_dir = Some(PathBuf::from(value));
        } else {
            options.data_dir = Some(PathBuf::from(value));
        }
    }
    if let Some(gh) = gh {
        options.programs.gh = gh;
    }
    Ok(options)
}

/// Prints how long a step took, such as one of starting up or working out changes, when
/// `SENTA_TIMINGS` is set, as the smoke test does. It names steps and times only, never values.
fn timing(step: &str, since: std::time::Instant) {
    if std::env::var_os("SENTA_TIMINGS").is_some() {
        eprintln!("daemon timing: {step} {} ms", since.elapsed().as_millis());
    }
}

async fn run() -> Result<(), String> {
    let started = std::time::Instant::now();
    let options = options(std::env::args_os().skip(1))?;
    let token = token::generate().map_err(|e| format!("could not create a token: {e}"))?;
    if let Some(dir) = options.reports_dir {
        reports::install(dir, vec![token.0.clone()]);
    }
    let data_dir = options
        .data_dir
        .or_else(platform::default_data_dir)
        .ok_or("no folder for the daemon's data: pass --data-dir")?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("could not create {}: {e}", data_dir.display()))?;
    // Nothing in the folder is touched before it is ours: another daemon may be using it.
    let instance = match instance::claim(&data_dir).await? {
        Claim::Ours(instance) => instance,
        Claim::Running(ready) => return announce(&ready).await,
    };
    timing("data folder claimed", started);
    let store = Store::open(&data_dir.join("state.sqlite")).map_err(|e| e.to_string())?;
    timing("state opened", started);
    // Before serving anyone, finish or undo whatever a previous run left half done. Processes go
    // first, so nothing is still running in a copy when the copy is removed.
    let stopped = Processes::new(&store)
        .recover()
        .map_err(|e| format!("could not recover processes: {e}"))?;
    if stopped > 0 {
        eprintln!("daemon: stopped {stopped} process tree(s) left by an earlier run");
    }
    let recovery = Copies::new(&store, data_dir.join("copies"))
        .recover()
        .map_err(|e| format!("could not recover copies: {e}"))?;
    if !recovery.is_empty() {
        eprintln!("daemon: recovered after an earlier run: {recovery:?}");
    }
    // Snapshots belong to copies; those of a copy that is gone are removed.
    let snapshots = Snapshots::new(data_dir.join("snapshots"));
    let copies = store
        .copies()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|copy| copy.id)
        .collect();
    let orphaned = snapshots
        .retain(&copies)
        .map_err(|e| format!("could not recover snapshots: {e}"))?;
    if orphaned > 0 {
        eprintln!("daemon: removed the snapshots of {orphaned} copies that are gone");
    }
    let transcripts_dir = data_dir.join("transcripts");
    let orphaned = retain_transcripts(&transcripts_dir, &copies)?;
    if orphaned > 0 {
        eprintln!("daemon: removed the transcripts of {orphaned} copies that are gone");
    }
    timing("recovered", started);
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .await
        .map_err(|e| format!("could not listen: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("could not read the listening address: {e}"))?
        .port();

    let ready = DaemonReady {
        port,
        token: token.clone(),
    };
    instance.publish(&ready)?;
    announce(&ready).await?;

    let holds = Arc::new(watch::Sender::new(0));
    let shared = Arc::new(Shared {
        token,
        sessions: Sessions::new(
            store,
            data_dir.join("state.sqlite"),
            data_dir.join("copies"),
            snapshots,
            transcripts_dir,
            options.programs,
            Arc::clone(&holds),
        ),
        holds,
        stop: Notify::new(),
    });
    let resumable = shared.sessions.load().await?;
    if resumable > 0 {
        eprintln!("daemon: {resumable} session(s) from an earlier run can carry on");
    }
    tokio::select! {
        () = accept_connections(listener, Arc::clone(&shared)) => {}
        () = shared.stop.notified() => eprintln!("daemon: stopping, as a client asked"),
        () = platform::termination() => eprintln!("daemon: stopping, as the system asked"),
        () = idle(shared.holds.subscribe(), options.idle_stop) => {
            eprintln!("daemon: stopping, idle for {} ms", options.idle_stop.as_millis());
        }
    }
    shared.sessions.shutdown().await;
    // Dropping the instance removes the connection file and frees the folder for the next daemon.
    drop(instance);
    Ok(())
}

/// Removes the transcripts of copies that are gone, as recovery does. Returns how many.
fn retain_transcripts(
    dir: &std::path::Path,
    copies: &std::collections::BTreeSet<String>,
) -> Result<usize, String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(0);
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let owner = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".jsonl"));
        if !owner.is_some_and(|id| copies.contains(id)) && path.is_file() {
            transcript::remove(&path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// What every connection shares.
struct Shared {
    token: Token,
    sessions: Arc<Sessions>,
    /// How many things keep the daemon from stopping when idle: welcomed clients and running turns.
    holds: Arc<watch::Sender<usize>>,
    /// Signalled when a client asks the daemon to stop.
    stop: Notify,
}

/// Keeps the daemon from stopping when idle, for as long as it exists.
pub(crate) struct Hold(Arc<watch::Sender<usize>>);

impl Hold {
    pub(crate) fn new(holds: Arc<watch::Sender<usize>>) -> Self {
        holds.send_modify(|count| *count += 1);
        Self(holds)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

/// Returns once nothing has held the daemon for `period`. Anything taking a hold restarts the wait.
async fn idle(mut holds: watch::Receiver<usize>, period: Duration) {
    loop {
        if holds.wait_for(|count| *count == 0).await.is_err() {
            return;
        }
        if tokio::time::timeout(period, holds.wait_for(|count| *count > 0))
            .await
            .is_err()
        {
            return;
        }
    }
}

async fn announce(ready: &DaemonReady) -> Result<(), String> {
    let mut line = serde_json::to_string(ready).map_err(|e| format!("could not encode: {e}"))?;
    line.push('\n');
    let mut stdout = tokio::io::stdout();
    stdout
        .write_all(line.as_bytes())
        .await
        .map_err(|e| format!("could not write to standard output: {e}"))?;
    stdout
        .flush()
        .await
        .map_err(|e| format!("could not write to standard output: {e}"))
}

async fn accept_connections(listener: TcpListener, shared: Arc<Shared>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(serve(stream, Arc::clone(&shared)));
            }
            Err(error) => eprintln!("daemon: could not accept a connection: {error}"),
        }
    }
}

async fn serve(stream: TcpStream, shared: Arc<Shared>) {
    let accepted = std::time::Instant::now();
    let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    timing("websocket upgraded", accepted);
    let Ok(Some(Ok(Message::Text(first)))) =
        tokio::time::timeout(HELLO_TIMEOUT, socket.next()).await
    else {
        let _ = socket.close(None).await;
        return;
    };
    timing("hello received", accepted);
    let reply = handshake::respond(first.as_str(), &shared.token);
    let welcomed = matches!(reply, DaemonMessage::Welcome { .. });
    let Ok(encoded) = serde_json::to_string(&reply) else {
        return;
    };
    if socket.send(Message::text(encoded)).await.is_err() || !welcomed {
        let _ = socket.close(None).await;
        return;
    }
    let _hold = Hold::new(Arc::clone(&shared.holds));
    // Subscribed before the state is read, so no event falls between the two.
    let mut events = shared.sessions.subscribe();
    let (replies, mut to_reply) = mpsc::unbounded_channel();
    if send(&mut socket, &shared.sessions.state()).await.is_err() {
        return;
    }
    loop {
        let outgoing = tokio::select! {
            message = socket.next() => {
                let Some(Ok(message)) = message else { return };
                if let Message::Text(text) = message
                    && let Ok(message) = serde_json::from_str(text.as_str())
                {
                    handle(&shared, message, &replies);
                }
                continue;
            }
            event = events.recv() => match event {
                Ok(event) => event,
                // A client that fell too far behind is disconnected. It reconnects and is sent the
                // current state, rather than carrying on with a transcript that has gaps.
                Err(broadcast::error::RecvError::Lagged(_) | broadcast::error::RecvError::Closed) => {
                    let _ = socket.close(None).await;
                    return;
                }
            },
            Some(reply) = to_reply.recv() => reply,
        };
        if send(&mut socket, &outgoing).await.is_err() {
            return;
        }
    }
}

async fn send(
    socket: &mut WebSocketStream<TcpStream>,
    message: &DaemonMessage,
) -> Result<(), String> {
    let encoded = serde_json::to_string(message).map_err(|e| e.to_string())?;
    socket
        .send(Message::text(encoded))
        .await
        .map_err(|e| e.to_string())
}

/// Acts on a message from a welcomed client. Work that takes a while runs on its own, so the
/// connection keeps being served. A failure is answered to this client only.
fn handle(
    shared: &Arc<Shared>,
    message: ClientMessage,
    replies: &mpsc::UnboundedSender<DaemonMessage>,
) {
    let sessions = Arc::clone(&shared.sessions);
    let answer = |request: u32, result: Result<Option<DaemonMessage>, String>| {
        let reply = match result {
            Ok(reply) => reply,
            Err(reason) => Some(DaemonMessage::Failed { request, reason }),
        };
        if let Some(reply) = reply {
            let _ = replies.send(reply);
        }
    };
    match message {
        ClientMessage::Hello { .. } => {}
        ClientMessage::Stop => shared.stop.notify_one(),
        ClientMessage::Prompt {
            request,
            session,
            text,
        } => answer(request, sessions.prompt(&session, text).map(|()| None)),
        ClientMessage::Cancel { request, session } => {
            answer(request, sessions.cancel(&session).map(|()| None));
        }
        ClientMessage::Answer {
            request,
            session,
            ask,
            option,
        } => answer(
            request,
            sessions
                .answer(&session, &ask, option.as_deref())
                .map(|()| None),
        ),
        ClientMessage::StartPreview { request, session } => {
            answer(request, sessions.start_preview(&session).map(|()| None));
        }
        ClientMessage::TerminalInput { terminal, data } => {
            // Typing into a terminal that just closed needs no answer.
            let _ = sessions.terminals().input(&terminal, data);
        }
        ClientMessage::ResizeTerminal {
            terminal,
            cols,
            rows,
        } => {
            let _ = sessions.terminals().resize(&terminal, cols, rows);
        }
        ClientMessage::AttachTerminal { request, terminal } => answer(
            request,
            sessions.terminals().attach(&terminal).map(|data| {
                Some(DaemonMessage::TerminalAttached {
                    request,
                    terminal,
                    data,
                })
            }),
        ),
        ClientMessage::History { request, session } => answer(
            request,
            sessions.history(&session).map(|entries| {
                Some(DaemonMessage::History {
                    request,
                    session,
                    entries,
                })
            }),
        ),
        later => {
            let replies = replies.clone();
            tokio::spawn(async move {
                if let Some((request, result)) = carry_out(&sessions, later).await {
                    let reply = match result {
                        Ok(reply) => reply,
                        Err(reason) => Some(DaemonMessage::Failed { request, reason }),
                    };
                    if let Some(reply) = reply {
                        let _ = replies.send(reply);
                    }
                }
            });
        }
    }
}

/// Works out what changed between two snapshots of a session, and answers with it.
async fn changes(
    sessions: &Arc<Sessions>,
    request: u32,
    session: String,
    from: String,
    to: String,
) -> Result<Option<DaemonMessage>, String> {
    let asked = std::time::Instant::now();
    let files = sessions.changes(&session, &from, &to).await;
    timing("changes worked out", asked);
    Ok(Some(DaemonMessage::Changes {
        request,
        session,
        from,
        to,
        files: files?,
    }))
}

/// Carries out a request that takes a while. Returns its number and what to answer, if anything.
async fn carry_out(
    sessions: &Arc<Sessions>,
    message: ClientMessage,
) -> Option<(u32, Result<Option<DaemonMessage>, String>)> {
    let none = |result: Result<(), String>| result.map(|()| None);
    Some(match message {
        ClientMessage::StartSession {
            request,
            project,
            base,
            agent,
        } => (
            request,
            none(sessions.start(request, project, base, agent).await),
        ),
        ClientMessage::WakeAgent { request, session } => {
            (request, none(sessions.wake(&session).await))
        }
        ClientMessage::StopPreview { request, session } => {
            (request, none(sessions.stop_preview(&session).await))
        }
        ClientMessage::Changes {
            request,
            session,
            from,
            to,
        } => (request, changes(sessions, request, session, from, to).await),
        ClientMessage::Fork {
            request,
            session,
            snapshot,
        } => (
            request,
            none(sessions.fork(request, &session, &snapshot).await),
        ),
        ClientMessage::Restore {
            request,
            session,
            snapshot,
        } => (request, none(sessions.restore(&session, &snapshot).await)),
        ClientMessage::Discard { request, session } => {
            (request, none(sessions.discard(&session).await))
        }
        ClientMessage::Keep {
            request,
            session,
            snapshot,
            name,
        } => (
            request,
            none(sessions.keep(&session, snapshot, &name).await),
        ),
        ClientMessage::Unkeep {
            request,
            session,
            snapshot,
        } => (request, none(sessions.unkeep(&session, &snapshot).await)),
        ClientMessage::Promote {
            request,
            session,
            snapshot,
            title,
            body,
        } => (
            request,
            none(sessions.promote(&session, &snapshot, &title, &body).await),
        ),
        ClientMessage::OpenTerminal {
            request,
            session,
            cols,
            rows,
        } => (
            request,
            none(sessions.open_terminal(request, &session, cols, rows).await),
        ),
        ClientMessage::CloseTerminal { request, terminal } => {
            sessions.terminals().close(&terminal).await;
            (request, Ok(None))
        }
        ClientMessage::Hello { .. }
        | ClientMessage::Stop
        | ClientMessage::Prompt { .. }
        | ClientMessage::Cancel { .. }
        | ClientMessage::Answer { .. }
        | ClientMessage::StartPreview { .. }
        | ClientMessage::TerminalInput { .. }
        | ClientMessage::ResizeTerminal { .. }
        | ClientMessage::AttachTerminal { .. }
        | ClientMessage::History { .. } => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = OsString> {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn reads_the_folders() {
        assert_eq!(options(args(&[])).unwrap(), Options::default());
        assert_eq!(
            options(args(&[
                "--reports-dir",
                "reports",
                "--data-dir",
                "data",
                "--idle-stop-ms",
                "250"
            ]))
            .unwrap(),
            Options {
                reports_dir: Some(PathBuf::from("reports")),
                data_dir: Some(PathBuf::from("data")),
                idle_stop: Duration::from_millis(250),
                programs: sessions::Programs::default(),
            }
        );
    }

    #[test]
    fn replaces_the_github_tool_with_a_program_and_its_arguments() {
        let parsed = options(args(&["--gh", "node", "--gh", "fake-gh.mjs"])).unwrap();
        assert_eq!(parsed.programs.gh, ["node", "fake-gh.mjs"]);
        assert_eq!(Options::default().programs.gh, ["gh"]);
    }

    #[test]
    fn adds_or_replaces_agents() {
        let parsed = options(args(&["--agent", "fake=/bin/fake", "--agent", "claude=/x"])).unwrap();
        assert_eq!(
            parsed.programs.agents.get("fake"),
            Some(&vec!["/bin/fake".to_owned()])
        );
        assert_eq!(
            parsed.programs.agents.get("claude"),
            Some(&vec!["/x".to_owned()])
        );
        for bad in ["fake", "=/bin/fake", "fake="] {
            assert!(options(args(&["--agent", bad])).is_err(), "{bad}");
        }
    }

    #[test]
    fn refuses_unknown_or_incomplete_arguments() {
        assert!(options(args(&["--reports-dir"])).is_err());
        assert!(options(args(&["--data-dir"])).is_err());
        assert!(options(args(&["--verbose"])).is_err());
        assert!(options(args(&["--idle-stop-ms", "soon"])).is_err());
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn idle_waits_for_a_whole_period_without_clients() {
        let holds = Arc::new(watch::Sender::new(0_usize));
        let period = Duration::from_secs(60);
        let idle = tokio::spawn(idle(holds.subscribe(), period));
        tokio::time::sleep(period / 2).await;
        let connected = Hold::new(Arc::clone(&holds));
        tokio::time::sleep(period * 2).await;
        assert!(
            !idle.is_finished(),
            "a connected client keeps the daemon running"
        );
        drop(connected);
        tokio::time::sleep(period / 2).await;
        assert!(
            !idle.is_finished(),
            "the wait starts again when the last client leaves"
        );
        tokio::time::sleep(period).await;
        assert!(idle.is_finished());
    }
}
