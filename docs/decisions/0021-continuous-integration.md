# 0021 Continuous integration

Status: accepted, 2026-12-01. The run after each push to `main` is replaced by 0023.

## Context

The plan asks for CI on macOS, Windows, and Linux from the first commit, with two speeds: quick feedback on a change, and everything on every platform before anything reaches `main`. The repository is public, so CI also runs code from outside contributors.

## Decision

- CI runs the same full check as the local push hook. There is one definition of "passing".
- **Two speeds by target.** Pull requests into a feature branch run on Linux only, for quick feedback while the work is in progress. Pull requests into `main`, and every push to `main`, run on all three platforms. Nothing reaches `main` without passing everywhere.
- A separate check runs the pull request title and branch name through the same module the local hooks use. It runs again when the title is edited, because the title becomes the commit on `main`.
- One summary check, "CI ok", passes only when every platform passed. It and the conventions check are required before merging into `main`, so adding a platform later does not mean changing the repository rules.
- Runner images and actions are pinned exactly: images by version, and actions by commit, not by tag. Only GitHub's own actions are used. pnpm, Node, and Rust come from the versions pinned in the repository.
- Workflows can only read the repository, and checkout does not keep credentials. Pull requests run in the unprivileged pull request context.
- Every job has a time limit. Raising a limit needs approval, like any other budget.

## Alternatives rejected

- **Selecting only the checks a change can affect.** This is the intended form of the quick speed, but the whole check runs in seconds today. It becomes worth building when the measured cost of running everything is large enough to matter.
- **Caching build output.** Compiled Rust and bundled apps are not cached. Compiling is part of what the check verifies, and its time is steady.

Downloads were not cached at first. That changed once a measurement justified it: one macOS job exceeded its budget because installing dependencies took 125 seconds instead of the usual 1 to 9. Downloads, meaning the pnpm store with the pinned Node runtime, the Cargo registry, and Electron's binary, are now cached per platform and keyed on the lockfiles.

- **Setup actions from third parties for pnpm, Node, or Rust.** They are convenient, but each one is a dependency that runs with access to the build. The tools the repository already pins do the same work.
- **Running every platform on every pull request, including into feature branches.** It would make feedback on work in progress slower, while the pull request into `main` covers all platforms anyway.

## Revisit when

A CI stage approaches its time budget, at which point selecting affected checks and caching come in, each proven with measurements. Revisit also if a platform needs checks the others do not.
