# 0038 Resource awareness

Status: accepted, 2026-12-04

## Context

Phase 2 asks the tool to know what the machine can hold. Every variation runs its own development server, and each live frame adds more on top (finding 0030). A laptop that runs out of memory slows everything down, including the person's own work. The daemon forbids unsafe code, and Windows has no reliable text output to read memory from.

## Decision

- **The daemon reads the machine's total and available memory and its processor count,** and measures the memory each running variation's whole process tree holds. That includes descendants that left its group, and each process counts once.
- **Memory always kept free for the person:** a quarter of the machine, and at least 2 GiB. The tool fits variations only into what remains.
- **Before a variation has been measured, an estimate per framework is used.** The estimates come from the fixtures' development servers after their first page, Vite about 120 MB and Next.js about 590 MB, with half again as headroom. A project the tool does not recognise is assumed to be large. Once a variation runs, its measured use replaces the estimate.
- **sysinfo reads memory on all three platforms through a safe interface.** It is already a dependency, used to find marked processes (0034). Only its system feature is enabled.

## Not covered yet

- **Deciding what to do when there is no room:** refusing, queueing, or suspending another variation. That comes with the variation list in Phase 4 and the frame lifecycle in Phase 5.
- **Memory held by live frames in the desktop shell.** Finding 0030 measured three frames at 450 to 810 MB. Phase 5 adds frames to the same accounting.
- **The processor count is read but not yet used.** The development servers measured so far are limited by memory, not processors.

## Alternatives rejected

- **Platform tools without a library.** These would be the process table on Linux, memory statistics and process listings on macOS, and system and task listings on Windows. The Windows output is translated into the user's language, so reading it would break on many systems.
- **A fixed limit on the number of variations.** Simple, but wrong for both a large workstation and a small laptop, and blind to how heavy each project is.

## Revisit when

Measurements from real projects differ widely from the fixture estimates, or a project turns out to be limited by processors rather than memory.
