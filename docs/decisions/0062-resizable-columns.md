# 0062 Resizable side columns

Status: accepted, 2026-12-18.

## Context

The sidebar and the right panel had fixed widths (0055, 0060). Reading a long diff or a deep session tree needs more room than those widths give, and the room each needs changes with the task. The person asked to be able to resize them.

## Decision

- **Each side column has a handle on its inner edge,** wide enough to grab and invisible until the pointer is over it, when it shows a line in the accent colour. Dragging moves the edge; a double click puts the column back to its first width.
- **The handles work from the keyboard.** Each is a focusable separator that reports its width and limits, and the arrow keys move it a step.
- **Widths move in 8-pixel steps,** on the same scale as the rest of the layout, **within limits:** the sidebar from 208 to 480 pixels, the panel from 320 to 960, and neither so wide that the conversation gets narrower than 400.
- **A smaller window takes room from the panel first, then the sidebar.** A hidden sidebar keeps its width for when it comes back, and the panel makes room for it then.
- **Widths last while the app runs.** Keeping them across restarts is durable state, which belongs to the daemon (0001), and waits until the daemon keeps other preferences for the interface.

## Alternatives rejected

- **A splitter library.** Two handles on a grid are a few dozen lines that follow the layout's own scale; a dependency would bring its own markup and styles.
- **Free widths, to the pixel.** They drift off the 8-point scale the rest of the window keeps to, and gain nothing a person can see.
- **Keeping widths in the interface's own storage.** It would be the interface's only durable state, against 0001.

## Revisit when

The daemon keeps preferences for the interface, or the window gains a column that needs a handle of its own.
