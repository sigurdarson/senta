# 0022 Protocol transport, format, and generated types

Status: accepted, 2026-12-01. How the daemon is started and found is replaced by 0041.

## Context

Decision 0003 says the protocol is defined once in the daemon and client types are generated from it, but it leaves the format, the transport, and the generator open. The clients are the Electron app, browser clients for guests, and later the same clients talking to a daemon on a remote machine (0004, 0005).

## Decision

- **Transport: WebSocket.** The Electron app, a guest's browser, and a remote daemon are all reached the same way. Browsers and Node have WebSocket built in, so clients need no extra package. The daemon listens on localhost unless told otherwise.
- **Access: a token.** The daemon creates a random token when it starts and shares it only with the process that started it. The first message on every connection must present the token and the protocol version, or the daemon refuses the connection and closes it. The token's debug output is redacted, so it cannot reach a log by accident.
- **Format: JSON.** Every message is an object tagged by a `type` field. It is readable in developer tools, logs, and tests. If terminal or transcript streams later prove too heavy, a binary path is added for those only, after measuring.
- **Types: generated with ts-rs.** The Rust message types derive their TypeScript definitions. A generator writes them into the protocol package, and a test fails if the committed file differs from what the Rust types produce. The generated file is excluded from formatting and linting, because its exact content is pinned by that test. It is still type-checked.
- **Server: tokio and tokio-tungstenite.** The standard async runtime, and a focused WebSocket library.
- **Versioning: one protocol version number,** raised whenever a change would break an older client or daemon. A mismatch is refused with a clear reason, not misread.

New dependencies, all pinned exactly:

- serde is the standard way to describe how Rust types become JSON.
- serde_json reads and writes that JSON.
- ts-rs generates the TypeScript.
- tokio and tokio-tungstenite run the server.
- futures-util provides the send and receive operations on a tokio-tungstenite connection.
- getrandom reads the operating system's secure random source for the token. Rust's standard library has none of its own.

## Alternatives rejected

- **A local socket or named pipe for the desktop app.** It is slightly tighter locally, but it means a second transport for browsers and remote daemons, and more code that differs by platform.
- **HTTP with server-sent events.** It splits requests and live streams into two channels.
- **MessagePack or Protocol Buffers.** Smaller messages, but not readable when debugging. Protocol Buffers would also make schema files, not the daemon's types, the source of truth, against 0003.
- **JSON Schema plus our own TypeScript emitter.** It could also validate messages at runtime, but it is more code to own for the same types.
- **typeshare.** It is a separate binary that reads Rust source, and it is less precise about how serde actually encodes messages.
- **specta.** Its current major version is still a pre-release.
- **axum.** A full HTTP framework is more than one WebSocket endpoint needs. Revisit when the local proxy (0007) needs an HTTP stack.

## Revisit when

Message volume makes JSON measurably too slow or too large, ts-rs stops supporting a serde encoding we need, or the local proxy brings in an HTTP stack that could also serve the WebSocket endpoint.
