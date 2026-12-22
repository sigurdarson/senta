# 0041 The daemon outlives the interface

Status: accepted, 2026-12-04. Replaces the lifetime described in 0022 and 0024.

## Context

Until now the daemon exited when its standard input closed, which happened when the desktop shell exited or crashed. That made it impossible for the daemon to outlive the interface, so it could never leak. Phase 3's exit criterion says closing and reopening the interface loses nothing. An agent in the middle of a turn must keep working when the window closes. The architecture already says the daemon owns all state and all processes, and the interface holds none (0001, 0002).

## Decision

- **The daemon runs on its own.** The interface connects to a daemon that is already running, and starts one only if none is.
- **A running daemon is found through a connection file** in its data folder. The file holds its port and token and is readable by its owner only. A client finds the daemon by starting it: a daemon that finds one already running prints the running one's connection line and exits, so a client reads one line either way and never depends on the data folder's location or the file's format. Which daemon is live is decided by a lock the operating system releases when its holder exits, never by the file. A file left by a daemon that was killed is removed by the next one before anyone is pointed to it.
- **Only one daemon runs per data folder.** A second daemon that finds a live one exits at once.
- **It still never leaks.** It stops itself once it has had no connected client and no running work, such as agent sessions or variations, for a set idle period. Quitting the app can also ask it to stop. Stopping always runs the same cleanup as before: every process tree it started is stopped, and copies are left recorded for the next start.
- **The operating system asking it to stop is the same as a client asking**, such as at logout or shutdown: it stops what it runs, then exits.
- **Recovery still runs at every start** (0033, 0034), so a daemon that was killed outright leaves nothing that the next one does not clean up.
- **Tests and smoke tests use their own data folder,** so each gets its own daemon and never meets a person's real one.

## Alternatives rejected

- **Keep the daemon tied to the app, and resume sessions on the next start.** Simpler, but closing the window would interrupt every agent mid-turn, and the exit criterion would hold only for idle sessions.
- **Run the daemon as an operating system service** (launch agent, systemd unit, Windows service). It would always be available, but needs installation steps on each platform, and runs even when the person is not using the tool.

## Revisit when

The idle period proves wrong in daily use, or cloud environments in Phase 9 need a daemon that is always on.
