//! Agents, driven through the Agent Client Protocol (decisions 0040 and 0042).

pub mod link;
pub mod permission;

pub use agent_client_protocol_schema::v1 as acp;
pub use agent_client_protocol_schema::{MaybeUndefined, ProtocolVersion};
pub use link::{Incoming, Link, LinkError};
