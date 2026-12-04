# 0047 Forks are new sessions from a snapshot

Status: accepted, 2026-12-04

## Context

Phase 3 asks that work can be forked from any snapshot, so a person can try another direction from a point that went well without losing the original. Forking in the Agent Client Protocol is still a draft (0040), and snapshots live in each copy's own repository (0044).

## Decision

- **A fork is a new session.** It gets a new copy of the same project, made at the same commit as the original's copy, not at a branch that may have moved since. That copy is filled with the files of the chosen snapshot.
- **The fork's history starts at the fork.** Its snapshots are the copy as made and the files it was forked with. The objects those need are copied into the fork's own snapshot repository, so the fork keeps working after the original is discarded. The original's earlier history is not carried over.
- **The fork's agent starts a new conversation,** of the same kind of agent, and is told with its first prompt that its files hold work forked from another session. The transcript of the fork starts empty.
- **The original is never changed by a fork,** and a session records which session it was forked from, so the interface can show the relationship.

## Alternatives rejected

- **The protocol's own fork.** It would carry the agent's conversation over, but it is a draft and few agents support it. It can be added on top when it is stable, for agents that offer it.
- **Sharing the original's snapshot repository.** Nothing would be copied, but discarding the original would break the fork.
- **Copying the original's transcript into the fork.** Snapshots are not tied to places in a transcript yet, so it is not known which part belongs before the fork point.

## Revisit when

Forking in the protocol becomes stable, or snapshots are tied to transcript positions so a fork can carry the conversation up to its point.
