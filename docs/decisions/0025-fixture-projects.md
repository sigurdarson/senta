# 0025 Fixture projects: Vite with React and Next.js, on pnpm

Status: accepted, 2026-12-02. Replaces the single-framework start in 0015.

## Context

Phase 0 needs a small set of representative projects the tool must handle. Decision 0015 said support would start with one framework and one package manager. Choosing the fixtures settles which ones. The two most common starting points for the people this tool is for are a Vite app with React and a Next.js app.

## Decision

- **Two frameworks from the start: Vite with React, and Next.js.** Both are supported from the first release and stated plainly. Support widens beyond them only when fixtures prove it, as 0015 says.
- **One package manager: pnpm.** Its shared content-addressed store matters when every variation is an isolated copy that needs its own install.
- **Fixtures are small apps we write,** licensed with the project. Each one stands in for a real user's project, so it starts from the framework's official starter and pins the versions those starters use, including a different TypeScript version where the starter does. Each is a separate project with its own lockfile, outside the repository's workspace. Our own lint rules do not apply to them.
- **Every fixture must keep installing and building.** A fixture check installs each fixture from its lockfile and builds it. CI checks every fixture on every pull request. The push hook only checks fixtures that changed, because they are slow to install and nothing else can affect them yet. This is the first check that runs only for the changes that can affect it.
- **Fixtures never contain secrets.** Environment values come from committed example files that hold placeholders only.

## Alternatives rejected

- **One framework first, as 0015 planned.** Narrower, but the two frameworks cover most of the target users. Next.js brings server-side code, server environment values, and slower starts. Facing those from the start is preferred to designing the environment recipe around the simpler case and reworking it later.
- **npm.** The most common default, but it is slow and uses a lot of disk when every variation installs separately.
- **Pinned copies of real open-source projects.** They are the most honest test of messiness, but they bring their licenses, size, and churn into the repository, and their failures may be about the project rather than the tool. They may come later as a separate tier of tests.

## Revisit when

A fixture stops representing how people actually start projects with its framework, or users clearly ask for a third framework or another package manager.
