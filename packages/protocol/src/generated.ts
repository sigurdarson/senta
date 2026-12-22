// Generated from crates/protocol by `pnpm run generate`. Do not edit by hand.

export const PROTOCOL_VERSION = 1;

export type Token = string;

export type DaemonReady = { port: number, token: Token, };

export type ClientMessage = { "type": "hello", token: Token, protocolVersion: number, } | { "type": "stop" } | { "type": "startSession", request: number, project: string, base: string, agent: string, } | { "type": "prompt", request: number, session: string, text: string, } | { "type": "wakeAgent", request: number, session: string, } | { "type": "answer", request: number, session: string, ask: string, option: string | null, } | { "type": "cancel", request: number, session: string, } | { "type": "discard", request: number, session: string, } | { "type": "startPreview", request: number, session: string, } | { "type": "stopPreview", request: number, session: string, } | { "type": "changes", request: number, session: string, from: string, to: string, } | { "type": "openTerminal", request: number, session: string, cols: number, rows: number, } | { "type": "terminalInput", terminal: string, data: string, } | { "type": "resizeTerminal", terminal: string, cols: number, rows: number, } | { "type": "attachTerminal", request: number, terminal: string, } | { "type": "closeTerminal", request: number, terminal: string, } | { "type": "keep", request: number, session: string, snapshot: string | null, name: string, } | { "type": "promote", request: number, session: string, snapshot: string, title: string, body: string, } | { "type": "unkeep", request: number, session: string, snapshot: string, } | { "type": "history", request: number, session: string, } | { "type": "fork", request: number, session: string, snapshot: string, } | { "type": "restore", request: number, session: string, snapshot: string, };

export type DaemonMessage = { "type": "welcome", protocolVersion: number, daemonVersion: string, } | { "type": "rejected", reason: RejectReason, } | { "type": "state", agents: Array<string>, sessions: Array<Session>, terminals: Array<TerminalInfo>, } | { "type": "terminalOpened", request: number, terminal: TerminalInfo, } | { "type": "terminalOutput", terminal: string, data: string, } | { "type": "terminalAttached", request: number, terminal: string, data: string, } | { "type": "terminalClosed", terminal: string, session: string, } | { "type": "failed", request: number, reason: string, } | { "type": "sessionStarted", request: number, session: Session, } | { "type": "transcript", session: string, index: number, entry: TranscriptEntry, } | { "type": "history", request: number, session: string, entries: Array<TranscriptEntry>, } | { "type": "turnEnded", session: string, outcome: TurnOutcome, } | { "type": "sessionEnded", session: string, reason: string, } | { "type": "sessionChanged", session: Session, } | { "type": "changes", request: number, session: string, from: string, to: string, files: Array<FileChange>, } | { "type": "snapshot", session: string, snapshot: Snapshot, } | { "type": "restored", session: string, snapshot: string, };

export type RejectReason = { "type": "invalidToken" } | { "type": "unsupportedProtocolVersion", supported: number, } | { "type": "expectedHello" };

export type Session = { id: string, agent: string, project: string, base: string, 
/**
 * Whether a turn or a restore is running.
 */
busy: boolean, 
/**
 * Whether its agent is running. A session whose agent is not running, for example after the
 * daemon restarted, starts it again with the next prompt.
 */
active: boolean, 
/**
 * The session it was forked from, if it was.
 */
forkedFrom: string | null, 
/**
 * What it is about, in a few words: the agent's own title for it, or the start of its first
 * prompt until the agent gives one. Redacted.
 */
title: string | null, 
/**
 * Whether the project runs in its copy, to be seen (decision 0049).
 */
preview: Preview, 
/**
 * What its agent waits for the person to allow or refuse, oldest first (decision 0069).
 */
asks: Array<Ask>, 
/**
 * The sub-agents its agent started, in the order they were announced (decision 0058).
 */
subagents: Array<Subagent>, 
/**
 * Its snapshots, oldest first. The first is the copy as the session started.
 */
snapshots: Array<Snapshot>, };

export type Snapshot = { id: string, label: string, 
/**
 * The person's name for it, if they marked it as a point worth keeping (decision 0053).
 */
kept: string | null, 
/**
 * Where it was promoted to, if it was (decision 0054).
 */
promoted: Promoted | null, };

export type Preview = { "type": "stopped" } | { "type": "starting" } | { "type": "running", url: string, } | { "type": "failed", reason: string, };

export type Ask = { id: string, 
/**
 * The sub-agent that asks, if it is not the session's own agent.
 */
subagent: string | null, 
/**
 * What it wants to do, as the agent puts it, such as the command it wants to run.
 */
title: string | null, 
/**
 * More the agent says about it, such as a plan to agree to.
 */
detail: string | null, 
/**
 * The places it names that are outside the session's copy.
 */
outside: Array<string>, 
/**
 * The answers the agent offers, in its order.
 */
options: Array<AskOption>, };

export type AskOption = { id: string, 
/**
 * The agent's own words for it.
 */
name: string, allows: boolean, 
/**
 * Whether the agent keeps to the answer from now on, rather than only this once.
 */
lasting: boolean, };

export type Subagent = { id: string, 
/**
 * The sub-agent that started it, if a sub-agent did rather than the session's own agent.
 */
parent: string | null, 
/**
 * What it is doing, in a few words, as its parent named it. Redacted.
 */
title: string | null, description: string | null, state: SubagentState, };

export type SubagentState = "working" | "idle" | "blocked" | "unknown";

export type TerminalInfo = { id: string, session: string, };

export type Promoted = { branch: string, url: string | null, };

export type FileChange = { path: string, 
/**
 * Where it was before, if it was renamed.
 */
oldPath: string | null, kind: ChangeKind, additions: number, deletions: number, 
/**
 * Whether its content is not text, in which case it has no patch.
 */
binary: boolean, 
/**
 * The change as a unified diff, possibly cut short.
 */
patch: string, 
/**
 * Whether the patch was cut short because the change is very large.
 */
truncated: boolean, };

export type ChangeKind = "added" | "modified" | "deleted" | "renamed";

export type TranscriptEntry = { "type": "prompt", text: string, } | { "type": "agentText", text: string, } | { "type": "agentThought", text: string, } | { "type": "toolCall", id: string, title: string, status: ToolStatus, } | { "type": "toolCallUpdate", id: string, title: string | null, status: ToolStatus | null, } | { "type": "subagent", id: string, title: string | null, description: string | null, } | { "type": "fromSubagent", subagent: string, entry: TranscriptEntry, } | { "type": "permission", toolCall: string, title: string | null, allowed: boolean, } | { "type": "turnEnd", changes: TurnChanges | null, };

export type TurnChanges = { from: string, to: string, files: Array<ChangedFile>, };

export type ChangedFile = { path: string, kind: ChangeKind, additions: number, deletions: number, };

export type ToolStatus = "pending" | "inProgress" | "completed" | "failed";

export type TurnOutcome = { "type": "completed" } | { "type": "cancelled" } | { "type": "refused" } | { "type": "limit" } | { "type": "failed", reason: string, };
