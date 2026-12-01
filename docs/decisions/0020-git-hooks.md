# 0020 Git hooks without a hook manager

Status: accepted, 2026-12-01

## Context

AGENTS.md requires the same checks in local hooks and in CI, and the git conventions in 0019 should hold without anyone having to remember them. Hooks have to work on every platform and for every contributor, without extra setup.

## Decision

- The hooks are short scripts committed to the repository. Installing dependencies points git at them, so a fresh clone has them active after one install.
- The rules live in one small TypeScript module with its own tests. The hooks call it, and CI will call the same module for pull request titles, so the rules cannot drift apart.
- Commit hooks only check the branch name and the commit message. They run on the Node version the repository pins, and add about a sixth of a second to each commit. The push hook runs the full check, the same one CI runs.
- Tests use the test runner built into Node. No test framework is added.

## Alternatives rejected

- **A hook manager such as lefthook or husky.** Convenient, but one more dependency to do what a configuration setting and three small scripts already do.
- **Running the full check on every commit.** Too slow to keep people from skipping it. Pushing is the point where work leaves the machine.
- **Running hooks through the package manager.** Each call through pnpm cost about half a second, measured at 1.1 seconds per commit against 0.15 seconds calling the pinned Node directly.

## Limits

Hooks can be skipped, and the push hook checks the working tree rather than exactly the commits being pushed. CI is the backstop that cannot be skipped. An existing checkout whose dependencies are already installed must run the prepare script once to turn the hooks on.

## Revisit when

The hooks prove unreliable on Windows, or the push hook becomes slow enough that people skip it. In that case, run only the checks the change can affect.
