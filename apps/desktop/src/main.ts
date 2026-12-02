// The Electron main process. It starts the daemon, opens one window, and holds no state of its own.
// With --smoke-test it opens the window hidden, waits for the page to connect to the daemon, and
// exits 0 on success or 1 on failure. CI uses this to prove the app launches and talks to the daemon.

import { spawn, type ChildProcessByStdio } from "node:child_process";
import { join, normalize, relative, isAbsolute } from "node:path";
import { createInterface } from "node:readline";
import type { Readable, Writable } from "node:stream";
import { pathToFileURL } from "node:url";
import { app, BrowserWindow, ipcMain, net, protocol, session } from "electron";
import type { DaemonReady } from "@senta/protocol";
import { CHANNELS, isConnectionStatus } from "./bridge.ts";
import budgets from "../budgets.json" with { type: "json" };
import { overBudget } from "./budgets.ts";
import { executableName, forThisPlatform } from "./platform.ts";

const SCHEME = "app";
const SMOKE_TEST = process.argv.includes("--smoke-test");
const SMOKE_TEST_TIMEOUT_MS = 30_000;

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

protocol.registerSchemesAsPrivileged([
  {
    scheme: SCHEME,
    privileges: { standard: true, secure: true, supportFetchAPI: true },
  },
]);

type Daemon = ChildProcessByStdio<Writable, Readable, null>;

function startDaemon(): { process: Daemon; ready: Promise<DaemonReady> } {
  // The daemon exits when its standard input closes, so it cannot outlive this process.
  const child = spawn(daemonPath, [], { stdio: ["pipe", "pipe", "inherit"] });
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

function stopDaemon(daemon: Daemon): Promise<void> {
  if (daemon.exitCode !== null) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    daemon.once("exit", () => {
      resolve();
    });
    daemon.stdin.end();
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

/** Time since this process started, and the memory all of the app's processes hold right now. */
function measure(): { startupMs: number; memoryMb: number } {
  const workingSetKb = app
    .getAppMetrics()
    .reduce((total, metric) => total + metric.memory.workingSetSize, 0);
  return {
    startupMs: Math.round(process.uptime() * 1000),
    memoryMb: Math.round(workingSetKb / 1024),
  };
}

async function finish(daemon: Daemon, code: number): Promise<void> {
  await stopDaemon(daemon);
  app.exit(code);
}

async function main(): Promise<void> {
  await app.whenReady();
  serveRenderer();

  const daemon = startDaemon();
  const ready = await daemon.ready;
  ipcMain.handle(CHANNELS.daemon, () => ready);

  app.on("window-all-closed", () => {
    void finish(daemon.process, 0);
  });

  if (SMOKE_TEST) {
    const timeout = setTimeout(() => {
      console.error("smoke test: the page did not connect in time");
      void finish(daemon.process, 1);
    }, SMOKE_TEST_TIMEOUT_MS);
    ipcMain.on(CHANNELS.status, (_event, status: unknown) => {
      clearTimeout(timeout);
      if (!isConnectionStatus(status)) {
        console.error("smoke test: the page sent an invalid status");
        void finish(daemon.process, 1);
        return;
      }
      if (status.state === "failed") {
        console.error(`smoke test: failed: ${status.reason}`);
        void finish(daemon.process, 1);
        return;
      }
      const measured = measure();
      console.log(
        `smoke test: connected to daemon ${status.daemonVersion} in ${String(measured.startupMs)} ms, using ${String(measured.memoryMb)} MB`,
      );
      const startupMs = forThisPlatform(budgets.startupMs);
      if (startupMs === undefined) {
        console.error(`smoke test: no startup budget for ${process.platform}`);
        void finish(daemon.process, 1);
        return;
      }
      const problems = overBudget(measured, {
        startupMs,
        memoryMb: budgets.memoryMb,
      });
      for (const problem of problems) {
        console.error(`smoke test: over budget: ${problem}`);
      }
      void finish(daemon.process, problems.length === 0 ? 0 : 1);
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
}

main().catch((error: unknown) => {
  console.error(error);
  app.exit(1);
});
