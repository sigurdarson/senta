# 0011 Local state in an embedded database

Status: accepted, 2026-12-01

## Context

The daemon keeps durable state: variations, sessions, transcripts, snapshot metadata, process ownership. It must survive crashes and restarts without corruption and must not depend on a separately installed service.

## Decision

Local state lives in an embedded database owned by the daemon.

## Alternatives rejected

- Plain files. Simple, but atomic multi-record updates and crash safety would have to be rebuilt by hand.
- A separate database server. Another process to install, supervise, and keep in step on every platform.

The specific engine is chosen when it is first needed, with its own record.

## Revisit when

Sync for rooms requires a storage model the embedded engine cannot express.
