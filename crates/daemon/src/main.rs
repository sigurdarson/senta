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

/// Reads the command line. The only option is `--reports-dir <folder>`, where panic reports go.
fn reports_dir(mut args: impl Iterator<Item = OsString>) -> Result<Option<PathBuf>, String> {
    let mut dir = None;
    while let Some(arg) = args.next() {
        if arg == "--reports-dir" {
            let value = args.next().ok_or("--reports-dir needs a folder")?;
            dir = Some(PathBuf::from(value));
        } else {
            return Err(format!("unknown argument {}", arg.to_string_lossy()));
        }
    }
    Ok(dir)
}

async fn run() -> Result<(), String> {
    let reports_dir = reports_dir(std::env::args_os().skip(1))?;
    let token = token::generate().map_err(|e| format!("could not create a token: {e}"))?;
    if let Some(dir) = reports_dir {
        reports::install(dir, vec![token.0.clone()]);
    }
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
    let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    let Ok(Some(Ok(Message::Text(first)))) =
        tokio::time::timeout(HELLO_TIMEOUT, socket.next()).await
    else {
        let _ = socket.close(None).await;
        return;
    };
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
    fn reads_the_reports_folder() {
        assert_eq!(reports_dir(args(&[])).unwrap(), None);
        assert_eq!(
            reports_dir(args(&["--reports-dir", "some/folder"])).unwrap(),
            Some(PathBuf::from("some/folder"))
        );
    }

    #[test]
    fn refuses_unknown_or_incomplete_arguments() {
        assert!(reports_dir(args(&["--reports-dir"])).is_err());
        assert!(reports_dir(args(&["--verbose"])).is_err());
    }
}
