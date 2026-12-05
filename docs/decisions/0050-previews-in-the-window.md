# 0050 Previews in the window

Status: accepted, 2026-12-05

## Context

A session's preview runs on its own local hostname (0049). Spike 2 chose iframes for frames (0030) but did not test frames served from distinct local hostnames. The page is locked down: a strict content security policy, no navigation, no popups, no permissions (0024). The preview runs code an agent may have just written.

## Decision

- **A running preview is shown in an iframe in the session's pane,** loaded from the address the daemon gives. It runs on its own origin, so it cannot reach the page, its bridge or its connection to the daemon.
- **The frame is sandboxed:** scripts, its own origin, forms and dialogs are allowed, because development servers need them for their pages and live reloading. Popups and navigating the window are not.
- **Only preview addresses are allowed, in three places:** the content security policy allows frames from `http://*.localhost:*` and nothing else; the page only puts an address in a frame if it is plain http on a hostname under localhost; and the main process refuses any frame navigation that leaves such addresses.
- **A preview can be opened in the person's browser,** through one bridge call. The main process opens only preview addresses, so the page cannot use it to open anything else.
- **Checked by eye:** a preview served from its own hostname loads in the frame and shows the agent's latest edit. This closes the case spike 2 left untested.

## Alternatives rejected

- **A native view per preview.** Spike 2 rejected native views for their memory cost, and an iframe is enough here.
- **No sandbox.** Simpler, but a preview could then open windows or navigate the app.
- **Opening previews only in the browser.** No frame to manage, but switching windows on every change breaks the point of seeing the agent's work as it happens.

## Revisit when

The canvas arrives in Phase 5 and frames become many, or a project needs something the sandbox refuses.
