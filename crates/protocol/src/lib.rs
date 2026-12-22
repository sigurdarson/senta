//! The protocol between the daemon and its clients, defined once. See docs/decisions/0003 and 0022.
//!
//! Every message is JSON, tagged by a `type` field. TypeScript types for clients are generated from
//! these definitions by [`typescript`] and are never written by hand.

use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::{Config, TS};

/// Raised whenever a message changes in a way an older client or daemon cannot read.
pub const PROTOCOL_VERSION: u32 = 1;

/// The secret a client presents to prove it may talk to this daemon.
///
/// Its `Debug` output is redacted so the value cannot reach a log by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Token(pub String);

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(redacted)")
    }
}

/// Where a running daemon listens, and the token to present. The daemon writes it as one line to the
/// standard output of whoever started it, and keeps it in a connection file in its data folder that
/// only its owner can read. Starting the daemon again while one runs prints the running one's line,
/// so a client always finds the daemon the same way. See docs/decisions/0041.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DaemonReady {
    pub port: u16,
    pub token: Token,
}

/// Messages a client sends to the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientMessage {
    /// The first message on every connection.
    Hello { token: Token, protocol_version: u32 },
    /// Asks the daemon to stop everything it runs and exit. Only accepted after a welcome.
    Stop,
    /// Makes a new copy of `project` at `base` and starts `agent` in it. Answered by
    /// `sessionStarted`, or by `failed` with the same `request`.
    StartSession {
        request: u32,
        project: String,
        base: String,
        agent: String,
    },
    /// Sends a prompt to a session's agent. Its transcript arrives as `transcript` messages, and
    /// `turnEnded` says when the turn is over. A session runs one turn at a time.
    Prompt {
        request: u32,
        session: String,
        text: String,
    },
    /// Starts a session's agent if it is not running, as a prompt is about to need it. Answered only
    /// if that fails; `sessionChanged` says when it runs. See docs/decisions/0068.
    WakeAgent { request: u32, session: String },
    /// Answers something an agent asked permission for, with one of the options it offered, or with
    /// none, which refuses it (decision 0069).
    Answer {
        request: u32,
        session: String,
        ask: String,
        option: Option<String>,
    },
    /// Asks the agent to end the session's current turn early.
    Cancel { request: u32, session: String },
    /// Stops the session's agent and removes its copy, with everything in it.
    Discard { request: u32, session: String },
    /// Runs the project in a session's copy, so it can be seen as it is now. Its progress arrives as
    /// `sessionChanged`, with the session's preview.
    StartPreview { request: u32, session: String },
    /// Stops a session's preview.
    StopPreview { request: u32, session: String },
    /// Asks what changed in a session's copy from one of its snapshots to another, file by file.
    /// Answered by `changes`, to this client only.
    Changes {
        request: u32,
        session: String,
        from: String,
        to: String,
    },
    /// Opens a terminal in a session's copy, `cols` by `rows` characters (decision 0052). Answered
    /// by `terminalOpened`, to every client.
    OpenTerminal {
        request: u32,
        session: String,
        cols: u16,
        rows: u16,
    },
    /// What was typed into a terminal.
    TerminalInput { terminal: String, data: String },
    /// A terminal's new size, as its window changed.
    ResizeTerminal {
        terminal: String,
        cols: u16,
        rows: u16,
    },
    /// Asks for what a terminal printed recently, to show it from where it is now. Answered by
    /// `terminalAttached`, to this client only.
    AttachTerminal { request: u32, terminal: String },
    /// Closes a terminal, stopping what runs in it.
    CloseTerminal { request: u32, terminal: String },
    /// Marks one of a session's snapshots as a point worth keeping, under `name`, or renames it.
    /// Without a snapshot, the copy as it is now is snapshotted and kept. Answered by
    /// `sessionChanged`.
    Keep {
        request: u32,
        session: String,
        snapshot: Option<String>,
        name: String,
    },
    /// Promotes a kept point: its files become one commit on a new branch in the project, pushed,
    /// with a pull request titled `title` (decision 0054). Answered by `sessionChanged` once the
    /// pull request is open, or by `failed`.
    Promote {
        request: u32,
        session: String,
        snapshot: String,
        title: String,
        body: String,
    },
    /// Takes the mark off a kept point. The snapshot itself stays.
    Unkeep {
        request: u32,
        session: String,
        snapshot: String,
    },
    /// Asks for a session's transcript so far, redacted. Answered by `history`.
    History { request: u32, session: String },
    /// Starts a new session from one of a session's snapshots: a new copy holding that snapshot's
    /// files, with a new agent. The original is untouched. Answered by `sessionStarted`.
    Fork {
        request: u32,
        session: String,
        snapshot: String,
    },
    /// Puts a session's copy back as it was at one of its snapshots. The present is snapshotted
    /// first, so this can be undone too. Refused while a turn runs.
    Restore {
        request: u32,
        session: String,
        snapshot: String,
    },
}

