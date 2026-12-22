# 0066 Asking before a session is opened

Status: accepted, 2026-12-22.

## Context

Phase 4 asks for anticipatory loading, so navigation feels instant. Measured on sessions of twenty turns, opening one for the first time took 72 to 89 milliseconds, nearly all of it the daemon working out the changes; opening it again took one frame. The page already asked as soon as the session was chosen, so the only way to wait less is to ask sooner.

Reading how the page asks also turned up a mistake: it took any entry of a transcript as a sign that it had the whole of it. After the app restarted while an agent was working, that session opened without its earlier turns.

## Decision

- **When the pointer or the keyboard focus reaches a session in the sidebar, the page asks for what opening it shows first:** its conversation, and everything it changed. A pointer usually rests on a row for longer than the daemon takes. With 150 milliseconds of rest, opening took 2 to 7.
- **One place in the page remembers what was asked for,** so approaching a session and then opening it asks once. Changes are asked for again only when the snapshots at either end differ, since snapshots never change. A refused request is forgotten, so it can be tried again.
- **Earlier turns count as known only once they were asked for,** not because entries arrived live.
- **An answer that was overtaken is ignored.** The daemon works on several requests at once, so the changes asked for first can arrive last.
- **The session already open is left alone** when the pointer reaches it, since it may be showing the changes of one turn.

## Alternatives rejected

- **Asking for every session when the app starts.** With many sessions it would run git for each at the moment the app should be starting quickly, and most are not opened.
- **Waiting a moment before asking, to be sure the pointer rests.** It saves work only when the pointer passes over rows, each of which is asked for once anyway, and it takes away most of the head start.
- **Keeping changes ready in the daemon.** A cache to look after, for an answer that already takes well under a tenth of a second.

## Revisit when

Sessions grow until their changes take the daemon longer than a pointer rests on a row, or the canvas gives people another way to reach a session.
