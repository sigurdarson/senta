//! A distinct local address for each variation (decisions 0007 and 0037).
//!
//! Every variation is reached at its own hostname under `localhost`, on the port its service listens
//! on. Browsers built on Chromium, which include the desktop shell, send any name under `localhost`
//! to this machine without asking a name server, and they keep cookies and storage apart by
//! hostname. So variations cannot see each other's sessions, with no proxy in between.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Where a service listens. Only this machine can reach it.
pub const LISTEN_HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// The hostname for a variation. Its id must be a valid hostname label, which the daemon's ids are.
#[must_use]
pub fn hostname(variation: &str) -> String {
    format!("{variation}.localhost")
}

/// The address a person or a frame opens to see a variation's service.
#[must_use]
pub fn url(variation: &str, port: u16, path: &str) -> String {
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    format!("http://{}:{port}{path}", hostname(variation))
}

/// A port no other program is listening on right now, for a service to listen on.
///
/// # Errors
/// If the system cannot give out a port.
pub fn free_port() -> std::io::Result<u16> {
    // The system picks an unused port; it is released again for the service to take.
    TcpListener::bind(SocketAddr::from((LISTEN_HOST, 0)))?
        .local_addr()
        .map(|address| address.port())
}

#[derive(Debug)]
pub enum NotReady {
    /// Nothing answered with success before the deadline. Holds the last status seen, if any.
    TimedOut(Option<u16>),
}

impl std::fmt::Display for NotReady {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TimedOut(None) => write!(f, "the service did not answer in time"),
            Self::TimedOut(Some(status)) => {
                write!(
                    f,
                    "the service did not become ready in time; it last answered with status {status}"
                )
            }
        }
    }
}

/// Waits until the service answers `path` with success, asking for it by the variation's own
/// hostname, which also proves the service accepts that hostname. `keep_waiting` is checked between
/// attempts, so the caller can give up early, for example when the service has exited.
///
/// # Errors
/// If the service does not answer with success before `timeout`.
pub fn wait_until_ready(
    variation: &str,
    port: u16,
    path: &str,
    timeout: Duration,
    mut keep_waiting: impl FnMut() -> bool,
) -> Result<Duration, NotReady> {
    let started = Instant::now();
    let mut last = None;
    while started.elapsed() < timeout && keep_waiting() {
        match status(variation, port, path) {
            Some(code) if (200..400).contains(&code) => return Ok(started.elapsed()),
            seen => last = seen.or(last),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(NotReady::TimedOut(last))
}

/// The status of one request for `path`, or nothing if the service did not answer.
fn status(variation: &str, port: u16, path: &str) -> Option<u16> {
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from((LISTEN_HOST, port)),
        Duration::from_secs(1),
    )
    .ok()?;
    // A development server may compile the page before answering the first request.
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .ok()?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {}:{port}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
        hostname(variation)
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut head = [0_u8; 32];
    let read = stream.read(&mut head).ok()?;
    let line = std::str::from_utf8(head.get(..read)?).ok()?;
    line.strip_prefix("HTTP/1.")?.get(2..5)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn each_variation_has_its_own_hostname_and_address() {
        assert_eq!(hostname("a1b2c3"), "a1b2c3.localhost");
        assert_eq!(url("a1b2c3", 41000, "/"), "http://a1b2c3.localhost:41000/");
        assert_eq!(
            url("a1b2c3", 41000, "health"),
            "http://a1b2c3.localhost:41000/health"
        );
        assert_ne!(hostname("a1b2c3"), hostname("d4e5f6"));
    }

    /// Held by every test here that takes a port from the system. Tests run in parallel, and the
    /// system may hand a port that `free_port` just released to another test's server, so the test
    /// that checks the released port can be taken would fail because of its neighbour.
    static PORTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ports() -> std::sync::MutexGuard<'static, ()> {
        PORTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[test]
    fn free_ports_can_be_listened_on() {
        let _ports = ports();
        let port = free_port().unwrap();
        assert_ne!(port, 0);
        assert!(TcpListener::bind(SocketAddr::from((LISTEN_HOST, port))).is_ok());
    }

    /// A tiny server that answers 503 until `ready` is set, then 200, and records the Host header.
    fn server(ready: Arc<AtomicBool>, hosts: Arc<std::sync::Mutex<Vec<String>>>) -> u16 {
        let listener = {
            let _ports = ports();
            TcpListener::bind(SocketAddr::from((LISTEN_HOST, 0))).unwrap()
        };
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut request = [0_u8; 1024];
                let read = stream.read(&mut request).unwrap_or(0);
                let text = String::from_utf8_lossy(&request[..read]).into_owned();
                if let Some(host) = text.lines().find_map(|line| line.strip_prefix("Host: ")) {
                    hosts.lock().unwrap().push(host.to_owned());
                }
                let status = if ready.load(Ordering::SeqCst) {
                    "200 OK"
                } else {
                    "503 Service Unavailable"
                };
                let _ = stream.write_all(
                    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n").as_bytes(),
                );
            }
        });
        port
    }

    #[test]
    fn readiness_waits_for_success_and_asks_by_the_variations_hostname() {
        let ready = Arc::new(AtomicBool::new(false));
        let hosts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let port = server(Arc::clone(&ready), Arc::clone(&hosts));
        let flip = Arc::clone(&ready);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flip.store(true, Ordering::SeqCst);
        });
        let waited =
            wait_until_ready("a1b2c3", port, "/", Duration::from_secs(10), || true).unwrap();
        assert!(
            waited >= Duration::from_millis(250),
            "it kept waiting while the server said 503"
        );
        assert!(
            hosts
                .lock()
                .unwrap()
                .iter()
                .all(|host| host == &format!("a1b2c3.localhost:{port}"))
        );
    }

    #[test]
    fn readiness_gives_up_with_the_last_status_or_when_told_to() {
        let hosts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let port = server(Arc::new(AtomicBool::new(false)), hosts);
        let error =
            wait_until_ready("a1b2c3", port, "/", Duration::from_millis(400), || true).unwrap_err();
        assert!(matches!(error, NotReady::TimedOut(Some(503))), "{error}");

        let closed = free_port().unwrap();
        let started = Instant::now();
        let error =
            wait_until_ready("a1b2c3", closed, "/", Duration::from_secs(30), || false).unwrap_err();
        assert!(matches!(error, NotReady::TimedOut(None)));
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "a caller that stops waiting is obeyed at once"
        );
    }
}
