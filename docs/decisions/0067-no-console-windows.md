# 0067 Programs the daemon starts open no console window

Status: accepted, 2026-12-22

## Context

The app starts the daemon detached, so it outlives the app (0041). On Windows a detached process has no console, and Windows opens a new console window for every command-line program such a process runs. The daemon runs git often, and also runs agents, setup steps and development servers.

Measuring the time to open a session showed the cost. The daemon took 935 to 969 ms on Windows to work out a session's changes, which is four runs of git, and 11 to 16 ms on Linux. A spike on the same Windows machines ran each of those git commands 15 times, from a parent started the way the app starts the daemon. With a window, the middle run took 167 to 205 ms depending on the command. Without one it took 62 to 69 ms.

## Decision

Every program the daemon starts is told to open no window. It gets a console nobody sees, which the programs it starts share. Commands are made in one place, inside the platform boundary, and a check rejects a command made anywhere else in the daemon's code. Terminals are not affected: they have a pseudo-console of their own (0052).

## Alternatives rejected

- **Starting programs detached, with no console at all.** Slightly faster for git in the spike, 49 to 67 ms, but a program that starts others would then have the same problem as the daemon.
- **Giving the daemon one hidden console to share.** The app cannot start a process that both outlives it and has a console, and making one from inside the daemon needs unsafe code.
- **A higher time limit on Windows.** The time was real, and people would wait it.

## Revisit when

Git is no longer run as a program, or a tool needs a visible console.
