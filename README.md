# senta

> [!NOTE]
> This is an exploratory project, built in the open to find out whether the ideas in the development plan hold up in practice. Features may come and go, so try not to fall in love with any of them. And mind the spiders: a few bugs still live in the corners.

A local-first desktop tool for people who work across design and code.

It runs your own coding agents in parallel, each on an isolated variation of a real repository. Every variation can appear as a live, running frame on an optional canvas, so alternatives are compared side by side as working software rather than as diffs. You can adjust what you see by hand, take parts from different variations, and promote the one you want to a pull request.

## Status

The project is in Phase 0, the foundation: repository layout, strict checks, continuous integration on all three platforms, and the protocol between the daemon and its clients. There is nothing to install.

The [development plan](docs/development-plan.md) describes the product, the settled architecture, and the order of work. Significant decisions and the reasons for them are in [docs/decisions](docs/decisions/).

## How it is built

- A headless daemon written in Rust owns all state and all processes: working copies, agents, terminals, development servers, and the local proxy.
- A thin Electron client with a TypeScript and React interface talks to the daemon over one typed protocol. Client types are generated from the daemon's definitions.
- You bring your own agent. The tool drives it through an adapter layer.
- macOS, Windows, and Linux are supported and tested in CI from the first commit. macOS is polished first.

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem, follow [SECURITY.md](SECURITY.md) instead of opening an issue.

## License

[MIT](LICENSE).
