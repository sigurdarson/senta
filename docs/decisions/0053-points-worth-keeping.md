# 0053 Points worth keeping

Status: accepted, 2026-12-05

## Context

The plan's principle: work is saved continuously without ceremony, a person marks a point worth keeping, and only promotion produces a pull request; branching and merging vocabulary stays out of the interface. Every session is already snapshotted at each turn (0044). Phase 4 asks for marking a point as kept, and next for promoting a variation.

## Decision

- **A kept point is one of a session's snapshots, with the person's name for it.** It says what made it worth keeping, in their words, such as "header looks right". Snapshots are still taken without ceremony; keeping only marks one.
- **The copy as it is now can be kept directly.** It is snapshotted first, unless nothing changed since the latest snapshot, in which case that one is kept. Keeping now is refused while a turn runs, since the copy is changing.
- **A kept point can be renamed or unmarked,** and the snapshot stays either way. Names are trimmed, cannot be empty, and are at most a hundred characters.
- **Kept points are recorded in the daemon's store,** with their session, so they survive restarts, and go when the session is discarded.
- **Promotion starts from a kept point,** which comes in the next step. No branch is made by keeping.

## Alternatives rejected

- **Keeping as a commit or branch in the project.** It would put version-control vocabulary in front of the person, which the plan keeps out.
- **Keeping only the latest state.** It would make an earlier good point unreachable once the agent moved on.
- **Names stored in the snapshot repository.** Possible as refs, but the store already holds everything else about sessions, and its records are removed with the session.

## Revisit when

Promotion needs more than a snapshot and a name, or people want to keep points across sessions, such as one combining parts of several.
