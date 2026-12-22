//! Terminals in a copy: the person's own shell, in a pseudo-terminal the daemon owns (decision 0052).
//!
//! A terminal is supervised like any process tree the daemon starts (decision 0034): it is recorded
//! while it runs, so a terminal left by a crashed daemon is stopped on the next start; every process
//! in it carries the tree's marker; and stopping it stops what it started, including jobs the shell
//! moved to process groups of their own. What it prints is never written anywhere by this module.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::platform;
use crate::processes::{
    MARKER, ProcessError, Processes, Stopped, new_id, now_ms, program_name, sweep,
};
use crate::store::ProcessRecord;

/// How long a terminal's shell has to exit after its pseudo-terminal closes, before it is killed.
const HANGUP_GRACE: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(20);

/// A running terminal.
pub struct Terminal {
    id: String,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    seen: BTreeSet<u32>,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A terminal's output, to read, and its input, to write.
///
/// The output must be read until it ends, also while the terminal closes: a process leaving a
/// terminal waits until what it printed has been read, so a terminal whose output is not read can
/// never finish closing.
pub struct TerminalIo {
    pub output: Box<dyn Read + Send>,
    pub input: Box<dyn Write + Send>,
}

fn start_error(error: impl std::fmt::Display) -> ProcessError {
    ProcessError::Start(std::io::Error::other(error.to_string()))
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminal {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Tells the terminal its new size, as its window changed.
    ///
    /// # Errors
    /// If the pseudo-terminal refuses.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), ProcessError> {
        self.master.resize(size(cols, rows)).map_err(start_error)
    }

    /// Records the terminal's current descendants, so one that leaves its group is still known when
    /// the terminal is stopped. Call it regularly.
    pub fn observe(&mut self) {
        if let Some(pid) = self.child.process_id() {
            self.seen.extend(platform::descendants(pid));
        }
    }

    /// Whether its shell has exited.
    pub fn has_exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Processes<'_> {
    /// Opens a terminal running the person's shell in `dir`, `cols` by `rows` characters, and records
    /// it. On macOS and Linux the shell starts as a login shell, so it has the person's own setup.
    ///
    /// # Errors
    /// If the pseudo-terminal or the shell cannot be started, or recorded. A shell that started is
    /// stopped again.
    pub fn open_terminal(
        &self,
        dir: &Path,
        cols: u16,
        rows: u16,
    ) -> Result<(Terminal, TerminalIo), ProcessError> {
        let id = new_id()?;
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(start_error)?;
        let mut command = CommandBuilder::new_default_prog();
        command.cwd(dir);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env(MARKER, &id);
        let program = program_name(Path::new(&command.get_shell()));
        let child = pair.slave.spawn_command(command).map_err(start_error)?;
        // The terminal end the shell holds; the shell has its own copy now.
        drop(pair.slave);
        let mut terminal = Terminal {
            id,
            master: pair.master,
            child,
            seen: BTreeSet::new(),
        };
        let io = terminal
            .master
            .try_clone_reader()
            .and_then(|output| terminal.master.take_writer().map(|input| (output, input)));
        let leader = terminal.child.process_id();
        let recorded = match (io, leader) {
            (Ok((output, input)), Some(leader)) => self
                .store_process(&ProcessRecord {
                    id: terminal.id.clone(),
                    leader,
                    program,
                    started_at_ms: now_ms(),
                })
                .map(|()| TerminalIo { output, input }),
            (Err(error), _) => Err(start_error(error)),
            (_, None) => Err(start_error("the shell has no process id")),
        };
        match recorded {
            Ok(io) => Ok((terminal, io)),
            Err(error) => {
                let _ = terminal.child.kill();
                let _ = terminal.child.wait();
                Err(error)
            }
        }
    }

    /// Closes a terminal: hangs up its shell, waits briefly, kills it if it is still running, then
    /// stops anything it started, and forgets it.
    ///
    /// # Errors
    /// If the record cannot be removed from the store. The terminal is stopped regardless.
    pub fn close_terminal(&self, mut terminal: Terminal) -> Result<Stopped, ProcessError> {
        terminal.observe();
        let leader = terminal.child.process_id();
        let mut stopped = Stopped::default();
        // Closing the pseudo-terminal hangs up the shell, as closing a terminal window does.
        drop(terminal.master);
        let deadline = Instant::now() + HANGUP_GRACE;
        while !matches!(terminal.child.try_wait(), Ok(Some(_))) && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        if !matches!(terminal.child.try_wait(), Ok(Some(_))) {
            stopped.forced = true;
            if let Some(leader) = leader {
                platform::kill_group(leader);
            }
            let _ = terminal.child.kill();
        }
        let _ = terminal.child.wait();
        (stopped.escaped, stopped.survivors) = sweep(&terminal.id, &terminal.seen);
        self.forget_process(&terminal.id)?;
        Ok(stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::testing::TempDir;

    type Input = std::sync::Arc<std::sync::Mutex<Box<dyn Write + Send>>>;

    /// What a terminal asks when it wants to know where the cursor is. Windows asks it as a terminal
    /// starts, and shows nothing until it is answered.
    const CURSOR_QUERY: &[u8] = b"\x1b[6n";

    /// Reads a terminal's output until it ends, as its owner must, passing on what it reads. Answers
    /// the cursor query as a terminal would, which the window's terminal does in the app.
    fn drain(mut output: Box<dyn Read + Send>, input: Input) -> std::sync::mpsc::Receiver<Vec<u8>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0_u8; 4096];
            while let Ok(read) = output.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                let chunk = &buffer[..read];
                if chunk.windows(CURSOR_QUERY.len()).any(|w| w == CURSOR_QUERY) {
                    let mut input = input.lock().unwrap();
                    let _ = input.write_all(b"\x1b[1;1R").and_then(|()| input.flush());
                }
                // Keeps reading after the test stops listening, so the terminal can close.
                let _ = sender.send(chunk.to_vec());
            }
        });
        receiver
    }

    fn type_line(input: &Input, line: &str) {
        let mut input = input.lock().unwrap();
        // A carriage return is what the Enter key sends, in every shell.
        input.write_all(format!("{line}\r").as_bytes()).unwrap();
        input.flush().unwrap();
    }

    /// What the terminal printed until `wanted` appeared, or after a while without it.
    fn until(output: &std::sync::mpsc::Receiver<Vec<u8>>, wanted: &str) -> String {
        let mut seen = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Ok(chunk) = output.recv_timeout(Duration::from_millis(100)) {
                seen.extend(chunk);
                if String::from_utf8_lossy(&seen).contains(wanted) {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&seen).into_owned()
    }

    #[test]
    fn a_terminal_runs_the_shell_in_its_folder_and_closes_without_leftovers() {
        let dir = TempDir::new("terminal");
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let processes = Processes::new(&store);
        let folder = dir.path().join("copy");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("marker-file.txt"), "x").unwrap();

        let (mut terminal, io) = processes.open_terminal(&folder, 80, 24).unwrap();
        let input: Input = std::sync::Arc::new(std::sync::Mutex::new(io.input));
        let output = drain(io.output, std::sync::Arc::clone(&input));
        assert_eq!(
            store.processes().unwrap().len(),
            1,
            "it is recorded while it runs"
        );
        terminal.resize(100, 30).unwrap();
        // Lists the folder and prints the terminal's marker, whatever the shell: each line is
        // written for Unix shells and for cmd, and the one a shell does not know does no harm. The
        // terminal echoes what is typed, so the test waits for the marker's value, which only the
        // shell's output contains.
        for line in [
            "ls",
            "dir",
            &format!("echo ${MARKER}"),
            &format!("echo %{MARKER}%"),
        ] {
            type_line(&input, line);
        }
        let shown = until(&output, terminal.id());
        assert!(
            shown.contains("marker-file.txt"),
            "it starts in its folder:\n{shown}"
        );
        terminal.observe();
        assert!(!terminal.has_exited());

        let stopped = processes.close_terminal(terminal).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert_eq!(
            store.processes().unwrap(),
            Vec::new(),
            "and forgotten once closed"
        );
    }

    #[test]
    fn closing_a_terminal_stops_what_its_shell_started() {
        let dir = TempDir::new("terminal-children");
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let processes = Processes::new(&store);
        let (mut terminal, io) = processes.open_terminal(dir.path(), 80, 24).unwrap();
        let input: Input = std::sync::Arc::new(std::sync::Mutex::new(io.input));
        let _output = drain(io.output, std::sync::Arc::clone(&input));
        // A long-running program in the foreground, as a person would start a development server,
        // that ignores the hangup a closing terminal sends, as some servers do. Node is on every
        // machine that builds this project, and the quoting suits every shell.
        type_line(
            &input,
            "node -e \"process.on('SIGHUP', () => {}); setTimeout(() => {}, 60000)\"",
        );
        // Found by the marker every process in the terminal carries, which works on every platform,
        // leaving out the shell itself.
        let shell = terminal.child.process_id();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut children = Vec::new();
        while children.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            terminal.observe();
            children = crate::processes::marked_processes(terminal.id());
            children.retain(|pid| Some(*pid) != shell);
        }
        assert!(!children.is_empty(), "the program started under the shell");
        let stopped = processes.close_terminal(terminal).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert!(
            children.iter().all(|pid| !platform::is_alive(*pid)),
            "what the shell started is stopped too"
        );
        drop(input);
    }
}
