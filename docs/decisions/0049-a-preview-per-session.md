# 0049 A preview per session

Status: accepted, 2026-12-05

## Context

Phase 4 asks for a preview: seeing a variation as it runs while an agent changes it. Phase 2 can launch a variation from nothing (0039), and Phase 3 gave every agent session its own copy (0043). A person needs both together: the project running in the copy the agent works in.

## Decision

- **A session's project can run in its copy, as its preview,** started and stopped by the person. It uses Phase 2's serving steps unchanged: the local environment files the copy does not have yet are copied in, dependencies are installed, the first service starts on a free port, and it is ready once it answers on the session's own hostname (0037). Edits an agent makes show up as the project's own development server picks them up.
- **Every client sees the preview's state:** stopped, starting, running at an address, or failed with a reason. A preview that stops on its own, such as a crashed server, is noticed and reported as failed.
- **Preparing runs on its own and cannot be interrupted.** Stopping a preview while it installs stops it once installing ends, and a new preview of the same session waits until then, so two installs never run in one copy.
- **A preview does not keep the daemon from stopping when idle.** It is only useful while someone can see it. This refines 0041, which counted running variations as work: a person who closes the app with a preview running does not leave a server running indefinitely. Stopping the daemon stops every preview.
- **Previews are not brought back when the daemon restarts.** Their processes are stopped by recovery like any other (0034), and the person starts the preview again.
- **Its output is still discarded,** as in Phase 2. Showing it needs the same redaction as transcripts (0045) and comes later in Phase 4. A preview that cannot start says which step failed.
- **Preparing uses its own connection to the daemon's store,** so a long install never holds up other sessions.

## Alternatives rejected

- **Start the preview with the session.** Not every session needs one, and installing takes minutes and memory a person may not want to spend.
- **Keep previews running while the daemon is idle.** Convenient on return, but a forgotten preview would hold the daemon and its server forever.
- **A separate variation for previewing.** Its files would differ from the agent's copy, so the preview would not show the agent's work.

## Revisit when

People want previews back after a restart, a project needs more than its first service, or showing a preview's output arrives.
