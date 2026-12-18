# 0061 Reading a change

Status: accepted, 2026-12-18.

## Context

The Changes panel showed each file's patch as git writes it: headers, hunk markers and coloured text. The person's reference shows a change the way editors do, and the panel is where a person decides whether a turn's work is worth keeping.

## Decision

- **Each changed file is a card:** its name, its folder dimmed, whether it was added or deleted, and how many lines were added and removed, over its lines. A card folds away, and starts open.
- **Every line shows its number** in the file it belongs to: the new file for added and unchanged lines, the old file for removed ones. Added and removed lines are coloured across the whole width, with a bar at the edge, and stay coloured when a long line scrolls sideways.
- **Unchanged lines git leaves out between hunks are counted, not shown:** "38 unchanged lines". The patch does not hold them, and a count says where the change sits in the file.
- **The patch is read by a small reader of our own,** which a test covers; git's headers and its note about a missing final newline are not shown.

## Alternatives rejected

- **Side by side.** The panel is too narrow for two columns of code.
- **Opening unchanged lines on click.** It needs the files' content from the daemon, which the protocol does not carry yet; the count is honest about what is left out.
- **A diff library.** Reading a unified diff is a few lines, and 0048's reasons hold.

## Revisit when

The right panel grows wide enough for side by side, or people need to see the unchanged lines around a change.
