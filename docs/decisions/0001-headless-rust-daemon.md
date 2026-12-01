# 0001 Headless daemon in Rust is the core

Status: accepted, 2026-12-01

## Context

The tool supervises many long-lived processes per variation: agents, terminals, development servers, a local proxy. It must keep running when the interface is closed, run unchanged on a remote machine, and never leak a process or a working copy. A crash in the interface must not take that work down with it.

## Decision

A headless daemon owns all state and all processes: working copies, agent processes, terminals, development servers, the local proxy, snapshots, local storage, and sync. It has no interface of its own. It is written in Rust, with no unsafe code.

## Alternatives rejected

- Keeping the logic in the Electron main process. It ties process lifetime to the window, cannot run headless on a server, and mixes durable state with presentation.
- Writing the daemon in TypeScript on Node. One language across the stack, but weaker guarantees around process and resource ownership, and a heavier memory and startup cost for a process that is always running.
- Go. A reasonable fit for a daemon, but Rust's ownership model makes "every resource has an owner and a cleanup path" something the compiler checks.

## Revisit when

The daemon's compile times or contributor friction measurably slow the feedback loop more than the guarantees save, or a required platform capability is only practical from another runtime.
