# 0052 Terminals in a session's copy

Status: accepted, 2026-12-05

## Context

Phase 4 asks for a terminal: a person working beside an agent needs a shell in the same copy, to run tests, start things and look around. The interface should feel like Herdr or Conductor, with terminals as tabs beside the agent. A real terminal needs a pseudo-terminal on macOS and Linux and ConPTY on Windows, which takes unsafe code the project does not allow itself to write. The daemon owns all processes (0001), and the agent stays a transcript rather than its own terminal program (0040).

## Decision

- **Terminals are the daemon's, one or more per session, in the session's copy.** They keep running when the window closes, as the daemon does (0041), and every client sees them. The window shows them as tabs beside the agent's transcript, drawn by xterm.js; it only passes on what is typed and the size it has.
- **The shell is the person's own,** started as a login shell on macOS and Linux so it has their setup, and the platform's command shell on Windows.
- **Pseudo-terminals come from `portable-pty`,** WezTerm's library, for all three platforms. It is the most used library for this, under the MIT licence, with about twenty crates. Its last release is from February 2025; it is stable rather than abandoned, and if it stops working the alternative is a small library per platform.
- **A terminal is supervised like any process tree** (0034): recorded while it runs, so a crashed daemon's terminals are stopped on the next start; marked, so what it starts can be found; and closing it hangs up its shell, kills it if it does not exit, and stops what it started, including jobs the shell moved to process groups of their own and programs that ignore the hangup.
- **What a terminal prints is never stored or logged, and not redacted.** It goes to clients as it comes, and the most recent part is kept in memory only, so a client opening the terminal later sees where it is. Redacting would break what the terminal draws, and a terminal shows what its programs print, as any terminal window does.
- **Terminals do not keep the daemon from stopping when idle,** like previews (0049), and the daemon stops them when it stops.
- **The page allows inline styles,** because xterm.js sets its dimensions and theme through style elements and offers no way to mark them. Scripts stay restricted to the app's own, and the page renders no untrusted markup, so this does not let a page run code.

## Alternatives rejected

- **The agent's own terminal program instead of a transcript.** Simpler to look at, but it would drop per-turn snapshots, the permission rule and redaction (decided with the person on 2026-12-05).
- **A pseudo-terminal library for macOS and Linux only.** Smaller and more recently released, but terminals would not work on Windows.
- **`ghostty-web` to draw terminals.** Ghostty's engine in WebAssembly, but not at version 1, which rules it out for anything that ships.
- **Our own pseudo-terminal code.** It needs unsafe code, which the project does not write.

## Revisit when

`portable-pty` stops building or misbehaves on a platform, terminals need to survive a daemon restart, or `ghostty-web` reaches a stable release.
