// Git hooks run with variables such as GIT_DIR pointing at this repository. Code that runs git, and
// its tests, must not let those leak in, or git commands meant for a temporary repository act on
// this one instead (this happened once: tests rewrote the repository's config). This runs the copy
// tests with GIT_DIR pointing at a decoy repository and checks the decoy is untouched.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

const root = resolve(import.meta.dirname, "..", "..");

await test(
  "git commands in the copy tests ignore a leaked GIT_DIR",
  { timeout: 300_000 },
  () => {
    const decoy = mkdtempSync(join(tmpdir(), "senta-git-decoy-"));
    try {
      execFileSync("git", ["init", "--quiet", decoy]);
      const config = join(decoy, ".git", "config");
      const before = readFileSync(config, "utf8");
      const env = {
        ...process.env,
        GIT_DIR: join(decoy, ".git"),
        GIT_WORK_TREE: decoy,
        GIT_INDEX_FILE: join(decoy, ".git", "index"),
      };
      // Output is kept, so a failing Rust test is named in this test's failure message.
      const run = spawnSync(
        "cargo",
        // The library tests hold the copy tests. They are chosen from the whole workspace, as the
        // Rust tests that run next are, because cargo builds a package's dependencies with other
        // features when it is chosen alone, and then compiles them again for that next run.
        [
          "test",
          "--quiet",
          "--locked",
          "--workspace",
          "--exclude",
          "exit-test",
          "--lib",
        ],
        { cwd: root, env, encoding: "utf8" },
      );
      assert.equal(
        run.status,
        0,
        `the copy tests failed:\n${run.stdout}\n${run.stderr}`,
      );
      assert.equal(
        readFileSync(config, "utf8"),
        before,
        "the decoy repository's config changed",
      );
      const worktrees = execFileSync("git", ["-C", decoy, "worktree", "list"], {
        encoding: "utf8",
        env: { ...process.env, GIT_DIR: undefined },
      });
      assert.equal(
        worktrees.trim().split("\n").length,
        1,
        `worktrees were added to the decoy:\n${worktrees}`,
      );
    } finally {
      rmSync(decoy, { recursive: true, force: true });
    }
  },
);
