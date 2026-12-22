# 0058 Sub-agents

Status: accepted, 2026-12-17

## Context

Agents now hand parts of their work to sub-agents of their own, and the window should show that work for what it is: who is doing what, whether each is still working, and what each said. Without anything from the client, Claude's adapter folds its sub-agents' work into its own reports, marked only by a field of its own making, so their streamed words, tool calls and permissions arrive mixed into the session's. The Agent Client Protocol now lets a client offer sub-agents: an agent that takes the offer announces each one on the session that started it, and reports its work on a session of its own over the same connection. A sub-agent can start sub-agents too.

## Decision

- **The daemon offers sub-agents** when it starts an agent, and keeps the ones announced in the session it shows clients: each with the sub-agent that started it, if any, its title and description as the agent gives them, and whether it is working, idle, waiting on the person, or unknown.
- **A sub-agent's work is recorded in the session's one transcript, marked as its own.** Every report on a sub-agent's session, and every permission it asks for, is recorded wrapped with the sub-agent it came from. One transcript keeps one order, one numbering and one file, and a client draws each agent's conversation from it.
- **Each agent streams on a lane of its own.** Streamed text and thought are held per agent, so two agents speaking at once are never joined, and a secret split across parts is still redacted while another agent speaks in between. Every lane ends when the turn does. Titles and descriptions are redacted like the rest.
- **Announcements are recorded too,** so sub-agents come back with the session after a restart, as idle, since no agent is running then. When a session's agent stops, its sub-agents are shown idle.
- **Reports that come before an announcement are the session's own.** The daemon routes only by the sub-agents it has been told about.

## Alternatives rejected

- **Reading the adapter's own marking of sub-agent work.** It is one adapter's private field, would differ for every agent, and gives no titles or states.
- **A transcript per sub-agent.** Their work interleaves with the session's, and separate files would need their own ordering, numbering and cleanup for nothing a client cannot draw from one.
- **Showing sub-agents as sessions in the list.** They have no copy, snapshots or preview of their own; they belong under the session that started them.

## Revisit when

Agents let the person prompt or stop a sub-agent directly, or sub-agents get copies of their own.
