import assert from "node:assert/strict";
import { test } from "node:test";
import type { Session } from "@senta/protocol";
import type { Subagent } from "@senta/protocol";
import {
  baseName,
  subagentLabel,
  subagentRows,
  sessionLabel,
  sessionState,
  tileColour,
} from "./sessions.ts";

function session(changes: Partial<Session> = {}): Session {
  return {
    id: "a1b2c3d4e5f6",
    agent: "claude",
    project: "/work/shop",
    base: "HEAD",
    busy: false,
    active: true,
    forkedFrom: null,
    title: null,
    preview: { type: "stopped" },
    asks: [],
    subagents: [],
    snapshots: [{ id: "s0", label: "start", kept: null, promoted: null }],
    ...changes,
  };
}

await test("a session's state puts what waits for the person first, then a running turn, then a failed preview", () => {
  assert.equal(sessionState(session()), "ready");
  const ask = {
    id: "0",
    subagent: null,
    title: "npm test",
    detail: null,
    outside: [],
    options: [],
  };
  assert.equal(sessionState(session({ busy: true, asks: [ask] })), "blocked");
  assert.equal(sessionState(session({ active: false })), "stopped");
  assert.equal(
    sessionState(session({ preview: { type: "failed", reason: "x" } })),
    "failed",
  );
  assert.equal(
    sessionState(
      session({ busy: true, preview: { type: "failed", reason: "x" } }),
    ),
    "working",
  );
});

await test("a session is named by what it is about, else its newest kept point", () => {
  assert.equal(sessionLabel(session()), "New session");
  assert.equal(
    sessionLabel(
      session({
        title: "Fix the header",
        snapshots: [{ id: "s0", label: "start", kept: "kept", promoted: null }],
      }),
    ),
    "Fix the header",
  );
  assert.equal(
    sessionLabel(
      session({
        snapshots: [
          { id: "s0", label: "start", kept: "first", promoted: null },
          { id: "s1", label: "turn 1", kept: "newest", promoted: null },
          { id: "s2", label: "turn 2", kept: null, promoted: null },
        ],
      }),
    ),
    "newest",
  );
});

await test("paths are named by their last part, with either separator", () => {
  assert.equal(baseName("/work/shop/"), "shop");
  assert.equal(baseName("C:\\work\\shop"), "shop");
});

await test("a project keeps its tile colour", () => {
  assert.equal(tileColour("/work/shop"), tileColour("/work/shop"));
  assert.match(tileColour("/anything"), /^#[0-9a-f]{6}$/);
});

await test("sub-agents nest under the one that started them, and a closed session shows only work", () => {
  const sub = (
    id: string,
    parent: string | null,
    state: Subagent["state"] = "idle",
  ): Subagent => ({ id, parent, title: id, description: null, state });
  const nested = session({
    subagents: [
      sub("helper", null),
      sub("reader", "helper", "working"),
      sub("writer", null),
      sub("stray", "never-announced", "blocked"),
    ],
  });
  const shape = (all: boolean) =>
    subagentRows(nested, all).map((row) => [row.subagent.id, row.depth]);
  assert.deepEqual(shape(true), [
    ["helper", 0],
    ["reader", 1],
    ["writer", 0],
    ["stray", 0],
  ]);
  assert.deepEqual(
    shape(false),
    [
      ["helper", 0],
      ["reader", 1],
      ["stray", 0],
    ],
    "idle ones go, unless one they started still works",
  );
  assert.equal(
    subagentLabel({ ...sub("x", null), title: null, description: "Find it" }),
    "Find it",
  );
});
