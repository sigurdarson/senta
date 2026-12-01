# 0013 Build before buy for the core

Status: accepted, 2026-12-01

## Context

The core of the product, working copies, environments, process supervision, frames, adjustment, and combining, is what makes it distinct and what must be reliable. Each dependency is code we did not write, do not fully understand, and must keep up to date.

## Decision

The core is built in house. Only commodities such as sign-in and payments are bought. Every new dependency needs a written reason and a pinned exact version.

## Alternatives rejected

- Assembling the core from existing libraries and services. Faster at first, but behavior and failures would be decided outside the project.

## Revisit when

A mature, well-understood component would remove more risk than it adds, and the reason is written down when it is adopted.
