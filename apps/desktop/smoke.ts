// Runs the smoke test: makes a session with the real daemon, then launches the app three times, each
// with its own temporary data folder that is removed once Electron has fully exited, and opens that
// session. Checks the median startup time, memory and time to open the session against the budgets. Every launch must connect and report no errors. The median means one stalled CI machine
// cannot fail the check, while a real regression, which slows every launch, still does (decision 0026).

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import budgets from "./budgets.json" with { type: "json" };
import { median, overBudget, type Measurement } from "./src/budgets.ts";
import { forThisPlatform, platformName } from "./src/platform.ts";
import { seedSession } from "./src/smoke-session.ts";

const LAUNCHES = 3;
// CI sets this on Linux, whose machines have no graphics card. Without it, Chromium usually ran with no
// GPU process but occasionally started a heavy software-rendering one, so memory varied between
// launches. With the GPU disabled it starts a lighter GPU process on every launch (decision 0026).
const DISABLE_GPU = process.env["SENTA_SMOKE_DISABLE_GPU"] === "1";
const RESULT_PREFIX = "smoke result: ";
const electronCli = createRequire(import.meta.url).resolve("electron/cli.js");

function parseResult(line: string): Measurement | undefined {
  const value: unknown = JSON.parse(line.slice(RESULT_PREFIX.length));
  if (
    typeof value === "object" &&
    value !== null &&
    "startupMs" in value &&
    "memoryMb" in value &&
    "openMs" in value &&
    typeof value.startupMs === "number" &&
    typeof value.memoryMb === "number" &&
    typeof value.openMs === "number"
  ) {
    return {
      startupMs: value.startupMs,
      memoryMb: value.memoryMb,
      openMs: value.openMs,
    };
  }
  return undefined;
}

async function launch(daemonData: string): Promise<Measurement | undefined> {
  const dataDir = mkdtempSync(join(tmpdir(), "senta-smoke-"));
  const child = spawn(
    process.execPath,
    [
      electronCli,
      import.meta.dirname,
      "--smoke-test",
      `--smoke-test-data=${dataDir}`,
      `--smoke-test-daemon-data=${daemonData}`,
      ...(DISABLE_GPU ? ["--disable-gpu"] : []),
    ],
    {
      stdio: ["ignore", "pipe", "inherit"],
      env: { ...process.env, SENTA_TIMINGS: "1" },
    },
  );
  let result: Measurement | undefined;
  const exited = new Promise<number>((resolve) => {
    child.once("exit", (exitCode) => {
      resolve(exitCode ?? 1);
    });
  });
  for await (const line of createInterface({ input: child.stdout })) {
    if (line.startsWith(RESULT_PREFIX)) {
      result = parseResult(line);
    } else {
      console.log(line);
    }
  }
  const code = await exited;
  // The daemon outlives the app, so the app stops it at the end of a smoke test. A daemon that
  // stopped removed its connection file; one still there means a daemon may still be running.
  const leftRunning = existsSync(join(daemonData, "daemon.json"));
  if (leftRunning) {
    console.error("smoke test: the daemon's connection file is still there");
  }
  rmSync(dataDir, { recursive: true, force: true });
  return code === 0 && !leftRunning ? result : undefined;
}

/** Launches the app against the session in `daemonData`, and checks the medians. */
async function measure(daemonData: string): Promise<number> {
  const startupBudget = forThisPlatform(budgets.startupMs);
  const openBudget = forThisPlatform(budgets.openMs);
  if (startupBudget === undefined || openBudget === undefined) {
    console.error(`smoke test: no budgets for ${platformName()}`);
    return 1;
  }
  const results: Measurement[] = [];
  for (let run = 1; run <= LAUNCHES; run += 1) {
    const result = await launch(daemonData);
    if (result === undefined) {
      console.error(
        `smoke test: launch ${String(run)} of ${String(LAUNCHES)} failed`,
      );
      return 1;
    }
    results.push(result);
  }
  const measured = {
    startupMs: median(results.map((result) => result.startupMs)),
    memoryMb: median(results.map((result) => result.memoryMb)),
    openMs: median(results.map((result) => result.openMs)),
  };
  console.log(
    `smoke test: median of ${String(LAUNCHES)} launches: startup ${String(measured.startupMs)} ms, memory ${String(measured.memoryMb)} MB, opening a session ${String(measured.openMs)} ms`,
  );
  const problems = overBudget(measured, {
    startupMs: startupBudget,
    memoryMb: budgets.memoryMb,
    openMs: openBudget,
  });
  for (const problem of problems) {
    console.error(`smoke test: over budget: ${problem}`);
  }
  return problems.length === 0 ? 0 : 1;
}

async function main(): Promise<number> {
  const folder = mkdtempSync(join(tmpdir(), "senta-smoke-session-"));
  try {
    const started = performance.now();
    const daemonData = join(folder, "daemon");
    await seedSession(daemonData, join(folder, "project"));
    console.log(
      `smoke test: made the session to open in ${String(Math.round(performance.now() - started))} ms`,
    );
    return await measure(daemonData);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

process.exitCode = await main();
