# 0014 macOS, Windows, and Linux from the first commit

Status: accepted, 2026-12-01

## Context

The audience uses all three desktop platforms. Paths, shells, symlinks, process groups, and file watching differ between them. Adding a platform late means finding every hidden assumption at once.

## Decision

All three platforms are supported. macOS is polished first. All three are built and tested in CI from the first commit. Platform-specific behavior sits behind one boundary in the code.

## Alternatives rejected

- macOS first, others later. Cheaper at first, but the cost of hidden platform assumptions grows with every change.

## Revisit when

CI cost or time for a platform cannot be kept within the CI stage budgets, and no smarter selection of checks fixes it.
