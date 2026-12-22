# 0059 Snapshots outlive their project

Status: accepted, 2026-12-17. Changes part of 0044.

## Context

0044 let each session's snapshot repository borrow the project's objects through git's alternates, so unchanged files were never stored twice. A person deleted a project by accident, and every session made from it broke: its changes could not be shown and its snapshots could not be restored, with nothing but git's own errors to say why. A session's work should not depend on the folder it was made from staying where it was.

## Decision

- **A snapshot history keeps its own objects.** It still starts from the project's, so making the first snapshot stays cheap, then packs every object that snapshot uses and stops borrowing. Later snapshots store only what changed, as before.
- **Histories made before this move over once,** when the daemon loads them, while their project is still there.
- **When a project is gone, senta says so:** "The project this session was made from is no longer at …". That covers reading a history that still borrows from it, promoting, and forking. The session's snapshots are still listed.

Measured on the first snapshot of two projects: packing took 77 ms and grew the history from 120 KB to 448 KB for senta (214 tracked files), and took 102 ms and grew it from 180 KB to 2.6 MB for formbear (780 files). The cost is about one compressed copy of the project's tracked files per session.

## Alternatives rejected

- **Keep borrowing, and only explain the failure.** Cheapest on disk, but a deleted or moved project still destroys every session's history.
- **Copy the project's whole object store.** Self-contained too, but stores all of the project's history for every session, when snapshots need only its files at one commit.

## Revisit when

Sessions on very large projects make the per-session copy too costly, which sharing one object store between sessions of the same project would address. The copies themselves are still worktrees of the project, so a session's own git commands still break when the project goes; making copies independent is a separate, larger decision.
