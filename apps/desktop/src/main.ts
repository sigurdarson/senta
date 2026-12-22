// The Electron main process. It finds or starts the daemon, opens one window, and holds no state of
// its own. The daemon outlives it (docs/decisions/0041). With --smoke-test it opens the window hidden,
// waits for the page to connect to the daemon, stops the daemon, and exits 0 on success or 1 on
// failure. CI uses this to prove the app launches and talks to the daemon.

import { spawn, type ChildProcessByStdio } from "node:child_process";
import { availableParallelism, totalmem } from "node:os";
import { join, normalize, relative, isAbsolute } from "node:path";
import { createInterface } from "node:readline";
import type { Readable } from "node:stream";
import { pathToFileURL } from "node:url";
import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  nativeTheme,
  shell,
  net,
  protocol,
  session,
} from "electron";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonReady,
} from "@senta/protocol";
import {
  CHANNELS,
  isConnectionStatus,
  isPageError,
  isPreviewUrl,
  isPullRequestUrl,
} from "./bridge.ts";
import { describeError, startErrorReporting } from "./error-reporting.ts";
import { executableName, windowFrame } from "./platform.ts";
import { isOpening, openFirstSession } from "./smoke-open.ts";

const SCHEME = "app";
const SMOKE_TEST = process.argv.includes("--smoke-test");
const SMOKE_TEST_TIMEOUT_MS = 30_000;
const DAEMON_STOP_TIMEOUT_MS = 10_000;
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
}
// Where the app and its daemon keep their data: a smoke test's temporary folder, a folder given with
// --data-dir= to try something without touching the real sessions, or the system's usual place.
const dataDir =
  smokeTestData ??
  process.argv
    .find((arg) => arg.startsWith("--data-dir="))
    ?.slice("--data-dir=".length);
if (dataDir !== undefined) {
  app.setPath("userData", dataDir);
}
// A daemon for a given data folder keeps its data there, never in the real one. A smoke test gives
// the daemon's folder itself, which holds the session it opens.
const daemonData =
  process.argv
    .find((arg) => arg.startsWith("--smoke-test-daemon-data="))
    ?.slice("--smoke-test-daemon-data=".length) ??
  (dataDir === undefined ? undefined : join(dataDir, "daemon"));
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

type Daemon = ChildProcessByStdio<null, Readable, null>;

let daemon: Daemon | undefined;
let connection: DaemonReady | undefined;
let stopping = false;

/**
 * Starts the daemon, which prints one line saying where to connect. If a daemon already runs for the
 * same data folder, the process started here prints that daemon's line and exits at once, so both
 * cases look the same from here.
 */
function startDaemon(): { process: Daemon; ready: Promise<DaemonReady> } {
  const dataArgs = daemonData === undefined ? [] : ["--data-dir", daemonData];
  // Detached, so it keeps running when this app quits and is not stopped with it by a terminal.
  // Its output is not kept: nothing here would read it once the app has quit, and a write to a
  // closed pipe would fail. A smoke test shows it, and stops the daemon before it exits.
  const child = spawn(
    daemonPath,
    ["--reports-dir", reporter.dir, ...dataArgs],
    {
      detached: true,
      windowsHide: true,
      stdio: ["ignore", "pipe", SMOKE_TEST ? "inherit" : "ignore"],
    },
  );
  child.unref();
  child.once("exit", (code, signal) => {
    // Exiting with success after printing its line is how a second daemon points to the first.
    if (stopping || (code === 0 && !SMOKE_TEST)) {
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
        // The daemon writes nothing more, and must not be held by this app once it quits.
        child.stdout.destroy();
        return { port: parsed.port, token: parsed.token };
      }
      throw new Error("the daemon announced an invalid connection");
    }
    throw new Error("the daemon exited before announcing where to connect");
  })();
  return { process: child, ready };
}

/**
 * Asks the daemon to stop and waits for it to exit. Only a smoke test does this: it started the
 * daemon in its own data folder, and must leave nothing running. Returns whether it stopped in time.
 */
