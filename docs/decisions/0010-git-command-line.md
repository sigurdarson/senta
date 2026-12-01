# 0010 Version control through the standard command-line tool

Status: accepted, 2026-12-01

## Context

The daemon creates working copies, saves continuously, and promotes a variation to a pull request. It runs on users' real repositories, which carry their own configuration, hooks, credentials, and extensions.

## Decision

The daemon drives version control through the standard git command-line tool. Reliability comes before elegance.

## Alternatives rejected

- An embedded version-control library. Faster calls and structured errors, but it can disagree with the user's own git about configuration, credentials, hooks, and newer repository features.

## Revisit when

Process start-up cost per operation measurably breaks a performance budget, and an embedded library can be shown to match the command-line tool on the fixture projects.
