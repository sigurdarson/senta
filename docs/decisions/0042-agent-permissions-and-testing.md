# 0042 Agent permission requests and how agent sessions are tested

Status: accepted, 2026-12-04. The person is asked since 0069.

## Context

Agents that speak the Agent Client Protocol ask the client before running commands or editing files, and the client must answer (0040). The protocol says these requests are advisory: the agent carries out its own operations. Each variation is an isolated copy, and every agent turn is snapshotted and can be undone. Automated tests cannot run a real agent, because that would need an API key in CI, against the rule that secrets stay secret, and real agents are not deterministic.

## Decision

- **Requests that stay inside the variation's copy are allowed automatically.** Every turn can be undone, and the copy is isolated, so the cost of a wrong edit there is one undo. Parallel agents do not stall waiting for a person.
- **Requests that reach outside the copy, or that the agent marks as dangerous, go to the person** to allow or deny. Until the interface can show them, they are denied, never allowed by default.
- **Per-project rules about what may be changed, and by whom, come with Phase 6's declared limits.**
- **Automated tests use a fake agent.** It is a small test program in this repository that speaks the protocol and makes scripted, deterministic edits. On cue, it streams messages, asks for permission, runs slow turns, and ends early. Every automated test and the exit test use it, on every platform.
- **A real agent is checked by hand.** At the end of each part, Claude is run on a fixture on a developer's machine, and the result goes in the pull request.

## Alternatives rejected

- **Asking the person every time.** Safest, but agents running in parallel would stall, which defeats running several at once.
- **Allowing everything.** Fastest, but an agent could act outside its copy, and snapshots do not cover that.
- **Running a real agent in CI.** Most realistic, but it needs a secret in the CI of a public repository, costs money on every run, and is not deterministic, so its failures would be hard to tell from flakiness.

## Revisit when

People routinely allow or deny the same kinds of requests, which suggests rules, or a deterministic way to run a real agent in CI without a secret appears.
