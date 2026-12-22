import assert from "node:assert/strict";
import { test } from "node:test";
import type { DaemonMessage, Session } from "@senta/protocol";
import { apply, initial, type View } from "./view.ts";

function session(id: string, changes: Partial<Session> = {}): Session {
  return {
    id,
    agent: "fake",
    project: "/project",
    base: "HEAD",
    busy: false,
    active: true,
    forkedFrom: null,
    title: null,
    preview: { type: "stopped" },
    asks: [],
    subagents: [],
    snapshots: [{ id: `${id}-0`, label: "start", kept: null, promoted: null }],
    ...changes,
  };
}

function after(...messages: DaemonMessage[]): View {
  return messages.reduce(apply, initial);
}

await test("a connection shows what the daemon has, then follows its sessions", () => {
  const view = after(
    { type: "welcome", protocolVersion: 1, daemonVersion: "0.0.0" },
    {
      type: "state",
      agents: ["claude"],
      sessions: [session("a")],
      terminals: [],
    },
    { type: "sessionStarted", request: 1, session: session("b") },
    { type: "sessionChanged", session: session("a", { active: false }) },
    { type: "sessionEnded", session: "b", reason: "discarded" },
  );
  assert.deepEqual(view.connection, {
    state: "connected",
    daemonVersion: "0.0.0",
  });
  assert.deepEqual(view.agents, ["claude"]);
  assert.deepEqual(view.sessions, [session("a", { active: false })]);
});

await test("a turn is busy from its prompt until it ends, and its snapshot is added", () => {
  const started = after(
    { type: "state", agents: [], sessions: [session("a")], terminals: [] },
    {
      type: "transcript",
      session: "a",
      index: 0,
      entry: { type: "prompt", text: "go" },
    },
  );
  assert.equal(started.sessions[0]?.busy, true);
  const ended = [
    {
      type: "snapshot",
      session: "a",
      snapshot: { id: "a-1", label: "turn 1", kept: null, promoted: null },
    },
    { type: "turnEnded", session: "a", outcome: { type: "completed" } },
  ] satisfies DaemonMessage[];
  const done = ended.reduce(apply, started);
  assert.deepEqual(
    done.sessions.map((s) => ({
      busy: s.busy,
      labels: s.snapshots.map((snapshot) => snapshot.label),
    })),
    [{ busy: false, labels: ["start", "turn 1"] }],
  );
});

await test("only the latest few problems are kept", () => {
  const failures: DaemonMessage[] = Array.from({ length: 7 }, (_, i) => ({
    type: "failed",
    request: i,
    reason: `reason ${String(i)}`,
  }));
  const view = after(...failures);
  assert.deepEqual(
    view.problems.map((p) => p.request),
    [2, 3, 4, 5, 6],
  );
});

await test("a refused connection says why", () => {
  const view = after({ type: "rejected", reason: { type: "invalidToken" } });
  assert.deepEqual(view.connection, {
    state: "failed",
    reason: "the daemon refused the connection: invalidToken",
  });
});

await test("a transcript is assembled from live entries and the history, in any order", () => {
  const view = after(
    { type: "state", agents: [], sessions: [session("a")], terminals: [] },
    {
      type: "transcript",
      session: "a",
      index: 2,
      entry: { type: "agentText", text: "live" },
    },
    {
      type: "history",
      request: 1,
      session: "a",
      entries: [
        { type: "prompt", text: "go" },
        { type: "agentText", text: "from history" },
        { type: "agentText", text: "stale copy of live" },
      ],
    },
    { type: "turnEnded", session: "a", outcome: { type: "cancelled" } },
  );
  assert.deepEqual(view.transcripts["a"], [
    { type: "prompt", text: "go" },
    { type: "agentText", text: "from history" },
    { type: "agentText", text: "live" },
  ]);
  assert.deepEqual(view.outcomes["a"], { type: "cancelled" });
  const gone = apply(view, {
    type: "sessionEnded",
    session: "a",
    reason: "discarded",
  });
  assert.equal(gone.transcripts["a"], undefined);
  assert.equal(gone.outcomes["a"], undefined);
});

await test("the latest changes asked for are kept per session, and go with it", () => {
  const view = after(
    { type: "state", agents: [], sessions: [session("a")], terminals: [] },
    {
      type: "changes",
      request: 1,
      session: "a",
      from: "a-0",
      to: "a-1",
      files: [
        {
          path: "x.txt",
          oldPath: null,
          kind: "added",
          additions: 1,
          deletions: 0,
          binary: false,
          patch: "+x",
          truncated: false,
        },
      ],
    },
  );
  assert.deepEqual(
    view.changes["a"]?.files.map((file) => file.path),
    ["x.txt"],
  );
  const gone = apply(view, {
    type: "sessionEnded",
    session: "a",
    reason: "discarded",
  });
  assert.equal(gone.changes["a"], undefined);
});

await test("terminals are listed as they open and close", () => {
  const view = after(
    {
      type: "state",
      agents: [],
      sessions: [session("a")],
      terminals: [{ id: "t1", session: "a" }],
    },
    {
      type: "terminalOpened",
      request: 1,
      terminal: { id: "t2", session: "a" },
    },
    {
      type: "terminalOpened",
      request: 1,
      terminal: { id: "t2", session: "a" },
    },
    { type: "terminalClosed", terminal: "t1", session: "a" },
  );
  assert.deepEqual(view.terminals, [{ id: "t2", session: "a" }]);
});
