//! A fake agent for tests (decision 0042). It speaks the Agent Client Protocol over standard input
//! and output, and does what each prompt says, deterministically:
//!
//! - `say <text>` streams the text back as two message chunks.
//! - `write <path> <text>` asks permission to edit the path, and writes the text there if allowed.
//! - `run <command>` asks permission to run the command, and says which answer it got. It never runs
//!   anything.
//! - `withdraw <command>` asks the same, and takes the question back at once.
//! - `wait` does nothing until the turn is cancelled.
//! - `sleep <milliseconds>` ends the turn after that long, as a slow agent would.
//! - `linger` makes it keep running after its input closes, as a stuck agent would, so a test can
//!   check that it is stopped rather than left to exit on its own.
//! - `whoami` says which session the prompt was for, and how many texts the prompt held.
//! - `delegate <text>` starts a sub-agent that says the text and starts a sub-agent of its own, as
//!   agents that delegate do, if the client offered sub-agents. Otherwise it says it cannot.
//! - `delegate-run <command>` starts a sub-agent that asks permission to run the command.
//!
//! After its first prompt it names the session, as agents that title their sessions do: "Fake work:"
//! and the prompt's first word.
//!
//! It can resume a session by id, unless `SENTA_FAKE_AGENT_NO_RESUME` is set in its environment. With
//! `SENTA_FAKE_AGENT_LOAD_ONLY` set it cannot resume but can load a session, replaying a message
//! saying so as loading agents replay their history. Tests use these to see what a daemon does with
//! each kind of agent.
//!
//! The last text of a prompt is the command; anything before it, such as a note from the daemon,
//! is ignored. Anything else ends the turn with a refusal. It writes its process id to a file in each session's
//! folder, so tests can see that it was stopped. It is never shipped to anyone.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use agents::ProtocolVersion;
use agents::acp::{
    AgentCapabilities, AgentResponse, ClientNotification, ClientRequest, ContentBlock,
    ContentChunk, IdleStateUpdate, InitializeResponse, LoadSessionResponse, NewSessionResponse,
    PermissionOption, PermissionOptionKind, PromptRequest, PromptResponse, RequestId,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    ResumeSessionResponse, RunningStateUpdate, SessionCapabilities, SessionId, SessionInfoUpdate,
    SessionNotification, SessionResumeCapabilities, SessionUpdate, StateUpdate, StopReason,
    SubagentUpdate, TextContent, ToolCall, ToolCallLocation, ToolCallStatus, ToolCallUpdate,
    ToolCallUpdateFields, ToolKind,
};
use serde_json::{Map, Value, json};

const PID_FILE: &str = "fake-agent.pid";
const LOAD_ONLY: &str = "SENTA_FAKE_AGENT_LOAD_ONLY";
/// What it replays when loading a session. A daemon must not record it again.
const REPLAYED: &str = "replayed from an earlier run";

