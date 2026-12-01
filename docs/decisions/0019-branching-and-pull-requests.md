# 0019 Branching and pull requests

Status: accepted, 2026-12-01

## Context

Most changes are made by agents, often several at once. Reviews must stay small, and `main` must read as a clean record of what changed and why. An early attempt at stacked pull requests, where each one was based on the branch of the one before, merged work into branches that had already been merged and deleted, so it never reached `main`.

## Decision

- Branch names start with the type of work: feature, fix, chore, docs, refactor, test, or ci. The purpose is readable at a glance in the branch list.
- A change that fits in one pull request goes straight from its branch into `main`.
- Larger work gets one feature branch. Its parts are separate pull requests into the feature branch, each small enough to review on its own. When the feature is complete and its checks pass, the feature branch merges into `main` as one change.
- Parts always target the feature branch, never each other. A part that depends on another waits until that part has merged into the feature branch. This keeps the review benefit of stacking without the failure above.
- Part branches are named after their feature with a suffix, not nested under it, because git cannot hold both a branch and a folder of branches with the same name.
- Merging is squash only. The pull request title and description become the commit, so titles are short and imperative and descriptions stay brief. Details belong in the pull request, which the commit links to.
- `main` is never pushed to directly or rewritten.

The conventions are written down in AGENTS.md and are enforced by checks on branch names, commit messages, and pull request titles, added with the hooks and CI in Phase 0.

## Alternatives rejected

- **Chained stacked pull requests.** The most granular reviews, but each merge must be retargeted by hand, and getting the order wrong silently loses work.
- **Conventional commit prefixes in titles.** They would allow generated changelogs, but the branch already carries the type and the history is easier to read without them.
- **Merge commits or rebase merges.** They keep every commit on a branch, including fixups, and make `main` harder to read. Squashing keeps one reviewed change per commit.

## Revisit when

Feature branches drift far from `main` and become painful to merge, or a stacking tool that GitHub supports natively makes chained pull requests safe.
