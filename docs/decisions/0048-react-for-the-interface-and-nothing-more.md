# 0048 React for the interface, and nothing more yet

Status: accepted, 2026-12-04

## Context

Phase 3 brings the first real interface: the sessions the daemon runs, then their transcripts. Decision 0024 said React arrives with the first step that builds real interface. Every dependency needs a written reason, and the page must stay a client that holds no state of its own (0001).

## Decision

- **React and its DOM renderer, at the current stable version, pinned exactly,** with their type definitions for development. Components keep the interface understandable as it grows into Phase 4, and React is what the people most likely to contribute already know.
- **No state library.** The page's only state is what the daemon's messages describe. One small client applies them to a plain view, and React reads it through its own external-store hook. A reconnect rebuilds everything.
- **No router, component library or styling framework.** One plain stylesheet, which the content security policy already allows, until Phase 4's design work shows what is needed.
- **The page uses React's production build,** bundled and minified by esbuild, which already handles JSX. The smoke test measures what people run.
- **The page can ask for a folder through the bridge,** which shows the system's folder dialog. It is the only file system access the page has, and only to a folder the person chose.

## Alternatives rejected

- **Plain DOM for longer.** Fine for one line of status, but transcripts, snapshots and forks need components and updates that plain DOM makes error-prone.
- **A lighter React-like library.** Smaller, but less familiar and with gaps in compatibility, for a saving the measurements do not ask for: startup is unchanged and memory grew by a few megabytes.
- **Vite.** Still not needed: esbuild builds the page in well under a second. Revisit in Phase 4, as 0024 says.

## Revisit when

The page needs state the daemon does not hold, such as layout on the canvas in Phase 4, or the interface's bundle size or startup becomes a budget problem.
