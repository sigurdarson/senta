import assert from "node:assert/strict";
import { test } from "node:test";
import { notices } from "./notices.ts";

await test("a repeated problem is one notice, moved to the newest, and dismissed ones go", () => {
  const problems = [
    { request: 1, reason: "git diff failed" },
    { request: 2, reason: "no such session" },
    { request: 3, reason: "git diff failed" },
  ];
  assert.deepEqual(notices(problems, new Set()), [
    { reason: "no such session", requests: [2] },
    { reason: "git diff failed", requests: [1, 3] },
  ]);
  assert.deepEqual(notices(problems, new Set([1, 3])), [
    { reason: "no such session", requests: [2] },
  ]);
  assert.deepEqual(
    notices(
      [...problems, { request: 4, reason: "git diff failed" }],
      new Set([1, 3]),
    ),
    [
      { reason: "no such session", requests: [2] },
      { reason: "git diff failed", requests: [4] },
    ],
    "the same problem again, after dismissing it, shows again",
  );
});
