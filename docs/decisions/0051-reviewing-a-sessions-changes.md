# 0051 Reviewing a session's changes

Status: accepted, 2026-12-05

## Context

Phase 4 asks for review of changes: seeing what an agent did before keeping it. Every session's copy is snapshotted at its start and after each turn that changed it, in a repository of its own (0044).

## Decision

- **Changes are shown between two of a session's snapshots,** from its start to its latest by default, or between any two the person picks. Each changed file is listed with how it changed (added, modified, deleted or renamed), its added and removed lines, and its patch. Binary files are named but have no patch.
- **The daemon computes them from the snapshot repository,** so they show exactly what was snapshotted: files the project ignores are never part of them. Only snapshots of that session are accepted.
- **A very large change is cut short** after a fixed number of lines per file, and says so, so a generated file cannot flood the interface.
- **Changes are redacted like the session's transcript** (0045). An agent can write a secret into a file; what is shown never carries it, although the file itself does.
- **Changes are answered to the client that asked,** not sent to every client, since each person looks at their own range.

## Alternatives rejected

- **Changes against the project's own branch.** It would include whatever moved on that branch since the session started, which the agent did not do.
- **Not redacting changes.** They are shown rather than stored, but the interface would then be the one place a secret could appear.
- **A diff library in the daemon.** Git already computes exactly these changes from the snapshots, with rename detection.

## Revisit when

People need to comment on changes or accept them file by file, or review a person's own edits once those are snapshotted.
