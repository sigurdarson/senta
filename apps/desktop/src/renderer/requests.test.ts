import assert from "node:assert/strict";
import { test } from "node:test";
import type { ClientMessage, Session } from "@senta/protocol";
import { Requests } from "./requests.ts";

function recorded(): { requests: Requests; sent: ClientMessage[] } {
  const sent: ClientMessage[] = [];
  const requests = new Requests((make) => {
    sent.push(make(sent.length + 1));
    return sent.length;
  });
  return { requests, sent };
}

function session(...snapshots: string[]): Session {
  return {
    id: "s1",
    agent: "fake",
    project: "/p",
    base: "HEAD",
    busy: false,
    active: true,
    forkedFrom: null,
    title: null,
    preview: { type: "stopped" },
    asks: [],
    subagents: [],
    snapshots: snapshots.map((id) => ({
      id,
      label: id,
      kept: null,
      promoted: null,
    })),
  };
}

await test("a session prepared early is not asked for again when it opens", () => {
  const { requests, sent } = recorded();
  requests.prepare(session("a", "b"));
  assert.deepEqual(
    sent.map((message) => message.type),
    ["history", "changes"],
  );
  requests.prepare(session("a", "b"));
  requests.history("s1");
  assert.equal(requests.changes("s1", "a", "b"), 2, "the request already sent");
  assert.equal(sent.length, 2);

  requests.prepare(session("a", "b", "c"));
  assert.deepEqual(
    sent.slice(2),
    [{ type: "changes", request: 3, session: "s1", from: "a", to: "c" }],
    "a new snapshot makes for new changes, and the same earlier turns",
  );
});

await test("only the last changes asked for count, as the view keeps one range", () => {
  const { requests, sent } = recorded();
  requests.changes("s1", "a", "b");
  requests.changes("s1", "b", "c");
  assert.ok(requests.overtaken("s1", 1), "its answer may still come, too late");
  assert.ok(!requests.overtaken("s1", 2));
  requests.changes("s1", "a", "b");
  assert.equal(sent.length, 3);
});

await test("what the daemon refused can be asked for again", () => {
  const { requests, sent } = recorded();
  requests.prepare(session("a", "b"));
  requests.refused(1);
  requests.refused(2);
  requests.prepare(session("a", "b"));
  assert.equal(sent.length, 4);
});
