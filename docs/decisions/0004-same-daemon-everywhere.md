# 0004 The same daemon runs everywhere

Status: accepted, 2026-12-01

## Context

The product has three tiers: local and solo, a shared team room, and cloud environments. If each tier were a different system, every feature would be built and tested several times, and behavior would differ between a laptop and the cloud.

## Decision

One daemon runs on the user's machine, on a teammate's machine, and on a remote machine. A cloud environment is our daemon running somewhere else, reached the same way as a local one.

## Alternatives rejected

- A separate cloud service with its own orchestration. Faster to start with hosted tooling, but two systems to keep in step and a local product that diverges from the paid one.
- Local only, with cloud left to third parties. Gives up the tier that keeps a room available when every laptop is closed.

## Revisit when

Cloud operation needs something a single-machine daemon cannot reasonably provide, such as sharing one environment across many hosts.
