# 0033 The daemon's state and the copies it owns

Status: accepted, 2026-12-03

## Context

Phase 2 makes the daemon create and run isolated copies of a project. Decision 0011 says local state lives in an embedded database, and AGENTS.md says every worktree and temporary resource has an owner and a cleanup path. The daemon can crash or be killed at any moment, including half-way through creating or removing a copy. Finding 0029 showed that git worktree copies are fast and clean, and that Windows needs long paths turned on.

## Decision

- **State lives in SQLite, through rusqlite with SQLite built in.** It is the most proven embedded database, with crash-safe transactions. It is easy to inspect with standard tools, and it suits what later phases store: sessions, transcripts, and snapshots. Building it in means nothing has to be installed. The library wraps SQLite's C code, and the daemon's own code stays free of unsafe code. The schema carries a version number, and each migration runs once, in order, inside a transaction. A database newer than the daemon understands is refused, never misread.
- **The daemon keeps its data in one folder of its own.** It defaults to the platform's per-user app-data folder, which only the platform module decides. A folder can be passed on the command line, and every test uses a temporary one, so tests never touch a person's real data.
- **Copies are git worktrees in the daemon's folder,** made with long paths allowed. Every git command clears the variables git uses to locate a repository. Git sets these for hooks, and when the push hook ran the first version of this code's tests, they leaked in. The tests then rewrote this repository's own config. A test now runs the copy tests with a decoy repository in those variables and checks that the decoy is untouched. Each copy is recorded before it is made and before it is removed. A crash at any point therefore leaves a record that says what to finish or undo.
- **Recovery runs at every start, before the daemon serves anyone.** It does four things:
  - It removes copies whose creation or removal was interrupted.
  - It forgets records whose copy has vanished.
  - It deletes any folder in the copies folder that no record owns.
  - It tells git to forget worktrees whose folders are gone.
- **The code lives in a library crate,** separate from the daemon program, so the copy lifecycle can be built and tested before any client can ask for a copy.

## Alternatives rejected

- **redb.** It is a crash-safe key-value store in pure Rust, with no C code. But it has no queries, it is a younger project, and its current version was released a day before this decision.
- **A JSON state file written atomically.** No dependency, and enough for Phase 2's few records. But decision 0011 would have to be reversed now, with a migration later when Phase 3 needs more.
- **Copies inside the user's repository folder.** Easy to find, but they would clutter the person's project. Cleanup would also have to tell the tool's folders apart from the person's own.

## Revisit when

State outgrows a single local database, as rooms in Phase 8 may require, or recovery meets a leftover it cannot safely remove.
