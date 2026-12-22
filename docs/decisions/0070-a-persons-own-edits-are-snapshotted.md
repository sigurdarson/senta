# 0070 A person's own edits are snapshotted

Status: accepted, 2026-12-22. Completes 0044.

## Context

A copy was snapshotted only as a session started and after each agent turn (0044). When a person edited files in the copy between turns, in their own editor or through a terminal, the next snapshot was the one after the agent's next turn. Their edits were shown in the chat as the agent's work (0063), and if the agent overwrote them, they were gone. The development plan promises that a person can always get back what they made.

## Decision

- **The copy is snapshotted before each prompt is sent,** if anything changed since the last snapshot. The turn's own changes start from there, so the chat shows only what the turn did, and what the person wrote can be compared, kept, restored or forked from like any other point.
- **The snapshot is labelled by when it was taken, "before turn N", not by who made the change.** A command in a terminal, a development server or a sub-agent still working can write files too, and the daemon cannot tell them apart.
- **The agent is told with that prompt that files changed,** as it is after a restore, since its memory of them may be wrong. An agent that has had no turn yet has nothing to be corrected.
- **The prompt waits for the snapshot,** so the agent cannot write before it is taken. Stopping the turn in that moment ends it without sending the prompt, as while an agent starts. In a copy of this repository on a Mac the wait is about 50 ms when nothing changed and 80 ms when something did.
- **If the snapshot fails, the turn goes on** and the failure is logged, as for the snapshot after a turn.

## Alternatives rejected

- **A snapshot at every save.** It needs every copy watched, by a new dependency that behaves differently on each system or by reading all files again and again. It would also fill the history with half-finished states. The danger is the agent overwriting an edit, which only a turn can do.
- **Snapshotting while the agent is already working.** No wait, but whatever the agent wrote first would be recorded as the person's.

## Limits

Edits made while a turn runs are still part of that turn's snapshot.

## Revisit when

Senta has its own way to edit files or adjust the interface by hand, where each save is known; or the wait before a prompt is noticeable in a large project.