fn main() {
    let mut agent = Agent {
        lines: std::io::stdin().lock().lines(),
        cwd: PathBuf::new(),
        sessions: 0,
        waiting: None,
        linger: false,
        titled: false,
        subagents: false,
        next_id: 0,
    };
    agent.run();
    if agent.linger {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}

struct Agent<L> {
    lines: L,
    cwd: PathBuf,
    sessions: u32,
    /// A `wait` turn not yet answered: its request id.
    waiting: Option<RequestId>,
    /// Whether to keep running once input ends.
    linger: bool,
    /// Whether it has named the session yet.
    titled: bool,
    /// Whether the client offered to show sub-agents as sessions of their own.
    subagents: bool,
    next_id: i64,
}

impl<L: Iterator<Item = std::io::Result<String>>> Agent<L> {
    fn run(&mut self) {
        while let Some(mut message) = self.next_message() {
            let params = message.remove("params").unwrap_or(Value::Null);
            let id = message.remove("id");
            let Some(method) = message.get("method").and_then(Value::as_str) else {
                continue;
            };
            match id.map(serde_json::from_value::<RequestId>) {
                Some(Ok(id)) => match ClientRequest::from_method_and_params(method, &params) {
                    Ok(request) => self.handle(id, request),
                    Err(_) => send(&json!({
                        "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32601, "message": "unknown method" },
                    })),
                },
                Some(Err(_)) => {}
                None => {
                    if let Ok(ClientNotification::CancelNotification(_)) =
                        ClientNotification::from_method_and_params(method, &params)
                        && let Some(id) = self.waiting.take()
                    {
                        reply(
                            &id,
                            &AgentResponse::PromptResponse(PromptResponse::new(
                                StopReason::Cancelled,
                            )),
                        );
                    }
                }
            }
        }
    }

    fn next_message(&mut self) -> Option<Map<String, Value>> {
        loop {
            let line = self.lines.next()?.ok()?;
            if let Ok(Value::Object(message)) = serde_json::from_str(&line) {
                return Some(message);
            }
        }
    }

    fn handle(&mut self, id: RequestId, request: ClientRequest) {
        match request {
            ClientRequest::InitializeRequest(initialize) => {
                self.subagents = initialize.client_capabilities.subagents.is_some();
                let load_only = std::env::var_os(LOAD_ONLY).is_some();
                let mut sessions = SessionCapabilities::new();
                if std::env::var_os("SENTA_FAKE_AGENT_NO_RESUME").is_none() && !load_only {
                    sessions = sessions.resume(SessionResumeCapabilities::new());
                }
                let capabilities = AgentCapabilities::new()
                    .session_capabilities(sessions)
                    .load_session(load_only);
                reply(
                    &id,
                    &AgentResponse::InitializeResponse(
                        InitializeResponse::new(ProtocolVersion::V1)
                            .agent_capabilities(capabilities),
                    ),
                );
            }
            ClientRequest::NewSessionRequest(new) => {
                self.started(new.cwd);
                self.sessions += 1;
                // Unique across runs, so a test can tell a resumed session from a new one.
                let session = format!("fake-session-{}-{}", std::process::id(), self.sessions);
                reply(
                    &id,
                    &AgentResponse::NewSessionResponse(NewSessionResponse::new(session)),
                );
            }
            ClientRequest::LoadSessionRequest(load) => {
                self.started(load.cwd);
                update(
                    &load.session_id,
                    SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(
                        TextContent::new(REPLAYED),
                    ))),
                );
                reply(
                    &id,
                    &AgentResponse::LoadSessionResponse(LoadSessionResponse::new()),
                );
            }
            ClientRequest::ResumeSessionRequest(resume) => {
                self.started(resume.cwd);
                reply(
                    &id,
                    &AgentResponse::ResumeSessionResponse(ResumeSessionResponse::new()),
                );
            }
            ClientRequest::PromptRequest(prompt) => self.prompt(id, &prompt),
            _ => send(&json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": "not supported by the fake agent" },
            })),
        }
    }

    /// Works in `cwd` from now on, and lets a test check that stopping the daemon stopped it.
    fn started(&mut self, cwd: PathBuf) {
        self.cwd = cwd;
        let _ = std::fs::write(self.cwd.join(PID_FILE), std::process::id().to_string());
    }

    fn prompt(&mut self, id: RequestId, prompt: &PromptRequest) {
        let text = prompt
            .prompt
            .iter()
            .rev()
            .find_map(|block| match block {
                ContentBlock::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let session = &prompt.session_id;
        if !self.titled {
            self.titled = true;
            let first = text.split_whitespace().next().unwrap_or("nothing");
            update(
                session,
                SessionUpdate::SessionInfoUpdate(
                    SessionInfoUpdate::new().title(format!("Fake work: {first}")),
                ),
            );
        }
        let (command, rest) = text.split_once(' ').unwrap_or((text.as_str(), ""));
        let stop = match command {
            "say" => {
                let middle = rest.len() / 2;
                let middle = (middle..=rest.len())
                    .find(|i| rest.is_char_boundary(*i))
                    .unwrap_or(0);
                for part in [&rest[..middle], &rest[middle..]] {
                    update(
                        session,
                        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(
                            TextContent::new(part),
                        ))),
                    );
                }
                StopReason::EndTurn
            }
            "write" => {
                let (path, contents) = rest.split_once(' ').unwrap_or((rest, ""));
                self.write(session, Path::new(path), contents);
                StopReason::EndTurn
            }
            "whoami" => {
                let texts = prompt
                    .prompt
                    .iter()
                    .filter(|block| matches!(block, ContentBlock::Text(_)))
                    .count();
                update(
                    session,
                    SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(
                        TextContent::new(format!("{session} {texts}")),
                    ))),
                );
                StopReason::EndTurn
            }
            "run" => self.ask_to_run(session, session, rest),
            "withdraw" => self.ask_and_withdraw(session, rest),
            "delegate-run" => self.delegate_run(session, rest),
            "delegate" if self.subagents => {
                delegate(session, rest);
                StopReason::EndTurn
            }
            "delegate" => {
                say(session, "cannot delegate");
                StopReason::EndTurn
            }
            "linger" => {
                self.linger = true;
                StopReason::EndTurn
            }
            "sleep" => {
                let ms = rest.trim().parse().unwrap_or(0);
                std::thread::sleep(std::time::Duration::from_millis(ms));
                StopReason::EndTurn
            }
            "wait" => {
                self.waiting = Some(id);
                return;
            }
            _ => StopReason::Refusal,
        };
        reply(
            &id,
            &AgentResponse::PromptResponse(PromptResponse::new(stop)),
        );
    }

    fn write(&mut self, session: &SessionId, path: &Path, contents: &str) {
        let target = self.cwd.join(path);
        let location = vec![ToolCallLocation::new(&target)];
        update(
            session,
            SessionUpdate::ToolCall(
                ToolCall::new("write-1", format!("Write {}", path.display()))
                    .kind(ToolKind::Edit)
                    .locations(location.clone()),
            ),
        );
        let fields = ToolCallUpdateFields::new()
            .kind(ToolKind::Edit)
            .locations(location);
        let asked = RequestPermissionRequest::new(
            session.clone(),
            ToolCallUpdate::new("write-1", fields),
            vec![
                PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
                PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
            ],
        );
        let allowed = self.ask(&asked).is_some_and(|answer| {
            matches!(answer.outcome, RequestPermissionOutcome::Selected(selected)
                if selected.option_id.to_string() == "allow")
        });
        let status = if allowed && std::fs::write(&target, contents).is_ok() {
            ToolCallStatus::Completed
        } else {
            ToolCallStatus::Failed
        };
        update(
            session,
            SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "write-1",
                ToolCallUpdateFields::new().status(status),
            )),
        );
    }

    /// Asks, as `asking`, to run `command`, and says in `session` what the answer was.
    fn ask_to_run(&mut self, session: &SessionId, asking: &SessionId, command: &str) -> StopReason {
        match self
            .ask(&may_run(asking, command))
            .map(|answer| answer.outcome)
        {
            Some(RequestPermissionOutcome::Selected(selected)) => {
                say(session, &format!("answered {}", selected.option_id));
                StopReason::EndTurn
            }
            _ => StopReason::Cancelled,
        }
    }

    fn ask_and_withdraw(&mut self, session: &SessionId, command: &str) -> StopReason {
        let number = self.request(&may_run(session, command));
        send(&json!({
            "jsonrpc": "2.0", "method": "$/cancel_request", "params": { "requestId": number },
        }));
        say(session, "withdrew");
        StopReason::EndTurn
    }

    /// A sub-agent that asks to run `command`, on its own session.
    fn delegate_run(&mut self, session: &SessionId, command: &str) -> StopReason {
        let helper = SessionId::new(format!("{session}-runner"));
        let announce = |state| {
            let runner = SubagentUpdate::new(helper.clone());
            let runner = runner.title("Runner").state(state);
            update(session, SessionUpdate::SubagentUpdate(runner));
        };
        announce(StateUpdate::Running(RunningStateUpdate::new()));
        let stop = self.ask_to_run(session, &helper, command);
        announce(StateUpdate::Idle(IdleStateUpdate::new()));
        stop
    }

    /// Asks the client for permission. Returns the request's number, which its answer carries.
    fn request(&mut self, asked: &RequestPermissionRequest) -> i64 {
        self.next_id += 1;
        send(&json!({
            "jsonrpc": "2.0", "id": self.next_id, "method": "session/request_permission",
            "params": asked,
        }));
        self.next_id
    }

    /// Asks the client for permission and waits for its answer.
    fn ask(&mut self, asked: &RequestPermissionRequest) -> Option<RequestPermissionResponse> {
        let id = self.request(asked);
        loop {
            let mut message = self.next_message()?;
            if message.get("id").and_then(Value::as_i64) == Some(id)
                && !message.contains_key("method")
            {
                return serde_json::from_value(message.remove("result")?).ok();
            }
        }
    }
}

