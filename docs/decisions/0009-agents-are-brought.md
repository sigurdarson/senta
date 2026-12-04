# 0009 Agents are brought, not built

Status: accepted, 2026-12-01. The open protocol is the Agent Client Protocol; see 0040.

## Context

Coding agents improve quickly and people already have a preferred one. Building our own agent would put us in competition with the agent makers instead of on top of their work.

## Decision

The tool drives the user's own agent through an adapter layer, using an open agent protocol where one exists. Local models are supported through the same layer.

## Alternatives rejected

- Building a first-party agent. Large ongoing cost in an area where others move faster.
- Supporting a single vendor's agent. Simpler, but ties the product to one company's roadmap and pricing.

## Revisit when

The features that make the product distinct, such as hands-on adjustment and combining across variations, need agent behavior that no adapter or open protocol can provide.
