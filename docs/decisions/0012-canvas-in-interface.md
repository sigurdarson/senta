# 0012 The canvas is built in the interface layer

Status: accepted, 2026-12-01

## Context

The canvas shows running web applications side by side, with pan and zoom. Its contents are web pages, not shapes.

## Decision

The canvas is built in the interface layer with no drawing engine. Frames are embedded pages, positioned and scaled.

## Alternatives rejected

- A drawing engine or a canvas library. Suited to vector shapes, but live web pages cannot be drawn into it, so frames would sit outside it anyway.
- Rendering frames to images and compositing them. Loses interactivity, which is the point of a live frame.

## Revisit when

The Phase 1 spike or later measurement shows that pan and zoom over embedded pages cannot stay smooth within the performance budget.
