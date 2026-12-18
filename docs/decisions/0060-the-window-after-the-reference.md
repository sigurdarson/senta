# 0060 The window, after the person's reference

Status: accepted, 2026-12-18. Changes parts of 0055.

## Context

0055 laid the window out after Ember. The person then gave a reference closer to what they want: a sidebar of projects with their tasks and nested sub-tasks, a chat that shows each turn's changes in place, and an inset right panel with changes, terminals and more as tabs over a proper diff. Sub-agents are now reported as their own work (0058) and need a place in it. The change is too large for one pull request, so it lands in five, each usable on its own: the sidebar, the diff viewer, a row per turn in the chat, the right panel, and the composer.

## Decision

- **The sidebar's top bar hides it and starts a session.** A hidden sidebar leaves a button by the window's controls to bring it back. Search waits until there is something to search.
- **Projects list their sessions, indented to line up with the project's name,** without the branch curves of 0055. Clicking a project folds it; folded, it shows how many sessions it has and the most urgent state among them.
- **Sub-agents hang under their session on a tree line,** each a step further in than the one that started it. An open session shows all of its sub-agents; others show only those still working or waiting on the person, and the ones that started them, so the list stays short. Only working and waiting sub-agents have a dot.
- **A sub-agent opens in the centre,** read-only: its own conversation, from the session's one transcript, under a breadcrumb that leads back to the session. The chat's line saying a sub-agent started opens it too. There is no composer, since a sub-agent takes its work from the session's agent.

## Alternatives rejected

- **Sub-agents as tabs beside the agent's.** Tabs hide nesting, and the session's terminals move to the right panel anyway.
- **Every sub-agent of every session listed.** Claude starts many over a long session; the list would bury the sessions.

## Revisit when

Agents let the person prompt or stop a sub-agent, or search becomes worth adding.
