// The Electron main process. It starts the daemon, opens one window, and holds no state of its own.
// With --smoke-test it opens the window hidden, waits for the page to connect to the daemon, and
// exits 0 on success or 1 on failure. CI uses this to prove the app launches and talks to the daemon.

import { spawn, type ChildProcessByStdio } from "node:child_process";
import { availableParallelism, totalmem } from "node:os";
import { join, normalize, relative, isAbsolute } from "node:path";
import { createInterface } from "node:readline";
import type { Readable, Writable } from "node:stream";
import { pathToFileURL } from "node:url";
import { app, BrowserWindow, ipcMain, net, protocol, session } from "electron";
import type { DaemonReady } from "@senta/protocol";
import { CHANNELS, isConnectionStatus, isPageError } from "./bridge.ts";
import { describeError, startErrorReporting } from "./error-reporting.ts";
import { executableName } from "./platform.ts";

const SCHEME = "app";
const SMOKE_TEST = process.argv.includes("--smoke-test");
const SMOKE_TEST_TIMEOUT_MS = 30_000;
const SMOKE_RESULT_PREFIX = "smoke result: ";

const appRoot = join(import.meta.dirname, "..");
const rendererRoot = join(appRoot, "dist", "renderer");
// Phase 0 runs the daemon cargo built in this repository. Packaging comes later.
const daemonPath = join(
  appRoot,
  "..",
  "..",
  "target",
  "debug",
  executableName("daemon"),
);

// A smoke test must not touch the real app data. smoke.ts passes a temporary folder and removes it.
const smokeTestData = process.argv
  .find((arg) => arg.startsWith("--smoke-test-data="))
  ?.slice("--smoke-test-data=".length);
if (SMOKE_TEST) {
  if (smokeTestData === undefined) {
    console.error(
      "smoke test: run it through smoke.ts, which provides a temporary data folder",
    );
    process.exit(1);
  }
  app.setPath("userData", smokeTestData);
}
const reporter = startErrorReporting();

process.on("uncaughtException", (error) => {
  const { message, stack } = describeError(error);
  reporter.report("main", message, stack);
  console.error(error);
  void finish(1);
});
process.on("unhandledRejection", (reason) => {
  const { message, stack } = describeError(reason);
  reporter.report("main", message, stack);
  console.error(reason);
  void finish(1);
});

protocol.registerSchemesAsPrivileged([
  {
    scheme: SCHEME,
    privileges: { standard: true, secure: true, supportFetchAPI: true },
  },
]);

type Daemon = ChildProcessByStdio<Writable, Readable, null>;

let daemon: Daemon | undefined;
let stopping = false;

function startDaemon(): { process: Daemon; ready: Promise<DaemonReady> } {
  // The daemon exits when its standard input closes, so it cannot outlive this process.
  // A smoke test's daemon keeps its data in the smoke test's temporary folder, never the real one.
  const dataArgs =
    smokeTestData === undefined
      ? []
      : ["--data-dir", join(smokeTestData, "daemon")];
  const child = spawn(
    daemonPath,
    ["--reports-dir", reporter.dir, ...dataArgs],
    {
      stdio: ["pipe", "pipe", "inherit"],
    },
  );
  child.once("exit", (code, signal) => {
    if (stopping) {
      return;
    }
    reporter.report("process", "the daemon exited unexpectedly", undefined, {
      exitCode: code ?? -1,
      signal: signal ?? "none",
    });
    if (SMOKE_TEST) {
      void finish(1);
    }
  });
  const ready = (async (): Promise<DaemonReady> => {
    for await (const line of createInterface({ input: child.stdout })) {
      const parsed: unknown = JSON.parse(line);
      if (
        typeof parsed === "object" &&
        parsed !== null &&
        "port" in parsed &&
        "token" in parsed &&
        typeof parsed.port === "number" &&
        typeof parsed.token === "string"
      ) {
        return { port: parsed.port, token: parsed.token };
      }
      throw new Error("the daemon announced an invalid connection");
    }
    throw new Error("the daemon exited before announcing where to connect");
  })();
  return { process: child, ready };
}

function stopDaemon(child: Daemon | undefined): Promise<void> {
  stopping = true;
  if (child?.exitCode !== null || child.signalCode !== null) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    child.once("exit", () => {
      resolve();
    });
    child.stdin.end();
  });
}

// Serves the bundled page from app:// instead of file://, so the page cannot read arbitrary files.
function serveRenderer(): void {
  protocol.handle(SCHEME, (request) => {
    const path = normalize(
      decodeURIComponent(new URL(request.url).pathname),
    ).replace(/^[/\\]+/, "");
    const file = join(rendererRoot, path);
    const inside = relative(rendererRoot, file);
    if (inside.startsWith("..") || isAbsolute(inside)) {
      return new Response("Not found", { status: 404 });
    }
    return net.fetch(pathToFileURL(file).toString());
  });
}

function lockDown(window: BrowserWindow): void {
  window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
  window.webContents.on("will-navigate", (event) => {
    event.preventDefault();
  });
  // Electron grants every permission request unless told otherwise. Nothing is needed yet.
  session.defaultSession.setPermissionRequestHandler(
    (_contents, _permission, callback) => {
      callback(false);
    },
  );
}