/// Messages the daemon sends to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DaemonMessage {
    /// The connection is accepted.
    Welcome {
        protocol_version: u32,
        daemon_version: String,
    },
    /// The connection is refused. The daemon closes it after sending this.
    Rejected { reason: RejectReason },
    /// Sent once after the welcome, so a client that connects later sees what is already running.
    State {
        agents: Vec<String>,
        sessions: Vec<Session>,
        terminals: Vec<TerminalInfo>,
    },
    /// A terminal opened. Sent to every client; `request` is the one that asked for it.
    TerminalOpened {
        request: u32,
        terminal: TerminalInfo,
    },
    /// What a terminal printed. Sent to every client. Not redacted, and never stored (decision
    /// 0052).
    TerminalOutput { terminal: String, data: String },
    /// What a terminal printed recently, so it can be shown from where it is now.
    TerminalAttached {
        request: u32,
        terminal: String,
        data: String,
    },
    /// A terminal closed: asked to, or its shell exited. Sent to every client.
    TerminalClosed { terminal: String, session: String },
    /// A request could not be carried out. Sent only to the client that made it.
    Failed { request: u32, reason: String },
    /// A session started. Sent to every client; `request` is the one that asked for it.
    SessionStarted { request: u32, session: Session },
    /// One more entry in a session's transcript, already redacted (decision 0045). Sent to every
    /// client. `index` is its place in the transcript, counting from zero, so a client that also
    /// asked for the history can tell which entries it already has.
    Transcript {
        session: String,
        index: u32,
        entry: TranscriptEntry,
    },
    /// A session's transcript so far, already redacted. The entry at position `i` has index `i`.
    History {
        request: u32,
        session: String,
        entries: Vec<TranscriptEntry>,
    },
    /// A session's turn is over. Sent to every client.
    TurnEnded {
        session: String,
        outcome: TurnOutcome,
    },
    /// A session is gone: discarded, or its agent exited. Sent to every client.
    SessionEnded { session: String, reason: String },
    /// A session's agent started or stopped. Sent to every client.
    SessionChanged { session: Session },
    /// What changed between two of a session's snapshots, redacted (decision 0051).
    Changes {
        request: u32,
        session: String,
        from: String,
        to: String,
        files: Vec<FileChange>,
    },
    /// A session's copy was snapshotted. Sent to every client.
    Snapshot { session: String, snapshot: Snapshot },
    /// A session's copy was put back as it was at `snapshot`. Sent to every client.
    Restored { session: String, snapshot: String },
}

/// A terminal, in a session's copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    pub session: String,
}

/// A snapshot of a session's copy, taken after a turn or around a restore (decision 0044).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub label: String,
    /// The person's name for it, if they marked it as a point worth keeping (decision 0053).
    pub kept: Option<String>,
    /// Where it was promoted to, if it was (decision 0054).
    pub promoted: Option<Promoted>,
}

/// A kept point's promotion: its branch, pushed, and its pull request once one is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Promoted {
    pub branch: String,
    pub url: Option<String>,
}

/// A running agent session, in its own copy of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub agent: String,
    pub project: String,
    pub base: String,
    /// Whether a turn or a restore is running.
    pub busy: bool,
    /// Whether its agent is running. A session whose agent is not running, for example after the
    /// daemon restarted, starts it again with the next prompt.
    pub active: bool,
    /// The session it was forked from, if it was.
    pub forked_from: Option<String>,
    /// What it is about, in a few words: the agent's own title for it, or the start of its first
    /// prompt until the agent gives one. Redacted.
    pub title: Option<String>,
    /// Whether the project runs in its copy, to be seen (decision 0049).
    pub preview: Preview,
    /// What its agent waits for the person to allow or refuse, oldest first (decision 0069).
    pub asks: Vec<Ask>,
    /// The sub-agents its agent started, in the order they were announced (decision 0058).
    pub subagents: Vec<Subagent>,
    /// Its snapshots, oldest first. The first is the copy as the session started.
    pub snapshots: Vec<Snapshot>,
}

/// Something an agent may only do if the person allows it (decision 0069). All of it is redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub id: String,
    /// The sub-agent that asks, if it is not the session's own agent.
    pub subagent: Option<String>,
    /// What it wants to do, as the agent puts it, such as the command it wants to run.
    pub title: Option<String>,
    /// More the agent says about it, such as a plan to agree to.
    pub detail: Option<String>,
    /// The places it names that are outside the session's copy.
    pub outside: Vec<String>,
    /// The answers the agent offers, in its order.
    pub options: Vec<AskOption>,
}

