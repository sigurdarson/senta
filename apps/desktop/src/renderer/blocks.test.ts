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
