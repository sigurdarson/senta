# 0063 A turn's changes in the chat

Status: accepted, 2026-12-18. Part of 0060.

## Context

The reference layout shows what each turn changed where the turn ended, in the chat, with what can be done with that point: keep it, restore to it, fork from it. Until now a turn's changes were only reachable through the right panel, by picking two snapshots by label. The chat could not tell which snapshot a turn took. A turn that changes nothing takes none, restores and keeps add snapshots between turns, and labels are words for people, not something to match on.

## Decision

- **The daemon records the end of every turn in its transcript,** after the turn's snapshot is announced. If the turn changed files, the entry names the snapshot before the turn, the one it took, and each file changed with its lines added and removed. Patches are left out and asked for when read, so a long session's transcript stays small. Paths are redacted like the rest of the transcript (0045).
- **The chat shows a card where a turn that changed files ended.** It lists the files, up to five. Clicking it opens exactly that turn's change in the right panel, bringing the Changes tab forward. Its actions use the existing requests: keep with a name, restore to here, and fork from here. A card for the newest point offers no restore, since nothing would change.
- **Sub-agents have no turns of their own,** so their transcripts show no cards.

## Alternatives rejected

- **Matching prompts to snapshots labelled "turn N" in the client.** It breaks with turns that change nothing, with restores, and with any change to the labels.
- **Asking the daemon for each turn's changes as the chat draws it.** One request per turn on every load, for a summary the daemon already knows when the turn ends.
- **Including the patches in the entry.** A session's transcript is sent whole to a client that opens it; large changes would make that slow, and the patch is only needed once someone reads it.

## Revisit when

Restores and keeps should appear in the chat as well, or a turn's outcome should be kept with it for later reading.
