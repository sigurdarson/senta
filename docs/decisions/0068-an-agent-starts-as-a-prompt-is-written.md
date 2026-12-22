# 0068 An agent starts as a prompt is written

Status: accepted, 2026-12-22. Extends 0046.

## Context

After the daemon restarts, or after an agent exits, a session's agent is not running and starts with the next prompt (0046). The person waits for that start before the agent begins to answer. The plan for this phase was to start the agent when its session is opened.

Claude's agent was measured on the author's Mac, three starts in an empty project without a prompt. It took 0.7 s until it could take a prompt, and 3.3 s the first time after it was installed. Idle, it and the program it runs hold about 320 MB. Opening five sessions to read them would hold 1.6 GB. Through the daemon, bringing back a session that had no conversation yet took 1.3 s.

## Decision

- **The interface asks for the agent at the first character of a prompt.** Writing one usually takes longer than the start does, so the wait is mostly hidden, and a session that is only read costs nothing. The person chose this over starting it when the session is opened.
- **One agent per session, however it is asked for.** A prompt that comes while the agent is starting waits for that agent. Without this the session would have two, one of them never stopped while the daemon runs.
- **A failed start is told at once,** while the prompt is still being written. Sending the prompt tries again.

## Alternatives rejected

- **Start it when the session is opened.** Also hides the start from a prompt that is pasted and sent at once, but every session looked at holds its memory until the agent stops.
- **Start it when the composer gets the focus.** Slightly earlier, but focus also comes from clicking around, which says little about whether a prompt follows.

## Revisit when

Agents start slower than a person writes, or hold little enough memory that starting early costs nothing.
