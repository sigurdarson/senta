# 0046 Sessions outlive their agents

Status: accepted, 2026-12-04

## Context

The daemon stops itself when idle, when asked, or when the machine restarts (0041), and an agent can exit on its own. Until now a session ended with its agent, so either event lost it, although its copy, snapshots and transcript were all kept. Phase 3 asks that sessions can be resumed.

## Decision

- **A session is recorded in the daemon's store with its copy,** and removed with it. When the daemon starts, every recorded session comes back, with its snapshots and transcript, and with its agent not running.
- **A session's agent starts when the session needs it.** The next prompt to a session whose agent is not running starts the agent first. An agent that exits on its own leaves the session in the same state, rather than ending it.
- **The agent's own conversation is brought back where the agent allows.** The daemon keeps the agent's session id. It resumes that session if the agent can resume, which does not replay it. Otherwise it loads the session if the agent can load, and drops the replay, since the transcript already holds it. Otherwise it opens a new session and tells the agent, with the prompt, that its earlier conversation could not be restored.
- **The transcript carries on where it ended,** so entries keep their places across restarts.
- **Clients are told when a session's agent starts or stops.**

## Alternatives rejected

- **Start every recorded session's agent when the daemon starts.** Simpler for clients, but it would start agents nobody is using, and the idle stop would then be pointless.
- **Replay the transcript to an agent that cannot resume.** It would give the agent its context back, but it means sending possibly long, redacted text the agent did not write, in a form no agent expects. A short note and the files themselves are clearer.

## Revisit when

Agents commonly support neither resume nor load, which would make the note the usual case; or several clients need to see an agent starting before the first prompt.
