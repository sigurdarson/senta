# 0069 Agents ask the person

Status: accepted, 2026-12-22. Carries out what 0042 left for later.

## Context

An agent asks before it does something its own settings do not allow. The daemon allows what stays inside the session's copy (0042). Everything else was meant for the person, but the window could not ask, so the daemon refused it without a word. An agent set up to ask before running commands could therefore not run any.

## Decision

- **What the daemon does not allow waits for the person.** The turn stays open until they answer. Nothing is allowed because time passed, a window closed or a request was unclear.
- **The daemon holds the question,** as part of the session it shows clients. Any window sees it, and it is still there when the window is opened again. The first answer counts.
- **The person sees what they decide on:** the command or tool in the agent's own words, what else the agent says about it, and any place outside the session's copy, shown as where it really leads. All of it is redacted like the transcript.
- **The person chooses among the agent's own answers,** in its words. One of them may be to always allow. What that covers, and for how long, is the agent's to say and to keep. The daemon still judges every request it gets. If the agent offers no way to refuse, the window adds one.
- **A question ends with what it was for.** Stopping the turn, the agent withdrawing it, or the agent exiting takes it away without allowing it. What a sub-agent asks outlives the turn, as its work can.
- **A waiting session says so** in the list, before any other state, and in the status line.
- **A new question ignores clicks for a moment,** so a second click on the previous one cannot answer it.

## Alternatives rejected

- **Refusing after some time.** An agent refused while the person is away works around it or gives up. Waiting costs only the memory of an idle agent.
- **Only allow once, and refuse.** Simpler, but an agent that runs the same test after every edit would ask each time, and people would stop reading the questions.
- **Rules of our own for what to allow.** They come with Phase 6's declared limits (0042).

## Revisit when

People miss questions because the window is not in front, which would ask for a system notification, or Phase 6 brings rules per project.
