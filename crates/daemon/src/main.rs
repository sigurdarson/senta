//! The headless daemon. It owns all state and all processes. See docs/decisions/0001.
//!
//! It listens for clients on a local WebSocket, writes one line saying where to connect and with
//! which token, and runs until its standard input closes. A parent that exits, or crashes, closes
//! that input, so the daemon never outlives the process that started it.

mod handshake;
mod platform;
mod reports;
mod token;

use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use protocol::{DaemonMessage, DaemonReady, Token};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use variations::{Copies, Processes, Store};

/// How long a new connection has to send its hello before it is closed.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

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
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    reports_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
}

fn options(mut args: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let slot = if arg == "--reports-dir" {
            &mut options.reports_dir
        } else if arg == "--data-dir" {
            &mut options.data_dir
        } else {
            return Err(format!("unknown argument {}", arg.to_string_lossy()));
        };
        let value = args
            .next()
            .ok_or_else(|| format!("{} needs a folder", arg.to_string_lossy()))?;
        *slot = Some(PathBuf::from(value));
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

    announce(&DaemonReady {
        port,
        token: token.clone(),
    })
    .await?;

    tokio::select! {
        () = accept_connections(listener, token) => Ok(()),
        () = wait_for_stdin_to_close() => Ok(()),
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

async fn accept_connections(listener: TcpListener, token: Token) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(serve(stream, token.clone()));
            }
            Err(error) => eprintln!("daemon: could not accept a connection: {error}"),
        }
    }
}

async fn wait_for_stdin_to_close() {
    let mut stdin = tokio::io::stdin();
    let mut buffer = [0_u8; 256];
    // Input is not used yet. End of input, or an error reading it, means the parent is gone.
    while matches!(stdin.read(&mut buffer).await, Ok(n) if n > 0) {}
}

async fn serve(stream: TcpStream, token: Token) {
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
    let reply = handshake::respond(first.as_str(), &token);
    let welcomed = matches!(reply, DaemonMessage::Welcome { .. });
    let Ok(encoded) = serde_json::to_string(&reply) else {
        return;
    };
    if socket.send(Message::text(encoded)).await.is_err() || !welcomed {
        let _ = socket.close(None).await;
        return;
    }
    // No further messages exist yet. Keep the connection open until the client closes it.
    while let Some(Ok(_)) = socket.next().await {}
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
            options(args(&["--reports-dir", "reports", "--data-dir", "data"])).unwrap(),
            Options {
                reports_dir: Some(PathBuf::from("reports")),
                data_dir: Some(PathBuf::from("data")),
            }
        );
    }

    #[test]
    fn refuses_unknown_or_incomplete_arguments() {
        assert!(options(args(&["--reports-dir"])).is_err());
        assert!(options(args(&["--data-dir"])).is_err());
        assert!(options(args(&["--verbose"])).is_err());
    }
}
