# 0003 One protocol, defined once, with generated client types

Status: accepted, 2026-12-01

## Context

The daemon is written in Rust and its clients in TypeScript. Hand-written types on both sides of a boundary drift apart silently, and the failure appears at runtime, far from the change that caused it.

## Decision

The daemon and its clients speak one typed protocol. The daemon's definitions are the single source. Client types are generated from them and never written by hand. A check fails if the generated types are out of date.

## Alternatives rejected

- Hand-maintained types on each side. Cheap at first and the main source of drift later.
- Defining the protocol in the TypeScript client and deriving the daemon from it. The daemon owns the state and the behavior, so it should own the contract.
- Untyped messages validated only at runtime. Errors move from build time to the user's machine.

The concrete definition format, transport, and generator are not chosen by this record. They are decided in Phase 0 with their own record.

## Revisit when

A second daemon implementation or a third-party client needs a language-neutral schema that the chosen source of truth cannot produce.