/** Milliseconds since this process started, recorded at each startup phase for the smoke test. */
const phases: [string, number][] = [];
function phase(name: string): void {
  phases.push([name, Math.round(process.uptime() * 1000)]);
}

/** Time since this process started, and the memory all of the app's processes hold right now. */
/** Memory per process type, and the machine's shape, so a change in total memory can be traced. */
function describeMemory(): string {
  const byType = new Map<string, { count: number; kb: number }>();
  for (const metric of app.getAppMetrics()) {
    const entry = byType.get(metric.type) ?? { count: 0, kb: 0 };
    byType.set(metric.type, {
      count: entry.count + 1,
      kb: entry.kb + metric.memory.workingSetSize,
    });
  }
  const processes = [...byType]
    .map(
      ([type, { count, kb }]) =>
        `${type} ×${String(count)} ${String(Math.round(kb / 1024))} MB`,
    )
    .join(", ");
  return `${processes}; machine: ${String(availableParallelism())} CPUs, ${String(Math.round(totalmem() / 1024 ** 3))} GB`;
}

function measure(): { startupMs: number; memoryMb: number } {
  const workingSetKb = app
    .getAppMetrics()
    .reduce((total, metric) => total + metric.memory.workingSetSize, 0);
  return {
    startupMs: Math.round(process.uptime() * 1000),
    memoryMb: Math.round(workingSetKb / 1024),
  };
}

let finishing = false;

/** Stops the daemon and exits. Later calls, for example from errors raised while exiting, do nothing. */
async function finish(code: number): Promise<void> {
  if (finishing) {
    return;
  }
  finishing = true;
  await stopDaemon(daemon);
  // Any error reported during a smoke test fails it.
  if (SMOKE_TEST && reporter.written > 0) {
    console.error(
      `smoke test: ${String(reporter.written)} error report(s) written during the run`,
    );
    app.exit(1);
    return;
  }
  app.exit(code);
}

async function main(): Promise<void> {
  phase("main module loaded");
  await app.whenReady();
  phase("electron ready");
  serveRenderer();

  app.on("render-process-gone", (_event, _contents, details) => {
    reporter.report(
      "process",
      `the page process is gone: ${details.reason}`,
      undefined,
      {
        reason: details.reason,
        exitCode: details.exitCode,
      },
    );
  });
  app.on("child-process-gone", (_event, details) => {
    reporter.report(
      "process",
      `the ${details.type} process is gone: ${details.reason}`,
      undefined,
      {
        type: details.type,
        reason: details.reason,
        exitCode: details.exitCode,
      },
    );
  });
  ipcMain.on(CHANNELS.error, (_event, error: unknown) => {
    if (isPageError(error)) {
      reporter.report("renderer", error.message, error.stack);
    }
  });

  const started = startDaemon();
  daemon = started.process;
  const ready = await started.ready;
  phase("daemon ready");
  reporter.addSecret(ready.token);
  ipcMain.handle(CHANNELS.daemon, () => ready);

  app.on("window-all-closed", () => {
    void finish(0);
  });

  if (SMOKE_TEST) {
    const timeout = setTimeout(() => {
      console.error("smoke test: the page did not connect in time");
      void finish(1);
    }, SMOKE_TEST_TIMEOUT_MS);
    ipcMain.on(CHANNELS.status, (_event, status: unknown) => {
      clearTimeout(timeout);
      if (!isConnectionStatus(status)) {
        console.error("smoke test: the page sent an invalid status");
        void finish(1);
        return;
      }
      if (status.state === "failed") {
        console.error(`smoke test: failed: ${status.reason}`);
        void finish(1);
        return;
      }
      const measured = measure();
      console.log(
        `smoke test: connected to daemon ${status.daemonVersion} in ${String(measured.startupMs)} ms, using ${String(measured.memoryMb)} MB`,
      );
      console.log(
        `smoke test: startup phases: ${phases.map(([name, ms]) => `${name} ${String(ms)} ms`).join(", ")}`,
      );
      console.log(`smoke test: memory by process: ${describeMemory()}`);
      console.log(
        `smoke test: connection steps: address ${String(status.steps.address)} ms, socket open ${String(status.steps.open)} ms, welcome ${String(status.steps.welcome)} ms`,
      );
      // smoke.ts reads this line from each launch and checks the median against the budgets.
      console.log(`${SMOKE_RESULT_PREFIX}${JSON.stringify(measured)}`);
      void finish(0);
    });
  }

  const window = new BrowserWindow({
    width: 960,
    height: 640,
    show: !SMOKE_TEST,
    webPreferences: {
      preload: join(appRoot, "dist", "preload.cjs"),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
    },
  });
  lockDown(window);
  await window.loadURL(`${SCHEME}://renderer/index.html`);
  phase("page loaded");
}

main().catch((error: unknown) => {
  const { message, stack } = describeError(error);
  reporter.report("main", message, stack);
  console.error(error);
  void finish(1);
});
