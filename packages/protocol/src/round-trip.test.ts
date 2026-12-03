// Starts the real daemon the way a client will, and proves the generated types match what it sends.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
  type DaemonReady,
} from "./index.ts";

// The daemon's data goes in a temporary folder, removed after the test, never the real one.
const dataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-"));
const daemon = spawn(
  "cargo",
  [
    "run",
    "--quiet",
    "--locked",
    "--package",
    "daemon",
    "--",
    "--data-dir",
    dataDir,
  ],
  { stdio: ["pipe", "pipe", "inherit"] },
);
const exited = new Promise<number | null>((resolve) => {
  daemon.once("exit", (code) => {
    resolve(code);
  });
});

async function readReady(): Promise<DaemonReady> {
  for await (const line of createInterface({ input: daemon.stdout })) {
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

let ready: DaemonReady | undefined;

await test(
  "the daemon starts and says where to connect",
  { timeout: 30_000 },
  async () => {
    ready = await readReady();
    assert.match(ready.token, /^[0-9a-f]{64}$/);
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
  "the daemon exits when its input closes",
  { timeout: 5_000 },
  async () => {
    daemon.stdin.end();
    assert.equal(await exited, 0);
  },
);

// If a test above failed before the daemon could exit, stop it so nothing outlives the test run.
if (daemon.exitCode === null) {
  daemon.kill();
}
rmSync(dataDir, { recursive: true, force: true });
