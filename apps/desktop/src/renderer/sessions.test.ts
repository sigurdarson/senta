import assert from "node:assert/strict";
import { test } from "node:test";
import type { Session } from "@senta/protocol";
import {
  baseName,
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
    subagents: [],
    snapshots: [{ id: "s0", label: "start", kept: null, promoted: null }],
    ...changes,
  };
}

await test("a session's state puts a running turn first, then a failed preview", () => {
  assert.equal(sessionState(session()), "ready");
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
