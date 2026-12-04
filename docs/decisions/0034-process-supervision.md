# 0034 Process supervision

Status: accepted, 2026-12-04

## Context

The daemon runs development servers and other processes in the copies it owns. AGENTS.md says every process the tool starts is tracked and stopped. Finding 0029 showed three things. A process group on macOS and Linux misses descendants that detach into their own group. A Windows job object contains everything, but only if a process is assigned to it before it runs. And stopping on Windows is always forced. Finding 0031 showed that processes agents start themselves are the most common leak in practice. The daemon forbids unsafe code, and the standard library cannot stop a process tree.

## Decision

- **Each tree is contained by the platform.** On macOS and Linux it is a process group led by the first process. On Windows it is a job object. Only the platform module knows which.
- **process-wrap** starts processes this way. It is a maintained library with a safe interface. On Windows it starts the process suspended, assigns it to its job, and only then lets it run. It also closes the job when its owner exits, so a dead daemon cannot leave a Windows process behind.
- **rustix** covers what process groups miss. While a tree runs, the daemon records every descendant it sees in the process table. After stopping the group, it stops any recorded descendant that is still alive, because that descendant escaped the group. Anything that survives even that is reported, never ignored.
- **Every process carries its tree's marker** in an environment variable, which children inherit even when they detach. After a stop, any process still carrying the marker is stopped as well. This was added after Next.js was found to start a detached helper while shutting down. The helper left the group and was orphaned before it could ever be seen, and one was still running more than six seconds after a stop that reported nothing left. Finding processes by working folder was considered and rejected: an editor opened in a copy from a terminal is orphaned in the same way, and must not be stopped. To find the marker, the daemon reads other processes' environments. It compares only the marker and never keeps or shows any other value.
- **Stopping asks first, then forces.** On macOS and Linux the group is asked to stop and given a short grace period, then killed. Windows has no way to ask a background process, so its job is ended straight away.
- **Every tree is recorded while it runs.** On the next start, the daemon stops any tree an earlier run left behind, before it removes any copy. It first checks that the process still runs the recorded program, so an unrelated process that reused the same id is left alone.
- **The same mechanism will hold agents.** An agent session will be a supervised tree, so a server an agent starts in the background is one of its descendants and stops with it. This closes the leak finding 0031 found.

New dependencies, both pinned exactly:

- process-wrap contains and stops process trees safely on all three platforms.
- rustix finds and stops descendants that escaped a process group, on macOS and Linux.
- sysinfo lists every process with its environment, on all three platforms, to find the marker. It is also used to measure memory (0038).

## Alternatives rejected

- **win32job with rustix, wired by hand.** It is smaller, but it cannot start a process suspended without unsafe code. A grandchild could then escape the job in the moment between start and assignment, which is the race finding 0029 warned about.
- **Process groups alone.** They are simpler, but finding 0029 showed a detached helper survives them while the check reports success.
- **Linux control groups.** They would contain every descendant on Linux, but they need setup the user may not have, and do nothing on macOS. They stay the next step if a real project defeats descendant tracking.

## Revisit when

A real project leaves processes that descendant tracking cannot stop, or process-wrap stops being maintained.
