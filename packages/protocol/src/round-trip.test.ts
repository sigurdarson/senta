// Starts the real daemon the way a client will, and proves the generated types match what it sends.

import assert from "node:assert/strict";
import { spawn, type ChildProcessByStdio } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import type { Readable } from "node:stream";
import { test } from "node:test";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
  type DaemonReady,
} from "./index.ts";

// Each daemon's data goes in a temporary folder, removed after the test, never the real one.
const dataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-"));
const idleDataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-idle-"));
const started: ChildProcessByStdio<null, Readable, null>[] = [];

function startDaemon(folder: string, ...extra: string[]) {
  const child = spawn(
    "cargo",
    [
      "run",
      "--quiet",
      "--locked",
      "--package",
      "daemon",
      "--",
      "--data-dir",
      folder,
      ...extra,
    ],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  started.push(child);
  const exited = new Promise<number | null>((resolve) => {
    child.once("exit", (code) => {
      resolve(code);
    });
  });
  return { child, exited, ready: readReady(child.stdout) };
}

function isRunning(child: {
  exitCode: number | null;
  signalCode: string | null;
}) {
  return child.exitCode === null && child.signalCode === null;
}

async function readReady(output: Readable): Promise<DaemonReady> {
  for await (const line of createInterface({ input: output })) {
    const ready: unknown = JSON.parse(line);
    assert.ok(
      typeof ready === "object" &&
        ready !== null &&
        "port" in ready &&
        "token" in ready &&
        typeof ready.port === "number" &&
        typeof ready.token === "string",
      `unexpected ready line: ${line}`,
    );
    return { port: ready.port, token: ready.token };
  }
  throw new Error("the daemon exited before announcing where to connect");
}

async function connect(port: number): Promise<WebSocket> {
  const socket = new WebSocket(`ws://127.0.0.1:${String(port)}`);
  await new Promise<void>((resolve, reject) => {
    socket.addEventListener("open", () => {
      resolve();
    });
    socket.addEventListener("error", () => {
      reject(new Error("could not connect to the daemon"));
    });
  });
  return socket;
}

function nextMessage(socket: WebSocket): Promise<unknown> {
  return new Promise((resolve) => {
    socket.addEventListener(
      "message",
      (event) => {
        const data: unknown = event.data;
        resolve(typeof data === "string" ? JSON.parse(data) : data);
      },
      { once: true },
    );
  });
}

function closed(socket: WebSocket): Promise<void> {
  return new Promise((resolve) => {
    socket.addEventListener("close", () => {
      resolve();
    });
  });
}

function send(socket: WebSocket, message: ClientMessage): void {
  socket.send(JSON.stringify(message));
}

/** Connects and is welcomed, as every client does first. */
async function welcomed(at: DaemonReady): Promise<WebSocket> {
  const socket = await connect(at.port);
  const reply = nextMessage(socket);
  send(socket, {
    type: "hello",
    token: at.token,
    protocolVersion: PROTOCOL_VERSION,
  });
  const welcome = await reply;
  assert.ok(
    typeof welcome === "object" &&
      welcome !== null &&
      "type" in welcome &&
      welcome.type === "welcome",
  );
  return socket;
}

const daemon = startDaemon(dataDir);
const connectionFile = join(dataDir, "daemon.json");
let ready: DaemonReady | undefined;

await test(
  "the daemon starts and says where to connect",
  { timeout: 30_000 },
  async () => {
    ready = await daemon.ready;
    assert.match(ready.token, /^[0-9a-f]{64}$/);
    assert.ok(existsSync(connectionFile));
  },
);

await test(
  "a hello with the right token is welcomed",
  { timeout: 5_000 },
  async () => {
    assert.ok(ready !== undefined);
    const socket = await connect(ready.port);
    const reply = nextMessage(socket);
    send(socket, {
      type: "hello",
      token: ready.token,
      protocolVersion: PROTOCOL_VERSION,
    });
    const expected: DaemonMessage = {
      type: "welcome",
      protocolVersion: PROTOCOL_VERSION,
      daemonVersion: "0.0.0",
    };
    assert.deepEqual(await reply, expected);
    socket.close();
    await closed(socket);
  },
);

await test(
  "a wrong token is rejected and the connection closed",
  { timeout: 5_000 },
  async () => {
    assert.ok(ready !== undefined);
    const socket = await connect(ready.port);
    const reply = nextMessage(socket);
    const closing = closed(socket);
    send(socket, {
      type: "hello",
      token: "wrong",
      protocolVersion: PROTOCOL_VERSION,
    });
    const expected: DaemonMessage = {
      type: "rejected",
      reason: { type: "invalidToken" },
    };
    assert.deepEqual(await reply, expected);
    await closing;
  },
);

await test(
  "starting another daemon for the same folder points to the running one",
  { timeout: 30_000 },
  async () => {
    const second = startDaemon(dataDir);
    assert.deepEqual(await second.ready, ready);
    assert.equal(await second.exited, 0);
    assert.ok(isRunning(daemon.child), "the first daemon keeps running");
  },
);

await test(
  "a stop from a welcomed client stops the daemon and removes its connection file",
  { timeout: 10_000 },
  async () => {
    assert.ok(ready !== undefined);
    const socket = await welcomed(ready);
    send(socket, { type: "stop" });
    assert.equal(await daemon.exited, 0);
    assert.ok(!existsSync(connectionFile));
  },
);

await test(
  "a daemon with no client stops on its own, and not while a client is connected",
  { timeout: 30_000 },
  async () => {
    const idle = startDaemon(idleDataDir, "--idle-stop-ms", "300");
    const socket = await welcomed(await idle.ready);
    await new Promise((resolve) => setTimeout(resolve, 1_000));
    assert.ok(isRunning(idle.child), "a connected client keeps it running");
    socket.close();
    assert.equal(await idle.exited, 0);
    assert.ok(!existsSync(join(idleDataDir, "daemon.json")));
  },
);

// If a test above failed before a daemon could exit, stop it so nothing outlives the test run.
for (const child of started) {
  if (isRunning(child)) {
    child.kill();
  }
}
rmSync(dataDir, { recursive: true, force: true });
rmSync(idleDataDir, { recursive: true, force: true });
