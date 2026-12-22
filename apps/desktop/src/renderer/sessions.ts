// How sessions are named, grouped and shown in lists, from what the daemon says about them.

import type { Session, Subagent, SubagentState } from "@senta/protocol";

/** A session's state, as its dot shows it. */
export type SessionState =
  /** Its agent waits for the person to allow something. */
  "blocked" | "working" | "ready" | "stopped" | "failed";

export function sessionState(session: Session): SessionState {
  if (session.asks.length > 0) {
    return "blocked";
  }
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

/** A sub-agent as a list shows it: nested under the one that started it. */
export interface SubagentRow {
  readonly subagent: Subagent;
  /** How many sub-agents up its line goes before the session's own agent: 0 for its own. */
  readonly depth: number;
}

/** Sub-agents whose work is not over. */
const ACTIVE: readonly SubagentState[] = ["working", "blocked"];

/**
 * A session's sub-agents in tree order, each after the one that started it. With `all` false, only
 * those still at work, and the ones that started them, so a list stays short while a session is
 * not open.
 */
export function subagentRows(session: Session, all: boolean): SubagentRow[] {
  const known = new Set(session.subagents.map((subagent) => subagent.id));
  const children = new Map<string | null, Subagent[]>();
  for (const subagent of session.subagents) {
    // One whose parent was never announced is shown as the session's own.
    const parent =
      subagent.parent !== null && known.has(subagent.parent)
        ? subagent.parent
        : null;
    children.set(parent, [...(children.get(parent) ?? []), subagent]);
  }
  const active = (subagent: Subagent): boolean =>
    ACTIVE.includes(subagent.state) ||
    (children.get(subagent.id) ?? []).some(active);
  const rows: SubagentRow[] = [];
  const walk = (parent: string | null, depth: number): void => {
    for (const subagent of children.get(parent) ?? []) {
      if (all || active(subagent)) {
        rows.push({ subagent, depth });
        walk(subagent.id, depth + 1);
      }
    }
  };
  walk(null, 0);
  return rows;
}

/** How a sub-agent is named: as the agent titled it, or by what it was asked to do. */
export function subagentLabel(subagent: Subagent): string {
  return subagent.title ?? subagent.description ?? "Sub-agent";
}
