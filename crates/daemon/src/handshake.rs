//! Decides how to answer the first message on a connection.

use protocol::{ClientMessage, DaemonMessage, PROTOCOL_VERSION, RejectReason, Token};

use crate::token;

/// The answer to a connection's first message. Anything but a welcome closes the connection.
pub fn respond(first_message: &str, expected: &Token) -> DaemonMessage {
    let Ok(ClientMessage::Hello {
        token: presented,
        protocol_version,
    }) = serde_json::from_str::<ClientMessage>(first_message)
    else {
        return reject(RejectReason::ExpectedHello);
    };
    if !token::matches(expected, &presented) {
        return reject(RejectReason::InvalidToken);
    }
    if protocol_version != PROTOCOL_VERSION {
        return reject(RejectReason::UnsupportedProtocolVersion {
            supported: PROTOCOL_VERSION,
        });
    }
    DaemonMessage::Welcome {
        protocol_version: PROTOCOL_VERSION,
        daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

fn reject(reason: RejectReason) -> DaemonMessage {
    DaemonMessage::Rejected { reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(token: &str, version: u32) -> String {
        format!(r#"{{"type":"hello","token":"{token}","protocolVersion":{version}}}"#)
    }

    fn expected() -> Token {
        Token("right".into())
    }

    #[test]
    fn welcomes_the_right_token_and_version() {
        assert!(matches!(
            respond(&hello("right", PROTOCOL_VERSION), &expected()),
            DaemonMessage::Welcome {
                protocol_version: PROTOCOL_VERSION,
                ..
            }
        ));
    }

    #[test]
    fn rejects_a_wrong_token_before_looking_at_the_version() {
        assert_eq!(
            respond(&hello("wrong", PROTOCOL_VERSION + 1), &expected()),
            reject(RejectReason::InvalidToken)
        );
    }

    #[test]
    fn rejects_another_protocol_version() {
        assert_eq!(
            respond(&hello("right", PROTOCOL_VERSION + 1), &expected()),
            reject(RejectReason::UnsupportedProtocolVersion {
                supported: PROTOCOL_VERSION
            })
        );
    }

    #[test]
    fn rejects_anything_that_is_not_a_hello() {
        for message in [
            "",
            "not json",
            "{}",
            r#"{"type":"welcome"}"#,
            r#"{"type":"hello"}"#,
            r#"{"type":"stop"}"#,
        ] {
            assert_eq!(
                respond(message, &expected()),
                reject(RejectReason::ExpectedHello),
                "{message}"
            );
        }
    }
}
