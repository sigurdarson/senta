import assert from "node:assert/strict";
import { test } from "node:test";
import {
  checkBranchName,
  checkCommitMessage,
  checkMergeable,
  checkPushedRefs,
  checkTitle,
} from "./conventions.ts";

const SHA = "a".repeat(40);
const ZERO = "0".repeat(40);

await test("checkBranchName: accepts every type with a hyphenated purpose", () => {
  for (const name of [
    "feat/canvas",
    "fix/port-cleanup",
    "chore/bump-node",
    "docs/git-conventions",
    "refactor/x",
    "test/fixture-2",
    "ci/local-hooks",
    "spike/environment-recipe",
  ]) {
    assert.deepEqual(checkBranchName(name), [], name);
  }
});

await test("checkBranchName: rejects names outside the convention", () => {
  for (const name of [
    "sigurdarson/zetm3",
    "feature/canvas",
    "feat/Canvas",
    "feat/canvas_zoom",
    "feat/canvas/zoom",
    "feat/",
    "feat/-x",
    "feat/x-",
    "canvas",
  ]) {
    assert.equal(checkBranchName(name).length, 1, name);
  }
});

await test("checkBranchName: rejects work on main", () => {
  assert.match(checkBranchName("main")[0] ?? "", /pull requests/);
});

await test("checkTitle: accepts a short imperative title", () => {
  assert.deepEqual(checkTitle("Add local git hooks"), []);
});

await test("checkTitle: accepts exactly 72 characters and rejects 73", () => {
  assert.deepEqual(checkTitle("A".repeat(72)), []);
  assert.equal(checkTitle("A".repeat(73)).length, 1);
});

await test("checkTitle: rejects a type prefix, a lowercase start, a trailing period, and an empty title", () => {
  assert.match(checkTitle("feat: add hooks").join(), /type prefix/);
  assert.match(checkTitle("fix(daemon)!: stop leaks").join(), /type prefix/);
  assert.match(checkTitle("add hooks").join(), /capital/);
  assert.match(checkTitle("Add hooks.").join(), /period/);
  assert.match(checkTitle("   ").join(), /empty/);
});

await test("checkTitle: accepts a capital letter outside ASCII", () => {
  assert.deepEqual(checkTitle("Ítarlegri villuboð"), []);
});

await test("checkCommitMessage: checks the subject and ignores comment lines", () => {
  assert.deepEqual(
    checkCommitMessage("# comment\nAdd hooks\n\nBody text.\n# more\n"),
    [],
  );
  assert.match(checkCommitMessage("added hooks\n").join(), /capital/);
});

await test("checkCommitMessage: requires a blank line after the subject", () => {
  assert.match(
    checkCommitMessage("Add hooks\nBody text.\n").join(),
    /blank line/,
  );
});

await test("checkCommitMessage: accepts Windows line endings", () => {
  assert.deepEqual(checkCommitMessage("Add hooks\r\n\r\nBody.\r\n"), []);
});

await test("checkCommitMessage: uses the configured comment character", () => {
  assert.deepEqual(checkCommitMessage("; note\nAdd hooks\n", ";"), []);
});

await test("checkCommitMessage: leaves messages git generates alone", () => {
  for (const subject of [
    "Merge branch 'main' into feat/canvas",
    'Revert "Add hooks"',
    "fixup! Add hooks",
    "squash! Add hooks",
    "amend! Add hooks",
  ]) {
    assert.deepEqual(checkCommitMessage(`${subject}\n`), [], subject);
  }
});

await test("checkCommitMessage: rejects an empty message", () => {
  assert.match(checkCommitMessage("# only a comment\n\n").join(), /empty/);
});

await test("checkPushedRefs: checks the remote branch name", () => {
  assert.deepEqual(
    checkPushedRefs(`refs/heads/x ${SHA} refs/heads/ci/local-hooks ${ZERO}\n`),
    [],
  );
  assert.equal(
    checkPushedRefs(`refs/heads/x ${SHA} refs/heads/wip ${ZERO}\n`).length,
    1,
  );
});

await test("checkPushedRefs: rejects pushing to main", () => {
  assert.match(
    checkPushedRefs(`refs/heads/ci/x ${SHA} refs/heads/main ${SHA}\n`).join(),
    /pull requests/,
  );
});

await test("checkPushedRefs: ignores tags and deletions", () => {
  assert.deepEqual(
    checkPushedRefs(
      `refs/tags/v1 ${SHA} refs/tags/v1 ${ZERO}\n(delete) ${ZERO} refs/heads/old_name ${SHA}\n`,
    ),
    [],
  );
});

await test("checkPushedRefs: checks every line", () => {
  const input = `refs/heads/a ${SHA} refs/heads/feat/a ${ZERO}\nrefs/heads/b ${SHA} refs/heads/b ${ZERO}\nrefs/heads/c ${SHA} refs/heads/c ${ZERO}\n`;
  assert.equal(checkPushedRefs(input).length, 2);
});

await test("checkMergeable: spike branches can never merge, others can", () => {
  assert.match(
    checkMergeable("spike/environment-recipe").join(),
    /never merged/,
  );
  assert.deepEqual(checkMergeable("feat/canvas"), []);
  assert.deepEqual(checkMergeable("docs/spike-findings"), []);
});
