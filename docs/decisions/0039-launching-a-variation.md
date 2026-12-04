# 0039 Launching a variation, and Phase 2's exit test

Status: accepted, 2026-12-04

## Context

Phase 2's goal is that one action takes a fixture project from nothing to a running variation. Its exit criterion is that every fixture starts, stops, and restarts cleanly many times in a row, with no leftover processes, ports, or files, on all three platforms. The earlier parts built each step on its own: copies (0033), process supervision (0034), the recipe (0035), environment values (0036), addresses (0037), and resources (0038).

## Decision

- **One call launches a variation.** It makes the copy, copies the environment files, reads the recipe, installs, starts the first service on a free port, and waits until it answers on the variation's own address. It records how long each step took. If any step fails, everything made so far is removed again, so a failed launch leaves nothing.
- **One call tears it down.** It stops the whole process tree, including helpers found by their marker, then removes the copy.
- **Output from installs and servers is discarded for now.** Development servers can print environment values, so their output must be redacted before it is shown or stored. That comes with transcripts in Phase 3.
- **The exit test runs on this repository's own fixtures,** in copies made from its current commit. Each fixture is launched and torn down three times in a row. After every cycle, the test checks four things:
  - No process survived.
  - The port is free again.
  - The copy's folder is gone.
  - Neither git nor the daemon's state still records the copy or its processes.
- **It runs with the other Rust tests** in the full check, so it runs in the push hook and in CI on every platform. Measured on a developer Mac, the six cycles take about 20 seconds, which fits the CI stage budget without raising it.

## Alternatives rejected

- **A separate CI step for the exit test.** It would keep the push hook faster, but it needs a new budget, and it would not run before a push.
- **Many more cycles per run.** Each run on each platform repeats the cycles, so three per fixture on every change adds up to many over time. Ten or twenty per run, as in finding 0029, would push Windows close to its budget.

## Revisit when

The exit test makes the push hook noticeably slow, a CI stage approaches its budget, or a real project needs a longer install or start than the limits allow.
