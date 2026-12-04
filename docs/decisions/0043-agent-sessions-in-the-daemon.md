# 0043 Agent sessions in the daemon

Status: accepted, 2026-12-04. Transcripts are now kept, redacted, as 0045 describes.

## Context

Phase 3 runs agents inside variations through the Agent Client Protocol (0040), with permission requests answered by the daemon (0042). The daemon outlives the interface (0041), so it must own each session and let any client that connects see it. Transcripts may hold environment values an agent read, and those must never be written down unredacted.

## Decision

- **A session is an agent in its own copy.** Starting a session makes a new copy of a project at a base and starts the agent there, with the copy as its only working folder. The session is known by its copy's identifier. Discarding a session stops its agent and removes its copy. A development server for the same copy is a separate step, as in Phase 2.
- **Every client sees every session.** A client is sent the current sessions once it is welcomed, then every event as it happens: sessions starting and ending, transcript entries, and turns ending. Only failures go to the client whose request failed. A client that falls too far behind is disconnected, and gets the current state again when it reconnects, rather than carrying on with gaps.
- **Transcript entries are our own protocol types,** made from what the agent reports. The interface never depends on the agent protocol's own types.
- **Transcripts are not stored yet.** They are streamed to connected clients only, until redaction exists. Storing them comes with redaction, in the same part.
- **A running turn keeps the daemon from stopping when idle.** A session waiting for a prompt does not, so a daemon nobody uses still stops after the idle period. Stopping stops every agent, and its copy stays recorded for the next start (0041).
- **One turn at a time per session.** A prompt sent while a turn runs is refused.
- **Which agents can be started is the daemon's list,** with Claude through its makers' adapter by default. A command-line option adds or replaces an agent; tests use it for the fake agent.

## Alternatives rejected

- **Sessions in an existing variation's copy, started separately.** More flexible, but two steps for the common case, and a copy could gain a second agent writing to the same files.
- **Sending transcript entries only to the client that started the session.** A second window, or the same window after a restart, would see nothing until the next turn.
- **Idle sessions keep the daemon running.** A person who closes the app with a session open would leave an agent running indefinitely.

## Revisit when

Sessions resume after the daemon restarts, which changes what stopping an idle daemon costs; or several clients need to coordinate on one session.
