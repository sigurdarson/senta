# 0064 The right panel

Status: accepted, 2026-12-18. Part of 0060; changes the right column of 0055.

## Context

0055 put the agent and its terminals as tabs in the centre, and the right column's tabs were Preview, Changes and Snapshots, with a coloured bar under them offering the next step. The reference keeps the centre for the conversation alone and gathers everything about the session's copy on the right: its changes, its preview and its terminals as tabs, under a bar that says where the work stands, as a version-control bar does. Each turn now offers keep, restore and fork in the chat (0063), so the full list of snapshots is needed less often.

## Decision

- **The centre holds only the conversation,** between its title row and its status row.
- **The right column's top bar says where the work stands** (no changes yet, not kept yet, kept under a name, pushed, or a pull request open) and offers its one next step: keep a point, promote the newest kept point, or open the pull request. It lines up with the centre's title row and is neutral rather than coloured; a dot carries the state.
- **The history of snapshots opens from that bar,** in place of the tabs' view, and closes again from the same button. Keeping or promoting from the bar opens it with the name field or the promotion form already open.
- **Changes, Preview and each terminal are tabs,** with a button to open a terminal in the session's copy. A new terminal is shown at once; a closed one gives way to the changes.

## Alternatives rejected

- **History as a fourth tab.** It is what the bar's state is about, and it is used to act on the work, not to look at the copy.
- **Terminals below the conversation, as a drawer.** Two scrolling areas in the centre compete with the conversation, and the reference keeps the centre for it alone.
- **Keeping the coloured next-step band.** With the state in the top bar it would say the same thing twice and push the views down.

## Revisit when

People keep more than one terminal open while reading changes and need both at once, or the history is reached for often enough to earn a tab.