/// A request to run `command`, with the kinds of answers agents offer.
fn may_run(session: &SessionId, command: &str) -> RequestPermissionRequest {
    let fields = ToolCallUpdateFields::new()
        .kind(ToolKind::Execute)
        .title(command.to_owned());
    RequestPermissionRequest::new(
        session.clone(),
        ToolCallUpdate::new("run-1", fields),
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("always", "Always allow", PermissionOptionKind::AllowAlways),
            PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
        ],
    )
}

/// A sub-agent that says `text` and starts one of its own, which reads a file, each reported on its
/// own session.
fn delegate(session: &SessionId, text: &str) {
    let helper = SessionId::new(format!("{session}-helper"));
    let reader = SessionId::new(format!("{session}-reader"));
    let running = || StateUpdate::Running(RunningStateUpdate::new());
    let idle = || StateUpdate::Idle(IdleStateUpdate::new());
    update(
        session,
        SessionUpdate::SubagentUpdate(
            SubagentUpdate::new(helper.clone())
                .title("Helper")
                .description(text.to_owned())
                .state(running()),
        ),
    );
    let middle = (text.len() / 2..=text.len())
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    for part in [&text[..middle], &text[middle..]] {
        say(&helper, part);
    }
    update(
        &helper,
        SessionUpdate::SubagentUpdate(
            SubagentUpdate::new(reader.clone())
                .title("Reader")
                .state(running()),
        ),
    );
    update(
        &reader,
        SessionUpdate::ToolCall(ToolCall::new("read-1", "Read notes.md").kind(ToolKind::Read)),
    );
    update(
        &reader,
        SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "read-1",
            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
        )),
    );
    update(
        &helper,
        SessionUpdate::SubagentUpdate(SubagentUpdate::new(reader).state(idle())),
    );
    update(
        session,
        SessionUpdate::SubagentUpdate(SubagentUpdate::new(helper).state(idle())),
    );
    say(session, "delegated");
}

fn say(session: &SessionId, text: &str) {
    update(
        session,
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(TextContent::new(
            text,
        )))),
    );
}

fn update(session: &SessionId, update: SessionUpdate) {
    let notification = SessionNotification::new(session.clone(), update);
    send(&json!({ "jsonrpc": "2.0", "method": "session/update", "params": notification }));
}

fn reply(id: &RequestId, response: &AgentResponse) {
    send(&json!({ "jsonrpc": "2.0", "id": id, "result": response }));
}

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}
