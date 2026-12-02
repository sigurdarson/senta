# 0016 Repository layout

Status: accepted, 2026-12-01

## Context

Phase 0 asks for a layout with places for applications, the daemon and its libraries, shared packages, fixture projects, and documentation. The layout has to make the one-way dependency rule visible: applications depend on shared packages, never the reverse.

## Decision

- `apps/` holds the clients: the Electron shell now, the browser client later. Nothing depends on an app.
- `crates/` holds the daemon and its Rust libraries, as one Cargo workspace.
- `packages/` holds shared TypeScript packages, including the generated protocol types. Packages never import from apps.
- `fixtures/` holds the fixture projects the tool must handle.
- `docs/` holds the plan and the decision records.
- `tools/` holds the repository's own tooling, such as the checks behind the git hooks. It is never shipped and nothing outside it imports from it.
- The repository root holds only workspace-wide configuration and the single `check` entry point that runs every check.

A folder is created when it first gets content, not ahead of time. The layout alone does not enforce the one-way dependency rule. A check in the full check does: nothing may depend on an app, workspaces may not reach into each other by path, and packages are used only through what they export.

## Alternatives rejected

- Nesting the Rust workspace under an `apps/daemon` folder. It hides that the daemon is the core and the apps are its clients.
- Separate repositories for the daemon and the clients. The protocol is defined once and the generated types must change in the same commit as the daemon.

## Revisit when

A second Rust binary or a second client language makes this split unclear.