async function stopDaemon(
  child: Daemon | undefined,
  at: DaemonReady | undefined,
): Promise<boolean> {
  stopping = true;
  if (child?.exitCode !== null || child.signalCode !== null) {
    return true;
  }
  const exited = new Promise<boolean>((resolve) => {
    child.once("exit", () => {
      resolve(true);
    });
  });
  if (at !== undefined) {
    const socket = new WebSocket(`ws://127.0.0.1:${String(at.port)}`);
    socket.addEventListener("open", () => {
      const messages: ClientMessage[] = [
        { type: "hello", token: at.token, protocolVersion: PROTOCOL_VERSION },
        { type: "stop" },
      ];
      for (const message of messages) {
        socket.send(JSON.stringify(message));
      }
    });
  }
  const stopped = await Promise.race([
    exited,
    new Promise<boolean>((resolve) =>
      setTimeout(() => {
        resolve(false);
      }, DAEMON_STOP_TIMEOUT_MS),
    ),
  ]);
  if (!stopped) {
    child.kill();
  }
  return stopped;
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
  // A preview's frame may move between its own pages, and nowhere else (decision 0050).
  window.webContents.on("will-frame-navigate", (event) => {
    if (!event.isMainFrame && !isPreviewUrl(event.url)) {
      event.preventDefault();
    }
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

/**
 * Exits. The daemon keeps running for the next launch, except in a smoke test, which stops it. Later
 * calls, for example from errors raised while exiting, do nothing.
 */
async function finish(code: number): Promise<void> {
  if (finishing) {
    return;
  }
  finishing = true;
  if (SMOKE_TEST && !(await stopDaemon(daemon, connection))) {
    console.error("smoke test: the daemon did not stop when asked");
    app.exit(1);
    return;
  }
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
  connection = ready;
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
    ipcMain.on(CHANNELS.status, (event, status: unknown) => {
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
      // Startup is measured by now, so opening a session cannot add to it.
      event.sender
        .executeJavaScript(`(${openFirstSession.toString()})()`)
        .then((opening: unknown) => {
          if (!isOpening(opening)) {
            throw new Error("the page sent an invalid measurement");
          }
          const openMs = Math.max(opening.conversation, opening.changes);
          console.log(
            `smoke test: opened a session in ${String(openMs)} ms: conversation ${String(opening.conversation)} ms, changes ${String(opening.changes)} ms`,
          );
          // smoke.ts reads this line from each launch and checks the median against the budgets.
          console.log(
            `${SMOKE_RESULT_PREFIX}${JSON.stringify({ ...measured, openMs })}`,
          );
          void finish(0);
        })
        .catch((error: unknown) => {
          console.error(
            `smoke test: could not open a session: ${String(error)}`,
          );
          void finish(1);
        });
    });
  }

  const frame = windowFrame();
  const window = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 900,
    minHeight: 560,
    // The page's paper, light or dark as the system is, so the window never flashes the other.
    backgroundColor: nativeTheme.shouldUseDarkColors ? "#080706" : "#f5f4f2",
    ...frame.options,
    show: !SMOKE_TEST,
    webPreferences: {
      preload: join(appRoot, "dist", "preload.cjs"),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
    },
  });
  lockDown(window);
  // The page may open a preview or a pull request in the browser, and nothing else.
  ipcMain.on(CHANNELS.preview, (_event, url: unknown) => {
    if (typeof url === "string" && isPreviewUrl(url)) {
      void shell.openExternal(url);
    }
  });
  ipcMain.on(CHANNELS.pullRequest, (_event, url: unknown) => {
    if (typeof url === "string" && isPullRequestUrl(url)) {
      void shell.openExternal(url);
    }
  });
  // The only file system access the page gets: a folder the person chose themselves.
  ipcMain.handle(CHANNELS.folder, async () => {
    const chosen = await dialog.showOpenDialog(window, {
      properties: ["openDirectory"],
    });
    return chosen.canceled ? undefined : chosen.filePaths[0];
  });
  // The page lays itself out for the frame it has: room for the traffic lights, or none.
  await window.loadURL(
    `${SCHEME}://renderer/index.html${frame.inset ? "?frame=inset" : ""}`,
  );
  phase("page loaded");
}

main().catch((error: unknown) => {
  const { message, stack } = describeError(error);
  reporter.report("main", message, stack);
  console.error(error);
  void finish(1);
});
