# 0024 The desktop shell

Status: accepted, 2026-12-02. How the daemon is started and found is replaced by 0041.

## Context

Phase 0 ends when the empty application builds, launches, and talks to the daemon on all three platforms. Decision 0002 settled Electron. This record covers how the shell is built, how it reaches the daemon, how it is locked down, and how CI proves it works.

## Decision

- **Electron 45,** the current stable major version, pinned exactly.
- **esbuild bundles the shell.** The main process becomes one ES module. The preload script becomes one CommonJS file, because sandboxed preloads cannot import anything but Electron. The page becomes one browser module. esbuild is a single small dependency with no plugins. It has not reached version 1, but its releases are its stable line. Its install script, which checks that its native binary matches a known hash, is the only one allowed to run.
- **No interface framework yet.** The page shows one status line in plain DOM. React comes with the first step that builds real interface.
- **The page talks to the daemon itself,** over WebSocket with the token, exactly as a browser client will (0005). The main process starts the daemon and hands the page only the port and the token, through a single preload bridge. The main process holds no state of its own.
- **The daemon never outlives the app.** It exits when its input closes, which happens on a normal quit and also when Electron is killed outright.
- **Locked down by default.** The page runs sandboxed and isolated, with no Node access. It is served from a custom scheme rather than `file://`, under a content security policy that only allows its own scripts and a connection to the local daemon. New windows and navigation are refused, and so are all permission requests, which Electron would otherwise grant.
- **A smoke mode proves the whole path.** Started with a flag, the app opens its window hidden, waits for the page to connect to the daemon, and exits with 0 or 1. It is part of the full check, so it runs in the push hook and in CI on every platform. Linux CI runs it under a virtual display. Ubuntu restricts the kernel feature Chromium's sandbox relies on, so Linux CI allows it rather than running the app with `--no-sandbox`. The test must exercise the sandbox it claims to prove.
- **Platform differences sit in one module** in the app, which so far only knows that executables on Windows end in `.exe`.

## Alternatives rejected

- **Vite.** A dev server and hot reload are worth having for real interface work, but not for an empty shell. Revisit in Phase 4.
- **The TypeScript compiler alone.** The page cannot resolve package imports without workarounds.
- **React now.** Two more packages for one line of text.
- **The main process connecting and relaying to the page.** It keeps the token out of the page, but browser clients would then need a separate client path.
- **Playwright or WebdriverIO for the launch test.** Large dependencies, and Playwright's Electron support is experimental. They may earn their place when there is interface to test.

## Revisit when

Interface work starts, which brings React and possibly Vite. Also when the app is packaged for release, which replaces the repository path to the daemon binary, or when the page no longer needs the token directly.
