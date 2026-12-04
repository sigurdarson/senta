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
- **It runs as its own CI step on every platform, with its own time limits (0026).** It started inside the full check, but on Windows it took 124 seconds, which brought the main check to 97 percent of its limit. In its own step, the main check stays well inside its limit and the exit test gets a limit set from its own measurements. The push hook runs it only when the code or fixtures it covers changed. CI runs it on every pull request.

## Alternatives rejected

- **Raising the main check's Windows limit.** Simpler, but every Windows run would stay slow, and the exit test would run on every local push.
- **Fewer cycles on Windows.** That would fit the old limit, but it would test Windows less than the other platforms, which loosens a check.
- **Many more cycles per run.** Each run on each platform repeats the cycles, so three per fixture on every change adds up to many over time. Ten or twenty per run, as in finding 0029, would push Windows close to its budget.

## Revisit when

The exit test makes the push hook noticeably slow, a CI stage approaches its budget, or a real project needs a longer install or start than the limits allow.
