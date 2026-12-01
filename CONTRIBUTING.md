# Contributing

Thank you for helping. This project is young and the bar for every change is high on purpose: the checks are strict and they apply to everyone, whether the change was written by a person or by an agent.

## Before you start

- Read the [development plan](docs/development-plan.md). It says which phase is current. Work outside the current phase is unlikely to be accepted yet.
- Read [AGENTS.md](AGENTS.md). Its rules apply to every contributor, not only to agents.
- For anything beyond a small fix, open an issue first so the approach can be agreed before you spend time on it. Changes that add a dependency, alter the architecture, or are hard to reverse always need agreement first.

## Setting up

You need git, rustup, and pnpm. Any recent pnpm works: the repository pins exact versions of pnpm, Node.js, and Rust, and the tools switch to them automatically. Install the dependencies with pnpm, then run the full check with `pnpm check`. The same command runs in continuous integration, so a change that passes locally should pass there.

Installing also turns on the repository's git hooks. They check branch names and commit messages as you commit, and run the full check before you push. If the hooks reject something, fix the cause rather than skipping them: continuous integration runs the same checks.

## Making a change

- One concern per pull request. Small pull requests are reviewed faster.
- Every bug fix comes with a test that fails without the fix.
- Never disable, skip, or loosen a check to make it pass. If a rule seems wrong, raise it in an issue.
- New dependencies need a written reason in the pull request and an exact pinned version.
- Significant decisions get a short record in [docs/decisions](docs/decisions/).
- Documentation describes intent, decisions, and reasons. It does not copy code or interfaces.

## The pull request

Say plainly what changed, why, and how you verified it. Say what you could not verify, for example a platform you could not test on. Claims of improvement need a measurement from before and after.

## Using agents

Agent-written contributions are welcome. You are responsible for them as if you wrote them yourself: you have read the change, you understand it, and you have run it.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE), the same license as the project. There is no separate contributor agreement.
