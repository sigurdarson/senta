import assert from "node:assert/strict";
import { test } from "node:test";
import { median, overBudget } from "./budgets.ts";

const budget = { startupMs: 600, memoryMb: 512, openMs: 300 };

await test("a measurement within budget passes", () => {
  assert.deepEqual(
    overBudget({ startupMs: 600, memoryMb: 512, openMs: 300 }, budget),
    [],
  );
});

await test("slow startup, high memory and slow opening are each reported", () => {
  const problems = overBudget(
    { startupMs: 601, memoryMb: 513, openMs: 301 },
    budget,
  );
  assert.equal(problems.length, 3);
  assert.match(problems.join(), /601 ms, over the budget of 600 ms/);
  assert.match(problems.join(), /513 MB, over the budget of 512 MB/);
  assert.match(problems.join(), /301 ms, over the budget of 300 ms/);
});

await test("the median ignores one slow outlier but follows a real slowdown", () => {
  assert.equal(median([250, 1528, 260]), 260);
  assert.equal(median([900, 950, 1000]), 950);
  assert.equal(median([1, 2, 3, 4]), 2.5);
  assert.ok(Number.isNaN(median([])));
});
