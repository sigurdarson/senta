import assert from "node:assert/strict";
import { test } from "node:test";
import type { TranscriptEntry } from "@senta/protocol";
import { blocks } from "./blocks.ts";

await test("streamed parts join into whole replies, and tool calls show their latest state", () => {
  const entries: (TranscriptEntry | undefined)[] = [
    { type: "prompt", text: "add a button" },
    { type: "agentThought", text: "I will " },
    { type: "agentThought", text: "edit App.tsx" },
    { type: "agentText", text: "Adding " },
    undefined,
    { type: "agentText", text: "it now." },
    { type: "toolCall", id: "t1", title: "Edit App.tsx", status: "pending" },
    {
      type: "permission",
      toolCall: "t1",
      title: "Edit App.tsx",
      allowed: true,
    },
    { type: "toolCallUpdate", id: "t1", title: null, status: "completed" },
    { type: "agentText", text: "Done." },
  ];
  assert.deepEqual(blocks(entries), [
    { kind: "prompt", text: "add a button" },
    { kind: "thought", text: "I will edit App.tsx" },
    { kind: "reply", text: "Adding it now." },
    {
      kind: "tool",
      id: "t1",
      title: "Edit App.tsx",
      status: "completed",
      allowed: true,
    },
    { kind: "reply", text: "Done." },
  ]);
});

await test("a permission for a tool call not shown stands on its own", () => {
  assert.deepEqual(
    blocks([
      { type: "permission", toolCall: "x", title: null, allowed: false },
    ]),
    [{ kind: "permission", title: "a tool", allowed: false }],
  );
});

await test("an update for a tool call not yet seen is ignored", () => {
  assert.deepEqual(
    blocks([
      { type: "toolCallUpdate", id: "x", title: "Run", status: "failed" },
    ]),
    [],
  );
});

await test("each agent's transcript holds only its own work, interleaved as it was", () => {
  const helper = (entry: TranscriptEntry): TranscriptEntry => ({
    type: "fromSubagent",
    subagent: "helper",
    entry,
  });
  const entries: TranscriptEntry[] = [
    { type: "prompt", text: "look it up" },
    {
      type: "subagent",
      id: "helper",
      title: "Helper",
      description: "find the docs",
    },
    { type: "agentText", text: "Asking " },
    helper({ type: "agentText", text: "Reading " }),
    { type: "agentText", text: "a helper." },
    helper({
      type: "toolCall",
      id: "t1",
      title: "Read a.md",
      status: "pending",
    }),
    helper({ type: "agentText", text: "the docs." }),
    helper({ type: "subagent", id: "reader", title: null, description: null }),
    {
      type: "fromSubagent",
      subagent: "reader",
      entry: { type: "agentText", text: "deep" },
    },
  ];
  assert.deepEqual(blocks(entries), [
    { kind: "prompt", text: "look it up" },
    {
      kind: "subagent",
      id: "helper",
      title: "Helper",
      description: "find the docs",
    },
    { kind: "reply", text: "Asking a helper." },
  ]);
  assert.deepEqual(blocks(entries, "helper"), [
    { kind: "reply", text: "Reading " },
    {
      kind: "tool",
      id: "t1",
      title: "Read a.md",
      status: "pending",
      allowed: undefined,
    },
    { kind: "reply", text: "the docs." },
    { kind: "subagent", id: "reader", title: null, description: null },
  ]);
  assert.deepEqual(blocks(entries, "reader"), [
    { kind: "reply", text: "deep" },
  ]);
});

await test("a turn that changed files ends with its changes, in the session's own transcript only", () => {
  const changes = {
    from: "a1",
    to: "b2",
    files: [
      {
        path: "src/home.ts",
        kind: "modified" as const,
        additions: 2,
        deletions: 1,
      },
    ],
  };
  const entries: TranscriptEntry[] = [
    { type: "prompt", text: "say hello" },
    { type: "agentText", text: "hello" },
    { type: "turnEnd", changes: null },
    { type: "prompt", text: "edit home" },
    { type: "turnEnd", changes },
  ];
  assert.deepEqual(blocks(entries), [
    { kind: "prompt", text: "say hello" },
    { kind: "reply", text: "hello" },
    { kind: "prompt", text: "edit home" },
    { kind: "changes", changes },
  ]);
  assert.deepEqual(blocks(entries, "helper"), [], "a sub-agent has no turns");
});
