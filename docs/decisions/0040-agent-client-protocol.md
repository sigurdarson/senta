# 0040 Agents through the Agent Client Protocol

Status: accepted, 2026-12-04. Amended 2026-12-04: the official message types, with our own link.

## Context

Decision 0009 says agents are brought, not built, and are driven through an adapter layer using an open agent protocol where one exists. One now exists and is widely used: the Agent Client Protocol. It is JSON-RPC over standard input and output. The tool acts as the client and starts the agent as a subprocess. Its first version is stable, its specification and official libraries are Apache 2.0, and about sixty agents speak it, including Claude, Codex, Gemini, Copilot, and OpenCode. Finding 0031 showed that processes an agent starts must be tracked.

## Decision

- **Every agent is driven through the Agent Client Protocol.** Adding an agent is mostly a launch command, not new code. An agent that does not speak it is out of scope until it does or an adapter exists.
- **The daemon uses the protocol's official message types, and its own link.** The types come from the official schema library, so they follow the specification as it changes. The link that carries them, JSON-RPC over the agent's standard input and output, is a few hundred lines of our own. The official library's connection layer brings about seventy crates and fifteen thousand lines, most of which would go unused, and the types alone bring about forty-five, mostly macros of the kind already in the tree. Experimental features, which include the second protocol version and forking sessions, are not used until they are stable. Agents start under the daemon's supervisor (0034), not through any library's process launching. Each agent session is a supervised process tree, so processes an agent starts are tracked and stopped with it.
- **The first agent tested end to end is Claude,** through the adapter its makers maintain. The tool runs the agent the person has installed and does not bundle it.
- **A session's working folder is the variation's copy.** The agent may only be pointed at that folder.
- **The copy on disk is the source of truth for what an agent changed.** The protocol's file operations are optional, and the main agents write to disk directly; the second version of the protocol removes those operations. So the daemon snapshots the copy itself at every agent turn and every human save, rather than relying on what the agent reports.
- **Forking a session is the daemon's own operation.** It is a new copy from a snapshot with a new session, because forking in the protocol is still a draft.

## Alternatives rejected

- **The official library, connection layer included.** Least code to write, but the largest dependency tree, and a connection layer we would not own or fully understand.
- **Our own message types as well.** No new crates, but every change to the specification would have to be tracked by hand.
- **Each agent's own interface,** such as a command-line streaming mode. It would mean one adapter per agent, which is the work the protocol removes.
- **Intercepting file changes through the protocol.** Agents bypass it, so snapshots would miss changes.

## Revisit when

The second version of the protocol becomes stable, forking or snapshots become part of the protocol, or an agent people want to use cannot be reached through it.
