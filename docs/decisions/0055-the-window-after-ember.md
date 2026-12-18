# 0055 The window, after Ember

Status: accepted, 2026-12-05. Its sidebar is changed by 0060, and its centre tabs and right column by 0064.

## Context

Phase 4 asks for a workspace and session list with status at a glance, and the interface should work like Herdr, Conductor or Paseo. The person's own layout for Herdr, Ember, is the reference: three columns, near-black and calm, with one warm accent and colour kept for meaning. Phases 3 and 4 built the parts as plain sections in one page; this pass gives them their places.

## Decision

- **Three columns.** On the left, 272 pixels: starting a session, lined up with the centre's tab strip, then each workspace, which is a project, with its worktrees, which are its sessions' copies, curving off a branch line under it, each with a dot for its state. A workspace folds away, showing how many worktrees it has and the most urgent state among them, and offers a new session in it. In the middle: the session's project and title as a breadcrumb, and its menu, a strip of tabs for the agent and its terminals, the conversation or a terminal, and a status row. On the right, 384 pixels: the session's preview, changes and snapshots, one at a time, each with a bar of its own tools lined up with the centre's tab strip.
- **One bar says where the work stands and offers the next step,** as Ember's Git bar does: not kept yet, kept and ready to promote, pushed without a pull request, or a pull request open. Its colour follows the state.
- **A session is named for what it is about.** The agent names it, through the protocol's session information, as Claude's adapter does with a generated title; until then, the start of its first prompt names it. Titles are redacted like the transcript, kept in the store, and survive restarts. A session with neither is named by its newest kept point.
- **The conversation reads as a chat:** the person's messages in bubbles on the right, the agent's replies as text drawn from its Markdown as it streams in, its thinking and its tools as quiet lines that fold open, a shimmering "Thinking" while it works and has said nothing yet, and a composer where Enter sends and a button stops the turn. Markdown is read by a small reader of our own that makes elements, never markup, so nothing an agent writes can run in the page; links are shown but not followed.
- **The look is Ember's:** its near-black surfaces, hairline borders, warm accent for what is in progress, yellow for what needs attention, green for done, and red for failures. Only a working agent's dot moves. The system's own fonts are used rather than bundling Geist.
- **On macOS the title bar is hidden** and the window's buttons sit in the sidebar, as in Ember; elsewhere the window keeps its usual frame. Which applies is decided in the app's platform module, and the bars drag the window.
- **Starting a session is a dialog,** and problems appear as notices in a corner rather than inside the layout: two lines each until opened, one per distinct problem however often it repeats, until dismissed. A view waiting on an answer the daemon refused says so instead of waiting.
- **Discarding moves into the session's menu,** still behind a second click, since it removes the session's work.

## Alternatives rejected

- **Keeping everything in one scrolling page.** It worked for building the parts, but the preview, changes and snapshots compete for the same space as the conversation.
- **A component or styling library.** One stylesheet with the theme as variables is enough, and keeps 0048's reasons.
- **Bundling Ember's fonts.** It would add files and a licence to carry for a small difference; it can come with packaging.

## Revisit when

The canvas arrives in Phase 5 and the middle column becomes one view among others, or people need more than one session in view at a time.
