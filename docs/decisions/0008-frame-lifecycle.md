# 0008 Frames have a lifecycle

Status: accepted, 2026-12-01

## Context

A live frame is a running web application inside the shell. A canvas with many variations cannot keep them all live within a laptop's memory and processor budget.

## Decision

A frame is in one of four states: live, parked, replaced by a snapshot image, or fully suspended. Resource use is controlled by moving frames down this ladder and back up on demand.

## Alternatives rejected

- Keeping every frame live. Breaks the performance budget beyond a handful of variations.
- Showing only images. Cheap, but a person cannot judge feel from a still image, which is the reason the canvas exists.

## Revisit when

Measurements show a simpler model, such as live or suspended only, meets the budget and the experience goals.
