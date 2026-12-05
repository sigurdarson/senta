# 0045 Transcripts, redacted at the source

Status: accepted, 2026-12-04

## Context

Agents read files and run commands, and what they report can contain a person's environment values: an API key read from an environment file, or printed by a command. The rule is that such values are never written to logs, transcripts or snapshots. Sessions must survive an interface restart, so a transcript has to be kept, not only streamed (0043).

## Decision

- **Every transcript entry is redacted in one place, before it goes anywhere.** Clients and the transcript file only ever receive what has passed through it, so no path can skip redaction.
- **The secrets are values the daemon can know:** the values in the project's and the copy's environment files, and the values of the daemon's own environment variables whose names say they are secret, such as those containing `KEY`, `TOKEN`, `SECRET` or `PASSWORD`. Values shorter than six characters are not treated as secrets, so ordinary words and port numbers stay readable. Each is replaced with a fixed marker.
- **Streamed text is redacted across its parts.** An agent streams its reply in pieces, and a secret can be split between two. The end of the text that could be the start of a secret is held back until the next piece, or the end of the stream, shows whether it is one. The person sees text slightly later only when it looks like the start of a secret.
- **A session's transcript is kept as a file of redacted entries,** readable by its owner only, and removed with its copy. A client that connects later asks for it; each live entry carries its place in the transcript, so a client can join the history and the live stream without gaps or repeats.
- **Prompts, tool titles, permission requests and failure reasons are redacted too,** not only the agent's replies.

## Alternatives rejected

- **Recognising secrets by their shape,** such as known key prefixes or high-entropy strings. It catches values the daemon was never told about, but misses many and mangles ordinary text. It can be added later as a second layer.
- **Redacting when the transcript is shown rather than when it is stored.** The stored file would then hold the secrets.
- **Not keeping transcripts.** Sessions would not survive an interface restart.

## Revisit when

A secret reaches a transcript in practice by a route this misses; output from development servers is shown, which needs the same treatment; or transcripts need to sync, in Phase 9.
