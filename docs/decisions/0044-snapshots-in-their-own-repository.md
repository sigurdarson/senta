# 0044 Snapshots in a repository of their own

Status: accepted, 2026-12-04. Where snapshots keep their objects is changed by 0059. A person's own edits are snapshotted since 0070.

## Context

Phase 3 must let any agent turn be undone. Agents write to disk directly (0040), so the daemon snapshots each copy itself. Each copy is a git worktree of the person's project (0033), so an ordinary commit in the copy would land in the project's own repository.

## Decision

- **Each copy's snapshots are commits in a separate repository** in the daemon's data folder, whose working tree is the copy. It borrows the project's objects through git's alternates, so unchanged files are never stored twice. Nothing in the project's repository changes: no ref, commit or object.
- **A snapshot is taken when a session starts, and after every turn that changed the copy,** including turns that were cancelled or failed. A turn that changed nothing makes none. Snapshots after a person's own edits come with those edits in Phase 4.
- **Restoring puts the copy back as it was at any snapshot.** The present is snapshotted first, and the restored state is recorded as a new snapshot, so history stays linear and every restore can be undone. A restore is refused while a turn runs. The agent is told with its next prompt that its files were restored, since its memory of them may be wrong.
- **A snapshot holds what git would track in the copy.** Files the project ignores, which include dependencies and the environment files copied in (0036), are never snapshotted and are left alone by a restore, so no environment value is written into a snapshot.
- **Only git plumbing is used, with no content conversion,** so the person's hooks and signing settings never run on a snapshot, and no line-ending or filter setting, the person's or the project's, changes a file on its way in or out. A restore gives back exactly the bytes that were there.
- **Snapshots live and die with their copy.** Discarding a session removes them; recovery removes those of copies that are gone.

## Alternatives rejected

- **Private refs in the project's repository.** Simplest, but snapshots would show in the project's history views and stay there until cleaned up.
- **Unreferenced commits in the copy, tracked by the daemon.** Invisible, but git may collect them as garbage, and undo history would be lost.
- **Copying files aside.** No git needed, but every snapshot duplicates the copy, and git already solves storing many similar trees.

## Revisit when

The first snapshot of a very large project is too slow, which reusing the copy's own index would address; or snapshots need to be shared or synced, for example in Phase 9.
