//! The JSON on the wire is the contract with every client. These tests pin it.

use protocol::{
    Ask, AskOption, ChangeKind, ClientMessage, DaemonMessage, FileChange, PROTOCOL_VERSION,
    Preview, Promoted, RejectReason, Session, Snapshot, Token, ToolStatus, TranscriptEntry,
    TurnOutcome,
};
use serde_json::{Value, json};

fn round_trip<T>(message: &T, expected: &Value) -> Result<(), serde_json::Error>
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let encoded = serde_json::to_value(message)?;
    assert_eq!(&encoded, expected);
    let decoded: T = serde_json::from_value(encoded)?;
    assert_eq!(&decoded, message);
    Ok(())
}

#[test]
fn hello() -> Result<(), serde_json::Error> {
    round_trip(
        &ClientMessage::Hello {
            token: Token("secret".into()),
            protocol_version: PROTOCOL_VERSION,
        },
        &json!({ "type": "hello", "token": "secret", "protocolVersion": 1 }),
    )
}

#[test]
fn stop() -> Result<(), serde_json::Error> {
    round_trip(&ClientMessage::Stop, &json!({ "type": "stop" }))
}

#[test]
fn start_session() -> Result<(), serde_json::Error> {
    round_trip(
        &ClientMessage::StartSession {
            request: 7,
            project: "/p".into(),
            base: "main".into(),
            agent: "claude".into(),
        },
        &json!({ "type": "startSession", "request": 7, "project": "/p", "base": "main", "agent": "claude" }),
    )
}

#[test]
fn session_events() -> Result<(), serde_json::Error> {
    round_trip(
        &DaemonMessage::SessionStarted {
            request: 7,
            session: Session {
                id: "abc".into(),
                agent: "claude".into(),
                project: "/p".into(),
                base: "main".into(),
                busy: false,
                active: true,
                forked_from: None,
                title: Some("Fix the header".into()),
                asks: vec![Ask {
                    id: "0".into(),
                    subagent: None,
                    title: Some("npm test".into()),
                    detail: None,
                    outside: vec!["/elsewhere".into()],
                    options: vec![AskOption {
                        id: "once".into(),
                        name: "Allow".into(),
                        allows: true,
                        lasting: false,
                    }],
                }],
                subagents: vec![],
                preview: Preview::Running {
                    url: "http://abc.localhost:4000/".into(),
                },
                snapshots: vec![Snapshot {
                    id: "c0".into(),
                    label: "start".into(),
                    kept: Some("good".into()),
                    promoted: Some(Promoted {
                        branch: "me/good".into(),
                        url: None,
                    }),
                }],
            },
        },
        &json!({ "type": "sessionStarted", "request": 7, "session": {
            "id": "abc", "agent": "claude", "project": "/p", "base": "main", "busy": false, "active": true, "forkedFrom": null, "title": "Fix the header", "subagents": [],
            "asks": [{ "id": "0", "subagent": null, "title": "npm test", "detail": null, "outside": ["/elsewhere"],
                "options": [{ "id": "once", "name": "Allow", "allows": true, "lasting": false }] }],
            "preview": { "type": "running", "url": "http://abc.localhost:4000/" },
            "snapshots": [{ "id": "c0", "label": "start", "kept": "good", "promoted": { "branch": "me/good", "url": null } }] } }),
    )?;
    round_trip(
        &DaemonMessage::Transcript {
            session: "abc".into(),
            index: 3,
            entry: TranscriptEntry::ToolCall {
                id: "t1".into(),
                title: "Edit".into(),
                status: ToolStatus::InProgress,
            },
        },
        &json!({ "type": "transcript", "session": "abc", "index": 3, "entry": {
            "type": "toolCall", "id": "t1", "title": "Edit", "status": "inProgress" } }),
    )?;
    round_trip(
        &DaemonMessage::TurnEnded {
            session: "abc".into(),
            outcome: TurnOutcome::Failed {
                reason: "gone".into(),
            },
        },
        &json!({ "type": "turnEnded", "session": "abc", "outcome": { "type": "failed", "reason": "gone" } }),
    )
}

#[test]
fn changes() -> Result<(), serde_json::Error> {
    round_trip(
        &DaemonMessage::Changes {
            request: 4,
            session: "abc".into(),
            from: "c0".into(),
            to: "c1".into(),
            files: vec![FileChange {
                path: "b.txt".into(),
                old_path: Some("a.txt".into()),
                kind: ChangeKind::Renamed,
                additions: 1,
                deletions: 0,
                binary: false,
                patch: "+x".into(),
                truncated: false,
            }],
        },
        &json!({ "type": "changes", "request": 4, "session": "abc", "from": "c0", "to": "c1",
            "files": [{ "path": "b.txt", "oldPath": "a.txt", "kind": "renamed", "additions": 1,
            "deletions": 0, "binary": false, "patch": "+x", "truncated": false }] }),
    )
}

#[test]
fn subagent_entries_nest() -> Result<(), serde_json::Error> {
    round_trip(
        &TranscriptEntry::FromSubagent {
            subagent: "child".into(),
            entry: Box::new(TranscriptEntry::AgentText { text: "hi".into() }),
        },
        &json!({ "type": "fromSubagent", "subagent": "child",
            "entry": { "type": "agentText", "text": "hi" } }),
    )
}

#[test]
fn welcome() -> Result<(), serde_json::Error> {
    round_trip(
        &DaemonMessage::Welcome {
            protocol_version: 1,
            daemon_version: "0.0.0".into(),
        },
        &json!({ "type": "welcome", "protocolVersion": 1, "daemonVersion": "0.0.0" }),
    )
}

#[test]
fn rejected() -> Result<(), serde_json::Error> {
    round_trip(
        &DaemonMessage::Rejected {
            reason: RejectReason::UnsupportedProtocolVersion { supported: 1 },
        },
        &json!({ "type": "rejected", "reason": { "type": "unsupportedProtocolVersion", "supported": 1 } }),
    )?;
    round_trip(
        &DaemonMessage::Rejected {
            reason: RejectReason::InvalidToken,
        },
        &json!({ "type": "rejected", "reason": { "type": "invalidToken" } }),
    )
}

#[test]
fn unknown_message_types_are_refused() {
    let result = serde_json::from_value::<ClientMessage>(json!({ "type": "shutdown" }));
    assert!(result.is_err());
}

#[test]
fn token_never_appears_in_debug_output() {
    let message = ClientMessage::Hello {
        token: Token("very-secret-value".into()),
        protocol_version: 1,
    };
    let debug = format!("{message:?}");
    assert!(!debug.contains("very-secret-value"), "{debug}");
    assert!(debug.contains("redacted"), "{debug}");
}
