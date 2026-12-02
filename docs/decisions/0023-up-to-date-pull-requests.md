# 0023 Up-to-date pull requests instead of a run after merging

Status: accepted, 2026-12-01

## Context

Decision 0021 ran CI on every platform for pull requests into `main` and again after each push to `main`. Twice in a row the run after merging failed because GitHub never assigned a macOS machine. The job was cancelled after waiting 15 minutes, with GitHub reporting limited capacity for macOS arm64 runners. Linux and Windows passed both times, and macOS passed on every pull request. The code was fine, but `main` showed a failure.

## Decision

Pull requests into `main` must be up to date with `main` before they can merge. Their checks then run on exactly the code that lands, so the run after merging repeated work already done, and it is removed.

## Jobs that never started

GitHub sometimes cancels a macOS job after it waits 15 minutes without being assigned a machine. This happened three times in one day, and it blocks the pull request from merging. A job cancelled before it started has no result. Re-running it is not retrying a failing check, because nothing ran and there is nothing to override. Such jobs may be re-run. A job that started and then failed, or ran out of time, may never be re-run to make it pass. It is investigated as a bug.

## Alternatives rejected

- **Switching to an older macOS image.** A guess with no evidence of more capacity, and it would test an older system.
- **Leaving it.** `main` would keep showing failures that say nothing about the code.
- **Re-running cancelled jobs after merging.** The run after merging was repeated work, so removing it was simpler than re-running it.

## Revisit when

Pull requests regularly wait on macOS capacity before they can merge, or updating branches before merging becomes a burden. Something else may also need to run on `main` itself, such as releases.
