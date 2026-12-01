# 0006 The environment recipe lives in the user's repository

Status: accepted, 2026-12-01

## Context

Every variation needs the project prepared and running: installation, environment values, services, data, ports. The same preparation must work on the author's machine, a teammate's machine, and a remote machine.

## Decision

One description of how to prepare and run the project lives in the user's repository, next to the code it describes. It drives all three tiers. Existing conventions in the repository are respected before anything new is invented. The recipe never contains secret values.

## Alternatives rejected

- Configuration stored inside the tool. Not reviewable, not shared through version control, and lost when a teammate sets up from scratch.
- Requiring containers for every project. Reproducible, but slow to start and foreign to how many front-end projects actually run.

## Revisit when

Projects cannot be prepared reliably without isolation the recipe cannot describe, or teams refuse to commit a tool-specific file and an existing standard covers the need.
