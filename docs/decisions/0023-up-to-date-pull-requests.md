# 0023 Up-to-date pull requests instead of a run after merging

Status: accepted, 2026-12-01

## Context

Decision 0021 ran CI on every platform for pull requests into `main` and again after each push to `main`. Twice in a row the run after merging failed because GitHub never assigned a macOS machine. The job was cancelled after waiting 15 minutes, with GitHub reporting limited capacity for macOS arm64 runners. Linux and Windows passed both times, and macOS passed on every pull request. The code was fine, but `main` showed a failure.

## Decision

Pull requests into `main` must be up to date with `main` before they can merge. Their checks then run on exactly the code that lands, so the run after merging repeated work already done, and it is removed.

## Alternatives rejected

- **Switching to an older macOS image.** A guess with no evidence of more capacity, and it would test an older system.
- **Leaving it.** `main` would keep showing failures that say nothing about the code.
- **Re-running cancelled jobs.** It hides the problem, and AGENTS.md rules out retrying a check to make it pass.

## Revisit when

Pull requests regularly wait on macOS capacity before they can merge, or updating branches before merging becomes a burden. Something else may also need to run on `main` itself, such as releases.
