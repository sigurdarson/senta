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
