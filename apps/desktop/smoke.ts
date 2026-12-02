// Runs the smoke test with a temporary data folder, and removes the folder once Electron has fully
// exited. Chromium writes to its data folder while shutting down, so only a process that outlives the
// app can clean up after it.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const electronCli = createRequire(import.meta.url).resolve("electron/cli.js");
const dataDir = mkdtempSync(join(tmpdir(), "senta-smoke-"));

const child = spawn(
  process.execPath,
  [
    electronCli,
    import.meta.dirname,
    "--smoke-test",
    `--smoke-test-data=${dataDir}`,
  ],
  { stdio: "inherit" },
);
const code = await new Promise<number>((resolve) => {
  child.once("exit", (exitCode) => {
    resolve(exitCode ?? 1);
  });
});
rmSync(dataDir, { recursive: true, force: true });
process.exitCode = code;
