# Agent instructions

This file is short on purpose. It holds the rules that do not change. Everything else lives in the code, the tests, and `docs/development-plan.md`.

## What this project is

A local-first desktop tool for people who work across design and code. It runs coding agents in parallel on isolated variations of a real repository, can show each variation as a live frame on an optional canvas, lets a person adjust the running interface by hand, and promotes one variation to a pull request.

Read `docs/development-plan.md` before starting any task. It explains the product, the architecture decisions, and which phase is current. Work only on the current phase unless told otherwise.

## How to work

- Make one small change at a time. One concern per pull request.
- State what you verified and what you could not verify. Never report something as working without having run it.
- Show evidence for changes that claim an improvement: the measurement before and after.
- Stop and ask when a decision is hard to reverse, changes the architecture, adds a dependency, or widens the scope of the task.
- Check current official documentation before using or adopting any library, tool, or API. Do not rely on memory for versions or interfaces.

## Git

- Name branches `<type>/<purpose>`, lowercase with hyphens. Types: `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `ci`, `spike`.
- Spike code lives on a `spike/` branch and is never merged. Its finding lands on `main` as a decision record.
- Work that fits in one pull request branches from `main` and targets `main`.
- Larger work gets a feature branch from `main`. Each part is its own branch, named `<type>/<feature>-<part>`, and its own pull request that targets the feature branch directly, never another part. When the work is complete, the feature branch merges into `main`.
- Pull request titles are imperative, at most 72 characters, with no trailing period. Commit messages follow the same form.
- Pull request descriptions are short: what changed and why, how it was verified, and what was not. A few lines each.
- Merges are squash only. The title and description become the commit on `main`.
- Never push directly to `main` or rewrite its history.

## Rules that are never traded away

**Checks only stay or grow.** Never disable, skip, loosen, or retry a failing check to make it pass. A flaky check is a bug to find. Never widen a timeout to hide a failure.

**The system enforces the rules.** The same checks run in local hooks and in CI. If a rule matters, put it in the compiler, the linter, a test, or a hook. Do not add it here as a sentence and hope it is followed.

**Architecture boundaries are structural.**

- The daemon owns all state and all processes. The interface is a client and holds no durable state of its own.
- The protocol between daemon and clients is defined once. Client types are generated from it, never written by hand.
- Dependencies point one way: applications depend on shared packages, never the reverse. Shared packages expose an explicit public surface.
- Platform-specific behavior sits behind one boundary. Nothing outside it may assume a path format, a shell, symlink behavior, or an operating system.

**Strictness is on from the first commit.** Strict type checking everywhere. No escape hatches from the type system. No unsafe code in the daemon. Warnings fail the build.

**Fewer moving parts.** Prefer building a small thing we understand over adding a dependency. Every new dependency needs a written reason. Pin exact versions. Use stable releases only in anything that ships.

**Budgets are tests.** Startup time, memory use, time to open a workspace, and each CI stage have limits. Exceeding a limit fails the build. Do not raise a limit without approval.

**Tests must earn their place.** Every bug fix comes with a test that fails without the fix. Do not write tests that only detect that code changed. Never delete tests covering process cleanup, data integrity, permissions, secrets, or concurrency.

**Nothing leaks.** Every process the tool starts is tracked and stopped. Every worktree and temporary resource has an owner and a cleanup path.

**Secrets stay secret.** Never commit them. Never write a user's environment values to logs, transcripts, snapshots, or anything that syncs.

## Documentation

- Documents describe intent, decisions, constraints, and reasons. They contain no code samples, no copied interfaces, and no file-by-file descriptions. Those go stale and mislead the next agent.
- The code and its tests are the source of truth for how something works.
- Record a significant decision as a short entry in `docs/decisions/`: the context, the choice, the alternatives rejected, and what would make us revisit it.
- When direction changes, update the development plan in the same pull request.
- Do not generate long context files. Keep this file under one page of rules.

## Definition of done

A task is done when the checks pass locally and in CI, the behavior has been exercised against the fixture projects where relevant, the budgets hold, and the pull request says plainly what changed, why, and how it was verified.
