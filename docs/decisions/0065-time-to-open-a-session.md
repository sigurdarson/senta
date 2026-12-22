# 0065 A budget for opening a session

Status: accepted, 2026-12-22. Adds the budget 0026 left for later.

## Context

Phase 4 asks for navigation that feels instant, and AGENTS.md lists the time to open a workspace among the budgets. 0026 left it out because there were no workspaces yet. What a person opens now is a session, and nothing stops a change from making that slower.

## Decision

- **The time runs from the click on a session until its conversation and its changes are both in the page and laid out,** the first time it is opened after the app starts. That is the slowest opening a person meets: later ones find the session already loaded.
- **The smoke test measures it, in the launches it already makes,** after startup and memory are taken, so opening cannot add to them. The median of the three is checked against a limit per platform, as with startup.
- **It is not timed in frames.** The smoke test's window is hidden, and Chromium may give a hidden page one frame a second: Linux CI first measured 1034 milliseconds in every launch, which was that clock and not the app.
- **The session is a real one.** Before the launches, the real daemon and the fake agent (0042) make it: twenty turns, half of them changing a file and half giving a longer reply. All launches open the same one, each with a fresh app profile.
- **The app starts with that session in its list,** so startup and memory are measured with a session loaded, which is nearer to daily use than an empty app.

## Alternatives rejected

- **Launches of their own for this measurement.** They would double the time the smoke test takes, for the same answer.
- **Writing the session's files directly.** Faster than running turns, but it would tie the test to how the daemon stores things, and could time a session no daemon would make.
- **Timing it from outside, through Chromium's debugging port.** It needs an open port and a client for it; the main process can already run a function in the page.

## Revisit when

Sessions people really work in become much longer than twenty turns, or opening one comes to mean something else, such as frames on the canvas.
