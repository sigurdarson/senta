# 0015 Initial project support is narrow and stated plainly

Status: accepted, 2026-12-01. The single-framework start is replaced by 0025, which starts with two.

## Context

Real projects are messy, and environment setup is the most likely place for the product to stall. Claiming broad support early would mean many projects that half work.

## Decision

Support starts with one common web framework and one package manager, stated plainly to users. Support widens only when the fixture projects prove it works.

## Alternatives rejected

- Broad support from the start. Most projects would partly work, and failures would be hard to tell apart from bugs.

Which framework and package manager come first is decided with the fixture projects in Phase 0.

## Revisit when

The fixtures for the current framework pass reliably and users clearly ask for the next one.