/// One answer an agent offers to what it asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AskOption {
    pub id: String,
    /// The agent's own words for it.
    pub name: String,
    pub allows: bool,
    /// Whether the agent keeps to the answer from now on, rather than only this once.
    pub lasting: bool,
}

/// A sub-agent: a child session the session's agent started and runs, such as one it delegated part
/// of a task to (decision 0058).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Subagent {
    pub id: String,
    /// The sub-agent that started it, if a sub-agent did rather than the session's own agent.
    pub parent: Option<String>,
    /// What it is doing, in a few words, as its parent named it. Redacted.
    pub title: Option<String>,
    pub description: Option<String>,
    pub state: SubagentState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SubagentState {
    Working,
    Idle,
    /// Waiting for the person.
    Blocked,
    Unknown,
}

/// A session's preview: the project running in the session's copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Preview {
    Stopped,
    /// Preparing and starting the project, which can take minutes on a first install.
    Starting,
    /// Answering at `url`, which only this machine can reach.
    Running {
        url: String,
    },
    /// It could not start, or it stopped on its own.
    Failed {
        reason: String,
    },
}

/// One file's change between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    /// Where it was before, if it was renamed.
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    pub additions: u32,
    pub deletions: u32,
    /// Whether its content is not text, in which case it has no patch.
    pub binary: bool,
    /// The change as a unified diff, possibly cut short.
    pub patch: String,
    /// Whether the patch was cut short because the change is very large.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// What happened in a session, as the person sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TranscriptEntry {
    /// The prompt a person sent.
    Prompt { text: String },
    /// Part of the agent's reply. Consecutive parts belong together.
    AgentText { text: String },
    /// Part of the agent's reasoning, where it shares it.
    AgentThought { text: String },
    /// The agent started using a tool.
    ToolCall {
        id: String,
        title: String,
        status: ToolStatus,
    },
    /// A tool call changed.
    ToolCallUpdate {
        id: String,
        title: Option<String>,
        status: Option<ToolStatus>,
    },
    /// A sub-agent was announced, or its title or description changed (decision 0058).
    Subagent {
        id: String,
        title: Option<String>,
        description: Option<String>,
    },
    /// Something a sub-agent did, as it would be recorded for the session's own agent.
    FromSubagent {
        subagent: String,
        entry: Box<TranscriptEntry>,
    },
    /// The agent asked for permission, and whether the daemon or the person allowed it (decisions
    /// 0042 and 0069).
    Permission {
        tool_call: String,
        title: Option<String>,
        allowed: bool,
    },
    /// A turn ended, with what it changed if it changed anything (decision 0063).
    TurnEnd { changes: Option<TurnChanges> },
}

/// What one turn changed: the snapshot before it, the one it took, and each file it touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnChanges {
    pub from: String,
    pub to: String,
    pub files: Vec<ChangedFile>,
}

/// One file a turn changed, without its patch, which is asked for when it is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    pub kind: ChangeKind,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

/// How a turn ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TurnOutcome {
    /// The agent finished.
    Completed,
    /// The turn was cancelled.
    Cancelled,
    /// The agent declined to continue.
    Refused,
    /// The agent hit a limit, such as its token budget.
    Limit,
    /// The turn could not finish, for example because the agent exited.
    Failed { reason: String },
}

/// Why the daemon refused a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RejectReason {
    InvalidToken,
    UnsupportedProtocolVersion { supported: u32 },
    ExpectedHello,
}

/// The TypeScript definitions for every protocol type, as one module.
#[must_use]
pub fn typescript() -> String {
    let cfg = Config::new();
    let declarations = [
        Token::decl(&cfg),
        DaemonReady::decl(&cfg),
        ClientMessage::decl(&cfg),
        DaemonMessage::decl(&cfg),
        RejectReason::decl(&cfg),
        Session::decl(&cfg),
        Snapshot::decl(&cfg),
        Preview::decl(&cfg),
        Ask::decl(&cfg),
        AskOption::decl(&cfg),
        Subagent::decl(&cfg),
        SubagentState::decl(&cfg),
        TerminalInfo::decl(&cfg),
        Promoted::decl(&cfg),
        FileChange::decl(&cfg),
        ChangeKind::decl(&cfg),
        TranscriptEntry::decl(&cfg),
        TurnChanges::decl(&cfg),
        ChangedFile::decl(&cfg),
        ToolStatus::decl(&cfg),
        TurnOutcome::decl(&cfg),
    ];
    let mut out = String::from(
        "// Generated from crates/protocol by `pnpm run generate`. Do not edit by hand.\n\n",
    );
    out.push_str("export const PROTOCOL_VERSION = ");
    out.push_str(&PROTOCOL_VERSION.to_string());
    out.push_str(
        ";
",
    );
    for declaration in declarations {
        out.push_str("\nexport ");
        out.push_str(&declaration);
        out.push('\n');
    }
    out
}
