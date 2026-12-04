//! The headless daemon. It owns all state and all processes. See docs/decisions/0001.
//!
//! It listens for clients on a local WebSocket and writes one line saying where to connect and with
//! which token. It outlives the interface that started it (decision 0041): one daemon runs per data
//! folder, and starting another while it runs prints the running one's line and exits. It stops when
//! a client asks it to, or once it has had no client for a while, so it never runs on unnoticed.

mod handshake;
mod instance;
mod platform;
mod reports;
mod token;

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
use tokio::sync::{Notify, watch};
use tokio_tungstenite::tungstenite::Message;
use variations::{Copies, Processes, Store};

use crate::instance::Claim;

/// How long a new connection has to send its hello before it is closed.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the daemon keeps running with no client connected before it stops itself.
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
/// `--idle-stop-ms <milliseconds>` replaces the idle period, for tests.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    reports_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    idle_stop: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            reports_dir: None,
            data_dir: None,
            idle_stop: IDLE_STOP,
        }
    }
}

fn options(mut args: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let name = arg.to_string_lossy();
        if name != "--reports-dir" && name != "--data-dir" && name != "--idle-stop-ms" {
            return Err(format!("unknown argument {name}"));
        }
        let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
        if name == "--idle-stop-ms" {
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
    Ok(options)
}

/// Prints how long each startup and handshake step took, when `SENTA_TIMINGS` is set, as the smoke
/// test does. It names steps and times only, never values.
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

    let shared = Arc::new(Shared {
        token,
        clients: watch::Sender::new(0),
        stop: Notify::new(),
    });
    tokio::select! {
        () = accept_connections(listener, Arc::clone(&shared)) => {}
        () = shared.stop.notified() => eprintln!("daemon: stopping, as a client asked"),
        () = idle(shared.clients.subscribe(), options.idle_stop) => {
            eprintln!("daemon: stopping, no client for {} ms", options.idle_stop.as_millis());
        }
    }
    // Nothing runs under the daemon yet. When something does, it is stopped here. Dropping the
    // instance then removes the connection file and frees the folder for the next daemon.
    drop(instance);
    Ok(())
}

/// What every connection shares.
struct Shared {
    token: Token,
    /// How many clients are connected and welcomed.
    clients: watch::Sender<usize>,
    /// Signalled when a client asks the daemon to stop.
    stop: Notify,
}

/// Counts a welcomed client for as long as it stays connected.
struct Connected<'a>(&'a watch::Sender<usize>);

impl<'a> Connected<'a> {
    fn new(clients: &'a watch::Sender<usize>) -> Self {
        clients.send_modify(|count| *count += 1);
        Self(clients)
    }
}

impl Drop for Connected<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

/// Returns once no client has been connected for `period`. A client connecting restarts the wait.
async fn idle(mut clients: watch::Receiver<usize>, period: Duration) {
    loop {
        if clients.wait_for(|count| *count == 0).await.is_err() {
            return;
        }
        if tokio::time::timeout(period, clients.wait_for(|count| *count > 0))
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
    let _connected = Connected::new(&shared.clients);
    while let Some(Ok(message)) = socket.next().await {
        if let Message::Text(text) = message
            && let Ok(ClientMessage::Stop) = serde_json::from_str(text.as_str())
        {
            shared.stop.notify_one();
        }
    }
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
            }
        );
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
        let clients = watch::Sender::new(0_usize);
        let period = Duration::from_secs(60);
        let idle = tokio::spawn(idle(clients.subscribe(), period));
        tokio::time::sleep(period / 2).await;
        let connected = Connected::new(&clients);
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
