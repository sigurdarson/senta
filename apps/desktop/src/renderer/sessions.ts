// How sessions are named, grouped and shown in lists, from what the daemon says about them.

import type { Session } from "@senta/protocol";

/** A session's state, as its dot shows it. */
export type SessionState = "working" | "ready" | "stopped" | "failed";

export function sessionState(session: Session): SessionState {
  if (session.busy) {
    return "working";
  }
  if (session.preview.type === "failed") {
    return "failed";
  }
  return session.active ? "ready" : "stopped";
}

/** The last part of a path, whichever separator it uses. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter((part) => part !== "");
  return parts.at(-1) ?? path;
}

/**
 * How a session is named in lists: what it is about, as the agent named it or as its first prompt
 * began; otherwise its newest kept point; otherwise as new.
 */
export function sessionLabel(session: Session): string {
  if (session.title !== null) {
    return session.title;
  }
  const kept = [...session.snapshots].reverse().find((s) => s.kept !== null);
  return kept?.kept ?? "New session";
}

/** Strong colours for project tiles, picked from the project's path so each keeps its own. */
const TILES = [
  "#c8653a",
  "#7461e0",
  "#3f74d9",
  "#2f8f55",
  "#c24f84",
  "#1b8a7e",
];

export function tileColour(path: string): string {
  let hash = 0;
  for (const character of path) {
    hash = (hash * 31 + (character.codePointAt(0) ?? 0)) >>> 0;
  }
  return TILES[hash % TILES.length] ?? "#c8653a";
}
