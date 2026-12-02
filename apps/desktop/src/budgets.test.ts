import assert from "node:assert/strict";
import { test } from "node:test";
import { overBudget } from "./budgets.ts";

const budget = { startupMs: 600, memoryMb: 512 };

await test("a measurement within budget passes", () => {
  assert.deepEqual(overBudget({ startupMs: 600, memoryMb: 512 }, budget), []);
});

await test("slow startup and high memory are each reported", () => {
  const problems = overBudget({ startupMs: 601, memoryMb: 513 }, budget);
  assert.equal(problems.length, 2);
  assert.match(problems.join(), /601 ms, over the budget of 600 ms/);
  assert.match(problems.join(), /513 MB, over the budget of 512 MB/);
});
