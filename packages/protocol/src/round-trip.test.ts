// Starts the real daemon the way a client will, and proves the generated types match what it sends.

import assert from "node:assert/strict";
import {
  execFileSync,
  spawn,
  type ChildProcessByStdio,
} from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
  realpathSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import type { Readable } from "node:stream";
import { test } from "node:test";
import { askToTerminate } from "./platform.ts";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
  type DaemonReady,
} from "./index.ts";

const repoRoot = join(import.meta.dirname, "..", "..", "..");
const SECRET = "sk-round-trip-0123456789abcdef";

/** Builds a program and returns where cargo put it, on any platform. */
function built(pkg: string, name: string): string {
  const output = execFileSync(
    "cargo",
    [
      "build",
      "--quiet",
      "--locked",
      "--package",
      pkg,
      "--bin",
      name,
      "--message-format=json",
    ],
    { encoding: "utf8" },
  );
  for (const line of output.split("\n")) {
    const message: unknown = line.trim() === "" ? undefined : JSON.parse(line);
    if (
      typeof message === "object" &&
      message !== null &&
      "executable" in message &&
      typeof message.executable === "string" &&
      "target" in message &&
      typeof message.target === "object" &&
      message.target !== null &&
      "name" in message.target &&
      message.target.name === name
    ) {
      return message.executable;
    }
  }
  throw new Error(`cargo did not report where it built ${name}`);
}

// Each daemon's data goes in a temporary folder, removed after the test, never the real one.
const dataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-"));
const idleDataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-idle-"));
const previewDataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-preview-"));
const signalDataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-signal-"));
const restartDataDir = mkdtempSync(join(tmpdir(), "senta-round-trip-restart-"));
const subagentDataDir = mkdtempSync(
  join(tmpdir(), "senta-round-trip-subagent-"),
);
// Built before any test runs, so compiling never counts against a test's time limit, and the
// daemon is started itself rather than through cargo, so signals reach it.
const daemonProgram = built("daemon", "daemon");
// The fake agent (decision 0042).
const fakeAgent = built("agents", "fake-agent");
const started: ChildProcessByStdio<null, Readable, null>[] = [];

function startDaemon(folder: string, ...extra: string[]) {
  return startDaemonWith({}, folder, ...extra);
}

function startDaemonWith(
  environment: Record<string, string>,
  folder: string,
  ...extra: string[]
) {
  const child = spawn(daemonProgram, ["--data-dir", folder, ...extra], {
    stdio: ["ignore", "pipe", "inherit"],
    // A secret the daemon must never show or store (decision 0045).
    env: { ...process.env, SENTA_ROUND_TRIP_API_KEY: SECRET, ...environment },
  });
  started.push(child);
  const exited = new Promise<number | null>((resolve) => {
    child.once("exit", (code) => {
      resolve(code);
    });
  });
  return { child, exited, ready: readReady(child.stdout) };
}

/** Whether a process exists. Signal 0 only checks, on every platform Node supports. */
function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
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

type Of<T extends DaemonMessage["type"]> = Extract<DaemonMessage, { type: T }>;

function isType<T extends DaemonMessage["type"]>(
  message: unknown,
  type: T,
): message is Of<T> {
  return (
    typeof message === "object" &&
    message !== null &&
    "type" in message &&
    message.type === type
  );
}

/**
 * Keeps every message a socket receives, in order. `until` returns the first one not yet read that
 * has the given type and matches, along with every message read on the way to it.
 */
function inbox(socket: WebSocket) {
  const queue: unknown[] = [];
  let wake: (() => void) | undefined;
  socket.addEventListener("message", (event) => {
    const data: unknown = event.data;
    queue.push(typeof data === "string" ? JSON.parse(data) : data);
    wake?.();
  });
  return async function until<T extends DaemonMessage["type"]>(
    type: T,
    where: (message: Of<T>) => boolean = () => true,
  ): Promise<{ message: Of<T>; seen: unknown[] }> {
    const seen: unknown[] = [];
    for (;;) {
      const message = queue.shift();
      if (message === undefined) {
        await new Promise<void>((resolve) => {
          wake = resolve;
        });
        continue;
      }
      seen.push(message);
      if (isType(message, type) && where(message)) {
        return { message, seen };
      }
      // A refusal nobody is waiting for fails the test now, with the daemon's reason, rather than
      // leaving it waiting for a reply that will never come.
      if (type !== "failed" && isType(message, "failed")) {
        throw new Error(
          `the daemon refused request ${String(message.request)}: ${message.reason}`,
        );
      }
    }
  };
}

/** The transcript entries among `seen`, for one session. */
function entries(seen: unknown[], session: string) {
  return seen.flatMap((message) =>
    isType(message, "transcript") && message.session === session
      ? [message.entry]
      : [],
  );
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

const github = fakeGitHub();
const daemon = startDaemon(
  dataDir,
  "--agent",
  `fake=${fakeAgent}`,
  ...github.program,
);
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
  "an agent session streams its turns, follows the permission rule, and can be cancelled",
  { timeout: 120_000 },
  async () => {
    assert.ok(ready !== undefined);
    const socket = await connect(ready.port);
    const until = inbox(socket);
    send(socket, {
      type: "hello",
      token: ready.token,
      protocolVersion: PROTOCOL_VERSION,
    });
    await until("welcome");
    const state = (await until("state")).message;
    assert.ok(state.agents.includes("fake") && state.agents.includes("claude"));

    send(socket, {
      type: "startSession",
      request: 1,
      project: repoRoot,
      base: "HEAD",
      agent: "nobody",
    });
    assert.match(
      (await until("failed", (m) => m.request === 1)).message.reason,
      /no agent named nobody/,
    );

    send(socket, {
      type: "startSession",
      request: 2,
      project: repoRoot,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await until("sessionStarted", (m) => m.request === 2))
      .message;
    assert.equal(session.agent, "fake");
    assert.deepEqual(
      session.snapshots.map((snapshot) => snapshot.label),
      ["start"],
    );
    const id = session.id;
    const copy = join(dataDir, "copies", id);
    const indexes: number[] = [];
    socket.addEventListener("message", (event) => {
      const data: unknown = event.data;
      const message: unknown =
        typeof data === "string" ? JSON.parse(data) : data;
      if (isType(message, "transcript") && message.session === id) {
        indexes.push(message.index);
      }
    });
    const turn = async (request: number, text: string) => {
      send(socket, { type: "prompt", request, session: id, text });
      const { message, seen } = await until(
        "turnEnded",
        (m) => m.session === id,
      );
      const snapshots = seen.flatMap((m) =>
        isType(m, "snapshot") && m.session === id ? [m.snapshot] : [],
      );
      return {
        outcome: message.outcome,
        entries: entries(seen, id),
        snapshots,
        seen,
      };
    };

    const said = await turn(3, "say hello round trip");
    assert.deepEqual(said.outcome, { type: "completed" });
    assert.deepEqual(said.entries[0], {
      type: "prompt",
      text: "say hello round trip",
    });
    const text = said.entries
      .flatMap((entry) => (entry.type === "agentText" ? [entry.text] : []))
      .join("");
    assert.equal(text, "hello round trip");

    const leaky = await turn(30, `say the key is ${SECRET}`);
    assert.deepEqual(leaky.entries[0], {
      type: "prompt",
      text: "say the key is [redacted]",
    });
    assert.equal(
      leaky.entries
        .flatMap((entry) => (entry.type === "agentText" ? [entry.text] : []))
        .join(""),
      "the key is [redacted]",
      "a secret split across streamed parts is still redacted",
    );

    const inside = await turn(4, "write senta-round-trip.txt inside");
    assert.ok(
      inside.entries.some(
        (entry) => entry.type === "permission" && entry.allowed,
      ),
      "a write inside the copy is allowed",
    );
    assert.deepEqual(
      inside.snapshots.map((snapshot) => snapshot.label),
      ["turn 3"],
    );
    assert.ok(existsSync(join(copy, "senta-round-trip.txt")));

    // Each turn ends with what it changed, from the snapshot before it to the one it took, once
    // that snapshot is known (decision 0063).
    assert.deepEqual(
      leaky.entries.at(-1),
      { type: "turnEnd", changes: null },
      "a turn that changed nothing says so",
    );
    const before = said.snapshots.at(-1);
    const taken = inside.snapshots[0];
    assert.ok(before !== undefined && taken !== undefined);
    assert.deepEqual(inside.entries.at(-1), {
      type: "turnEnd",
      changes: {
        from: before.id,
        to: taken.id,
        files: [
          {
            path: "senta-round-trip.txt",
            kind: "added",
            additions: 1,
            deletions: 0,
          },
        ],
      },
    });
    const at = (found: (message: unknown) => boolean) =>
      inside.seen.findIndex(found);
    assert.ok(
      at((m) => isType(m, "snapshot")) <
        at((m) => isType(m, "transcript") && m.entry.type === "turnEnd"),
      "the snapshot is announced before the turn that took it ends",
    );

    // What changed is listed file by file, with the session's secrets redacted.
    const leak = await turn(32, `write leak.txt key ${SECRET}`);
    const latest = leak.snapshots[0];
    const first = session.snapshots[0];
    assert.ok(latest !== undefined && first !== undefined);
    send(socket, {
      type: "changes",
      request: 33,
      session: id,
      from: first.id,
      to: latest.id,
    });
    // The fake agent's own process-id file is a change too; it is not what this checks.
    const files = (
      await until("changes", (m) => m.request === 33)
    ).message.files.filter((file) => file.path !== "fake-agent.pid");
    assert.deepEqual(
      files.map((file) => [file.path, file.kind, file.additions]),
      [
        ["leak.txt", "added", 1],
        ["senta-round-trip.txt", "added", 1],
      ],
    );
    assert.match(files[1]?.patch ?? "", /\+inside/);
    assert.match(files[0]?.patch ?? "", /\[redacted\]/);
    assert.ok(
      !JSON.stringify(files).includes(SECRET),
      "no secret in what is shown",
    );
    send(socket, {
      type: "changes",
      request: 34,
      session: id,
      from: "nope",
      to: latest.id,
    });
    assert.match(
      (await until("failed", (m) => m.request === 34)).message.reason,
      /no snapshot/,
    );
    // Anything reaching outside the copy waits for the person (decision 0069).
    const asked = async (request: number, text: string) => {
      send(socket, { type: "prompt", request, session: id, text });
      const { message } = await until(
        "sessionChanged",
        (m) => m.session.id === id && m.session.asks.length > 0,
      );
      const ask = message.session.asks[0];
      assert.ok(ask !== undefined);
      return ask;
    };
    const ended = async () => {
      const { message, seen } = await until(
        "turnEnded",
        (m) => m.session === id,
      );
      const last = seen.flatMap((m) =>
        isType(m, "sessionChanged") && m.session.id === id ? [m.session] : [],
      );
      assert.deepEqual(last.at(-1)?.asks, [], "nothing is asked any more");
      return {
        outcome: message.outcome.type,
        entries: entries(seen, id),
        snapshots: seen.filter(
          (m) => isType(m, "snapshot") && m.session === id,
        ),
      };
    };
    const reply = (request: number, ask: string, option: string | null) => {
      send(socket, { type: "answer", request, session: id, ask, option });
    };
    const outsideFile = join(dataDir, "copies", "senta-round-trip.txt");
    const write = await asked(5, "write ../senta-round-trip.txt outside");
    assert.equal(
      write.title,
      "Write ../senta-round-trip.txt",
      "named as the tool was, though the request did not say",
    );
    assert.deepEqual(
      write.outside,
      [
        join(
          realpathSync.native(join(dataDir, "copies")),
          "senta-round-trip.txt",
        ),
      ],
      "it says where outside the copy it leads",
    );
    assert.ok(!existsSync(outsideFile), "nothing happens before the answer");
    reply(50, write.id, "anything");
    assert.match(
      (await until("failed", (m) => m.request === 50)).message.reason,
      /did not offer/,
    );
    reply(51, write.id, "reject");
    const outside = await ended();
    assert.ok(
      outside.entries.some(
        (entry) => entry.type === "permission" && !entry.allowed,
      ),
      "a write outside the copy is refused",
    );
    assert.deepEqual(outside.snapshots, [], "a turn that changed nothing");
    assert.ok(!existsSync(outsideFile));
    reply(52, write.id, "allow");
    assert.match(
      (await until("failed", (m) => m.request === 52)).message.reason,
      /no longer waits/,
      "an answer counts once",
    );

    const allowed = await asked(5, "write ../senta-round-trip.txt outside");
    reply(53, allowed.id, "allow");
    await ended();
    assert.ok(existsSync(outsideFile), "allowed by the person");
    rmSync(outsideFile);

    const command = await asked(5, `run deploy --key ${SECRET}`);
    assert.equal(command.title, "deploy --key [redacted]");
    assert.deepEqual(
      command.options.map((o) => [o.id, o.allows, o.lasting]),
      [
        ["allow", true, false],
        ["always", true, true],
        ["reject", false, false],
      ],
    );
    reply(54, command.id, "always");
    assert.match(JSON.stringify((await ended()).entries), /answered/);

    // Refusing without choosing one of the agent's answers, for agents that offer none that refuse.
    const refused = await asked(5, "run something");
    reply(55, refused.id, null);
    assert.equal((await ended()).outcome, "cancelled");

    // Stopping the turn answers what it asked, so the agent is not left waiting.
    await asked(5, "run something");
    send(socket, { type: "cancel", request: 56, session: id });
    assert.equal((await ended()).outcome, "cancelled");

    await asked(5, "withdraw something");
    assert.equal((await ended()).outcome, "completed");

    const helper = await asked(5, "delegate-run something");
    assert.match(helper.subagent ?? "", /-runner$/);
    reply(57, helper.id, "allow");
    assert.ok(
      (await ended()).entries.some(
        (entry) =>
          entry.type === "fromSubagent" &&
          entry.subagent === helper.subagent &&
          entry.entry.type === "permission" &&
          entry.entry.allowed,
      ),
      "the answer is recorded as the sub-agent's",
    );

    // A fork from the turn that wrote the file has it; the original carries on untouched.
    const wrote = inside.snapshots[0];
    assert.ok(wrote !== undefined);
    send(socket, {
      type: "fork",
      request: 40,
      session: id,
      snapshot: wrote.id,
    });
    const fork = (await until("sessionStarted", (m) => m.request === 40))
      .message.session;
    assert.equal(fork.forkedFrom, id);
    assert.deepEqual(
      fork.snapshots.map((snapshot) => snapshot.label),
      ["start", "forked from turn 3"],
    );
    assert.ok(
      existsSync(join(dataDir, "copies", fork.id, "senta-round-trip.txt")),
    );
    const forkTurn = await (async () => {
      send(socket, {
        type: "prompt",
        request: 41,
        session: fork.id,
        text: "whoami",
      });
      const { seen } = await until("turnEnded", (m) => m.session === fork.id);
      return entries(seen, fork.id)
        .flatMap((entry) => (entry.type === "agentText" ? [entry.text] : []))
        .join("");
    })();
    assert.match(
      forkTurn,
      / 2$/,
      "the fork's agent was told where its work came from",
    );
    send(socket, { type: "fork", request: 42, session: id, snapshot: "nope" });
    assert.match(
      (await until("failed", (m) => m.request === 42)).message.reason,
      /no snapshot/,
    );
    send(socket, { type: "discard", request: 43, session: fork.id });
    await until("sessionEnded", (m) => m.session === fork.id);
    assert.ok(
      existsSync(join(copy, "senta-round-trip.txt")),
      "the original keeps its work",
    );

    const start = session.snapshots[0];
    assert.ok(start !== undefined);
    send(socket, {
      type: "restore",
      request: 20,
      session: id,
      snapshot: start.id,
    });
    const restored = await until("restored", (m) => m.session === id);
    assert.equal(restored.message.snapshot, start.id);
    assert.ok(
      !existsSync(join(copy, "senta-round-trip.txt")),
      "restoring the first snapshot undoes the agent's write",
    );
    assert.deepEqual(
      restored.seen.flatMap((m) =>
        isType(m, "snapshot") ? [m.snapshot.label] : [],
      ),
      ["restored start"],
    );
    send(socket, {
      type: "restore",
      request: 21,
      session: id,
      snapshot: "nope",
    });
    assert.match(
      (await until("failed", (m) => m.request === 21)).message.reason,
      /no snapshot/,
    );

    send(socket, { type: "history", request: 31, session: id });
    const history = (await until("history", (m) => m.request === 31)).message;
    assert.deepEqual(
      indexes,
      history.entries.map((_, index) => index),
      "live entries are numbered by their place in the history",
    );
    assert.ok(!JSON.stringify(history.entries).includes(SECRET));
    const stored = readFileSync(
      join(dataDir, "transcripts", `${id}.jsonl`),
      "utf8",
    );
    assert.ok(stored.includes("[redacted]") && !stored.includes(SECRET));

    send(socket, { type: "prompt", request: 6, session: id, text: "wait" });
    send(socket, { type: "prompt", request: 7, session: id, text: "say no" });
    assert.match(
      (await until("failed", (m) => m.request === 7)).message.reason,
      /already running/,
    );
    send(socket, { type: "cancel", request: 8, session: id });
    assert.deepEqual(
      (await until("turnEnded", (m) => m.session === id)).message.outcome,
      { type: "cancelled" },
    );
    // A cancel sent right after its prompt never reaches the agent first, which would leave the
    // turn running forever.
    for (let round = 0; round < 10; round += 1) {
      send(socket, { type: "prompt", request: 50, session: id, text: "wait" });
      send(socket, { type: "cancel", request: 51, session: id });
      assert.deepEqual(
        (await until("turnEnded", (m) => m.session === id)).message.outcome,
        { type: "cancelled" },
        `round ${String(round)}`,
      );
    }

    send(socket, { type: "discard", request: 9, session: id });
    assert.equal(
      (await until("sessionEnded", (m) => m.session === id)).message.reason,
      "discarded",
    );
    assert.ok(!existsSync(join(dataDir, "copies", id)), "its copy is removed");
    socket.close();
    await closed(socket);
  },
);

/** A tiny project: a recipe that runs a server showing message.txt, which ends at /exit. */
function previewProject(): string {
  const project = join(previewDataDir, "project");
  if (existsSync(project)) {
    return project;
  }
  mkdirSync(project, { recursive: true });
  const files: Record<string, string> = {
    "senta.json": JSON.stringify({
      version: 1,
      install: null,
      services: { web: { command: ["node", "server.mjs", "{port}"] } },
    }),
    "server.mjs": [
      'import { createServer } from "node:http";',
      'import { readFileSync } from "node:fs";',
      "createServer((request, response) => {",
      '  if (request.url === "/exit") process.exit(3);',
      '  response.end(readFileSync("message.txt", "utf8"));',
      '}).listen(Number(process.argv[2]), "127.0.0.1");',
    ].join("\n"),
    "message.txt": "first",
  };
  for (const [name, text] of Object.entries(files)) {
    writeFileSync(join(project, name), text);
  }
  const git = (...args: string[]) =>
    execFileSync("git", args, { cwd: project, encoding: "utf8" });
  git("init", "--quiet", "--initial-branch=main");
  // The person's identity, which promotion commits as.
  git("config", "user.name", "Test");
  git("config", "user.email", "test@example.invalid");
  git("add", ".");
  git("commit", "--quiet", "--message", "Preview project");
  // A remote of its own, as a project on GitHub would have.
  const remote = join(previewDataDir, "remote.git");
  execFileSync("git", ["init", "--quiet", "--bare", remote]);
  git("remote", "add", "origin", remote);
  git("push", "--quiet", "origin", "main");
  execFileSync("git", ["symbolic-ref", "HEAD", "refs/heads/main"], {
    cwd: remote,
  });
  return project;
}

/**
 * A stand-in for the GitHub command-line tool: it says who is signed in, and for a pull request it
 * records what it was asked and answers with an address.
 */
function fakeGitHub(): { program: string[]; asked: string } {
  const script = join(previewDataDir, "fake-gh.mjs");
  const asked = join(previewDataDir, "fake-gh-asked.json");
  writeFileSync(
    script,
    [
      'import { writeFileSync } from "node:fs";',
      "const args = process.argv.slice(2);",
      'if (args[0] === "api") { console.log("tester"); process.exit(0); }',
      `writeFileSync(${JSON.stringify(asked)}, JSON.stringify(args));`,
      'console.log("https://github.com/example/project/pull/7");',
    ].join("\n"),
  );
  return { program: ["--gh", "node", "--gh", script], asked };
}

/** What the preview answers, asked at 127.0.0.1 rather than its own hostname. */
async function shown(url: string, path = "/"): Promise<string> {
  const at = new URL(path, url);
  at.hostname = "127.0.0.1";
  const response = await fetch(at);
  return response.text();
}

await test(
  "a session's project runs as a preview, follows the agent's edits, and stops cleanly",
  { timeout: 120_000 },
  async () => {
    assert.ok(ready !== undefined);
    const project = previewProject();
    const { socket, until } = await client(ready);
    send(socket, {
      type: "startSession",
      request: 70,
      project,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await until("sessionStarted", (m) => m.request === 70))
      .message;
    assert.deepEqual(session.preview, { type: "stopped" });
    const preview = (type: string) =>
      until(
        "sessionChanged",
        (m) => m.session.id === session.id && m.session.preview.type === type,
      ).then(({ message }) => message.session.preview);

    send(socket, { type: "startPreview", request: 71, session: session.id });
    await preview("starting");
    const running = await preview("running");
    assert.ok(running.type === "running");
    assert.match(
      running.url,
      new RegExp(`^http://${session.id}\\.localhost:\\d+/$`),
    );
    assert.equal(await shown(running.url), "first");
    send(socket, { type: "startPreview", request: 72, session: session.id });
    assert.match(
      (await until("failed", (m) => m.request === 72)).message.reason,
      /already running/,
    );

    await prompted(socket, until, session.id, "write message.txt second");
    assert.equal(
      await shown(running.url),
      "second",
      "it shows the agent's edit",
    );

    send(socket, { type: "stopPreview", request: 73, session: session.id });
    await preview("stopped");
    await assert.rejects(shown(running.url), "nothing answers once it stopped");

    // A project that stops on its own is noticed, and reported.
    send(socket, { type: "startPreview", request: 74, session: session.id });
    const again = await preview("running");
    assert.ok(again.type === "running");
    await shown(again.url, "/exit").catch(() => "");
    const failed = await preview("failed");
    assert.deepEqual(failed, {
      type: "failed",
      reason: "the project stopped on its own",
    });

    // Discarding a session stops its preview.
    send(socket, { type: "startPreview", request: 75, session: session.id });
    const last = await preview("running");
    assert.ok(last.type === "running");
    send(socket, { type: "discard", request: 76, session: session.id });
    await until("sessionEnded", (m) => m.session === session.id);
    await assert.rejects(shown(last.url), "discarding stopped the preview");
    socket.close();
  },
);

await test(
  "a kept point is promoted: one commit on a new branch, pushed, with a pull request",
  { timeout: 60_000 },
  async () => {
    assert.ok(ready !== undefined);
    const project = previewProject();
    const { socket, until } = await client(ready);
    send(socket, {
      type: "startSession",
      request: 110,
      project,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (
      await until("sessionStarted", (m) => m.request === 110)
    ).message;
    await prompted(
      socket,
      until,
      session.id,
      "write message.txt promoted text",
    );
    const start = session.snapshots[0];
    assert.ok(start !== undefined);
    send(socket, {
      type: "promote",
      request: 111,
      session: session.id,
      snapshot: start.id,
      title: "Not kept",
      body: "",
    });
    await assert.rejects(
      until("sessionChanged", () => false),
      /only a kept point/,
    );
    send(socket, {
      type: "keep",
      request: 112,
      session: session.id,
      snapshot: null,
      name: "Message reads well",
    });
    const kept = (
      await until("sessionChanged", (m) =>
        m.session.snapshots.some((s) => s.kept !== null),
      )
    ).message.session.snapshots.find((s) => s.kept !== null);
    assert.ok(kept !== undefined);
    send(socket, {
      type: "promote",
      request: 113,
      session: session.id,
      snapshot: kept.id,
      title: "Make the message read well",
      body: "Promoted from a kept point.",
    });
    const promoted = (
      await until("sessionChanged", (m) =>
        m.session.snapshots.some((s) => s.promoted?.url != null),
      )
    ).message.session.snapshots.find((s) => s.id === kept.id)?.promoted;
    assert.deepEqual(promoted, {
      branch: "tester/message-reads-well",
      url: "https://github.com/example/project/pull/7",
    });
    const remote = join(previewDataDir, "remote.git");
    const show = (what: string) =>
      execFileSync("git", ["show", what], { cwd: remote, encoding: "utf8" });
    assert.equal(
      show("tester/message-reads-well:message.txt"),
      "promoted text",
      "the kept point's files were pushed",
    );
    assert.match(
      show("tester/message-reads-well~1:message.txt"),
      /^first/,
      "as one commit on the project's own history",
    );
    const asked: unknown = JSON.parse(readFileSync(github.asked, "utf8"));
    assert.deepEqual(asked, [
      "pr",
      "create",
      "--head",
      "tester/message-reads-well",
      "--base",
      "main",
      "--title",
      "Make the message read well",
      "--body",
      "Promoted from a kept point.",
    ]);
    send(socket, { type: "discard", request: 114, session: session.id });
    await until("sessionEnded", (m) => m.session === session.id);
    socket.close();
  },
);

await test(
  "a terminal runs in a session's copy, echoes what is typed, and closes cleanly",
  { timeout: 60_000 },
  async () => {
    assert.ok(ready !== undefined);
    const { socket, until } = await client(ready);
    send(socket, {
      type: "startSession",
      request: 90,
      project: previewProject(),
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await until("sessionStarted", (m) => m.request === 90))
      .message;
    const open = async (request: number) => {
      send(socket, {
        type: "openTerminal",
        request,
        session: session.id,
        cols: 80,
        rows: 24,
      });
      return (await until("terminalOpened", (m) => m.request === request))
        .message.terminal;
    };
    const terminal = await open(91);
    assert.equal(terminal.session, session.id);
    // Each line suits Unix shells or cmd; the one a shell does not know does no harm. The marker's
    // value, which is the terminal's id, appears only in the shell's output, not in what was typed.
    for (const line of [
      "echo $SENTA_PROCESS_TREE",
      "echo %SENTA_PROCESS_TREE%",
    ]) {
      send(socket, {
        type: "terminalInput",
        terminal: terminal.id,
        data: `${line}\r`,
      });
    }
    send(socket, {
      type: "resizeTerminal",
      terminal: terminal.id,
      cols: 100,
      rows: 30,
    });
    let printed = "";
    const deadline = Date.now() + 30_000;
    while (!printed.includes(terminal.id)) {
      const left = deadline - Date.now();
      const next = await Promise.race([
        until("terminalOutput", (m) => m.terminal === terminal.id),
        new Promise<undefined>((resolve) =>
          setTimeout(
            () => {
              resolve(undefined);
            },
            Math.max(left, 0),
          ),
        ),
      ]);
      assert.ok(
        next !== undefined,
        `the terminal never printed its marker; it printed ${JSON.stringify(printed)}`,
      );
      const data = next.message.data;
      // Windows asks where the cursor is as a terminal starts, and waits for the answer, which the
      // window's terminal gives in the app.
      if (data.includes("\u001b[6n")) {
        send(socket, {
          type: "terminalInput",
          terminal: terminal.id,
          data: "\u001b[1;1R",
        });
      }
      printed += data;
    }
    send(socket, {
      type: "attachTerminal",
      request: 92,
      terminal: terminal.id,
    });
    const attached = (await until("terminalAttached", (m) => m.request === 92))
      .message.data;
    assert.ok(
      attached.includes(terminal.id),
      "recent output is kept for later",
    );

    send(socket, {
      type: "terminalInput",
      terminal: terminal.id,
      data: "exit\r",
    });
    await until("terminalClosed", (m) => m.terminal === terminal.id);
    send(socket, {
      type: "terminalInput",
      terminal: terminal.id,
      data: "too late\r",
    });

    // Discarding the session closes its terminals.
    const second = await open(93);
    send(socket, { type: "discard", request: 94, session: session.id });
    await until("terminalClosed", (m) => m.terminal === second.id);
    await until("sessionEnded", (m) => m.session === session.id);
    socket.close();
  },
);

await test(
  "a stop from a welcomed client stops the daemon, its agents and previews, and removes its connection file",
  { timeout: 30_000 },
  async () => {
    assert.ok(ready !== undefined);
    const socket = await connect(ready.port);
    const until = inbox(socket);
    send(socket, {
      type: "hello",
      token: ready.token,
      protocolVersion: PROTOCOL_VERSION,
    });
    send(socket, {
      type: "startSession",
      request: 10,
      project: repoRoot,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await until("sessionStarted")).message;
    const pid = Number(
      readFileSync(
        join(dataDir, "copies", session.id, "fake-agent.pid"),
        "utf8",
      ),
    );
    assert.ok(isAlive(pid), "the agent runs");
    // It will no longer exit when its input closes, so only the daemon stopping it ends it.
    send(socket, {
      type: "prompt",
      request: 11,
      session: session.id,
      text: "linger",
    });
    await until("turnEnded");
    // And a preview runs, which stopping the daemon must stop too.
    send(socket, {
      type: "startSession",
      request: 12,
      project: previewProject(),
      base: "HEAD",
      agent: "fake",
    });
    const previewed = (await until("sessionStarted", (m) => m.request === 12))
      .message.session;
    send(socket, { type: "startPreview", request: 13, session: previewed.id });
    const { message } = await until(
      "sessionChanged",
      (m) =>
        m.session.id === previewed.id && m.session.preview.type === "running",
    );
    assert.ok(message.session.preview.type === "running");
    const url = message.session.preview.url;
    assert.equal(await shown(url), "first");
    send(socket, { type: "stop" });
    assert.equal(await daemon.exited, 0);
    assert.ok(!existsSync(connectionFile));
    await assert.rejects(shown(url), "stopping the daemon stopped the preview");
    const leaked = isAlive(pid);
    if (leaked) {
      process.kill(pid);
    }
    assert.ok(!leaked, "stopping the daemon stopped its agent");
  },
);

await test(
  "a daemon the system asks to stop stops its previews first, and nothing outlives it",
  { timeout: 60_000 },
  async () => {
    const run = () => {
      const child = spawn(
        daemonProgram,
        ["--data-dir", signalDataDir, "--agent", `fake=${fakeAgent}`],
        { stdio: ["ignore", "pipe", "inherit"] },
      );
      started.push(child);
      const exited = new Promise<number | null>((resolve) => {
        child.once("exit", (code) => {
          resolve(code);
        });
      });
      return { child, exited, ready: readReady(child.stdout) };
    };
    const first = run();
    const { socket, until } = await client(await first.ready);
    send(socket, {
      type: "startSession",
      request: 80,
      project: previewProject(),
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await until("sessionStarted")).message;
    send(socket, { type: "startPreview", request: 81, session: session.id });
    const { message } = await until(
      "sessionChanged",
      (m) => m.session.preview.type === "running",
    );
    assert.ok(message.session.preview.type === "running");
    const url = message.session.preview.url;
    assert.equal(await shown(url), "first");
    assert.ok(first.child.pid !== undefined);
    const asked = askToTerminate(first.child.pid);
    const code = await first.exited;
    if (asked) {
      assert.equal(code, 0, "it stopped as asked rather than dying");
      assert.ok(!existsSync(join(signalDataDir, "daemon.json")));
      await assert.rejects(shown(url), "it stopped the preview before exiting");
    }
    // However it ended, nothing it ran survives the next start, which recovers what was left.
    const second = run();
    const again = await client(await second.ready);
    send(again.socket, { type: "stop" });
    assert.equal(await second.exited, 0);
    await assert.rejects(shown(url), "nothing it ran outlives it");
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

/** Connects, is welcomed, and reads the state, as a client that has just started does. */
async function client(at: DaemonReady) {
  const socket = await connect(at.port);
  const until = inbox(socket);
  send(socket, {
    type: "hello",
    token: at.token,
    protocolVersion: PROTOCOL_VERSION,
  });
  await until("welcome");
  const state = (await until("state")).message;
  return { socket, until, state };
}

/** Sends a prompt and returns the agent's text and the entries' indexes once the turn is over. */
async function prompted(
  socket: WebSocket,
  until: ReturnType<typeof inbox>,
  session: string,
  text: string,
) {
  send(socket, { type: "prompt", request: 1, session, text });
  const { message, seen } = await until(
    "turnEnded",
    (m) => m.session === session,
  );
  const transcript = seen.flatMap((m) =>
    isType(m, "transcript") && m.session === session ? [m] : [],
  );
  return {
    outcome: message.outcome,
    seen,
    indexes: transcript.map((m) => m.index),
    said: transcript
      .flatMap((m) => (m.entry.type === "agentText" ? [m.entry.text] : []))
      .join(""),
  };
}

await test(
  "a session comes back after the daemon restarts, resuming its agent where it can",
  { timeout: 120_000 },
  async () => {
    const agentFlag = ["--agent", `fake=${fakeAgent}`];
    const first = startDaemon(restartDataDir, ...agentFlag);
    const one = await client(await first.ready);
    send(one.socket, {
      type: "startSession",
      request: 1,
      project: repoRoot,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await one.until("sessionStarted")).message;
    assert.equal(session.title, null, "a new session has no title yet");
    const before = await prompted(one.socket, one.until, session.id, "whoami");
    const titles = before.seen.flatMap((m) =>
      isType(m, "sessionChanged") && m.session.id === session.id
        ? [m.session.title]
        : [],
    );
    assert.deepEqual(
      titles,
      ["whoami", "Fake work: whoami"],
      "named by its first prompt, then by the agent",
    );
    const [agentSession, texts] = before.said.split(" ");
    assert.equal(texts, "1");
    await prompted(one.socket, one.until, session.id, "write resumed.txt kept");

    // A point worth keeping: the copy as it is now, then renamed; an earlier one, then unmarked.
    const keptNow = async (
      request: number,
      name: string,
      snapshot: string | null,
    ) => {
      send(one.socket, {
        type: "keep",
        request,
        session: session.id,
        snapshot,
        name,
      });
      return (
        await one.until(
          "sessionChanged",
          (m) =>
            m.session.id === session.id &&
            m.session.snapshots.some((s) => s.kept === name.trim()),
        )
      ).message.session.snapshots;
    };
    const afterKeep = await keptNow(100, "  resumed file written  ", null);
    const kept = afterKeep.find((s) => s.kept === "resumed file written");
    assert.ok(kept !== undefined);
    assert.equal(
      kept.label,
      "turn 2",
      "nothing changed since the last turn, so it is kept",
    );
    await keptNow(101, "the good one", kept.id);
    const start = afterKeep[0];
    assert.ok(start !== undefined);
    await keptNow(102, "the beginning", start.id);
    send(one.socket, {
      type: "unkeep",
      request: 103,
      session: session.id,
      snapshot: start.id,
    });
    await one.until(
      "sessionChanged",
      (m) => m.session.snapshots[0]?.kept === null,
    );
    for (const [request, name, snapshot] of [
      [104, "   ", null],
      [105, "x", "nope"],
    ] as const) {
      send(one.socket, {
        type: "keep",
        request,
        session: session.id,
        snapshot,
        name,
      });
      await assert.rejects(
        one.until("sessionChanged", () => false),
        /refused/,
      );
    }
    send(one.socket, { type: "stop" });
    assert.equal(await first.exited, 0);

    // The daemon restarts: the session is there, its agent not running until the next prompt.
    const second = startDaemon(restartDataDir, ...agentFlag);
    const two = await client(await second.ready);
    const back = two.state.sessions.find((s) => s.id === session.id);
    assert.ok(back !== undefined, "the session is listed again");
    assert.equal(back.active, false);
    assert.equal(
      back.title,
      "Fake work: whoami",
      "the title survives a restart",
    );
    assert.ok(back.snapshots.some((s) => s.label === "turn 2"));
    assert.deepEqual(
      back.snapshots.flatMap((s) =>
        s.kept === null ? [] : [[s.label, s.kept]],
      ),
      [["turn 2", "the good one"]],
      "kept points survive a restart",
    );
    send(two.socket, { type: "history", request: 2, session: session.id });
    const history = (await two.until("history")).message.entries;
    assert.ok(history.some((e) => e.type === "prompt" && e.text === "whoami"));
    const resumed = await prompted(two.socket, two.until, session.id, "whoami");
    assert.ok(
      resumed.seen.some(
        (m) =>
          isType(m, "sessionChanged") &&
          m.session.id === session.id &&
          m.session.active,
      ),
      "its agent was started again",
    );
    assert.equal(
      resumed.said,
      `${String(agentSession)} 1`,
      "the agent resumed its own session, so no note was needed",
    );
    assert.equal(
      resumed.indexes[0],
      history.length,
      "the transcript carries on where it ended",
    );
    send(two.socket, { type: "stop" });
    assert.equal(await second.exited, 0);

    // An agent that cannot resume gets a new session of its own, and a note saying so.
    const third = startDaemonWith(
      { SENTA_FAKE_AGENT_NO_RESUME: "1" },
      restartDataDir,
      ...agentFlag,
    );
    const three = await client(await third.ready);
    // A turn cancelled while the agent is still starting ends as cancelled, without being sent.
    send(three.socket, {
      type: "prompt",
      request: 60,
      session: session.id,
      text: "wait",
    });
    send(three.socket, { type: "cancel", request: 61, session: session.id });
    assert.deepEqual(
      (await three.until("turnEnded", (m) => m.session === session.id)).message
        .outcome,
      { type: "cancelled" },
    );
    const fresh = await prompted(
      three.socket,
      three.until,
      session.id,
      "whoami",
    );
    const [newSession, withNote] = fresh.said.split(" ");
    assert.notEqual(newSession, agentSession);
    assert.equal(withNote, "2", "the prompt carried a note before its text");
    assert.ok(
      existsSync(join(restartDataDir, "copies", session.id, "resumed.txt")),
    );
    send(three.socket, { type: "stop" });
    assert.equal(await third.exited, 0);

    // An agent that can only load a session replays it; the replay is not recorded again.
    const fourth = startDaemonWith(
      { SENTA_FAKE_AGENT_LOAD_ONLY: "1" },
      restartDataDir,
      ...agentFlag,
    );
    const four = await client(await fourth.ready);
    // Woken without a prompt, as when a person starts typing (decision 0068).
    send(four.socket, { type: "wakeAgent", request: 70, session: session.id });
    const woken = await four.until(
      "sessionChanged",
      (m) => m.session.id === session.id && m.session.active,
    );
    assert.equal(woken.message.session.busy, false, "no turn was started");
    assert.deepEqual(entries(woken.seen, session.id), []);
    const loaded = await prompted(
      four.socket,
      four.until,
      session.id,
      "whoami",
    );
    assert.equal(
      loaded.said,
      `${String(newSession)} 1`,
      "the agent loaded its session",
    );
    send(four.socket, { type: "history", request: 3, session: session.id });
    const all = (await four.until("history")).message.entries;
    assert.ok(
      !JSON.stringify(all).includes("replayed from an earlier run"),
      "a replayed conversation is not recorded twice",
    );
    send(four.socket, { type: "stop" });
    assert.equal(await fourth.exited, 0);

    // A prompt sent while the agent is being woken uses that agent. A second one would bring a
    // second note, and nothing would stop the first.
    const fifth = startDaemonWith(
      { SENTA_FAKE_AGENT_NO_RESUME: "1" },
      restartDataDir,
      ...agentFlag,
    );
    const five = await client(await fifth.ready);
    send(five.socket, { type: "wakeAgent", request: 71, session: session.id });
    send(five.socket, { type: "wakeAgent", request: 72, session: session.id });
    const once = await prompted(five.socket, five.until, session.id, "whoami");
    assert.equal(once.said.split(" ")[1], "2", "one note, then the text");
    send(five.socket, { type: "stop" });
    assert.equal(await fifth.exited, 0);
  },
);

await test(
  "sub-agents are sessions of their own: announced, nested, redacted, and kept",
  { timeout: 60_000 },
  async () => {
    const agentFlag = ["--agent", `fake=${fakeAgent}`];
    const first = startDaemon(subagentDataDir, ...agentFlag);
    const one = await client(await first.ready);
    send(one.socket, {
      type: "startSession",
      request: 1,
      project: repoRoot,
      base: "HEAD",
      agent: "fake",
    });
    const { session } = (await one.until("sessionStarted")).message;
    assert.deepEqual(session.subagents, [], "a new session has no sub-agents");
    const turn = await prompted(
      one.socket,
      one.until,
      session.id,
      `delegate look up ${SECRET} please`,
    );
    assert.equal(turn.said, "delegated", "only the session's own words");
    const shown = entries(turn.seen, session.id);
    const fromSubagents = shown.flatMap((e) =>
      e.type === "fromSubagent" ? [e] : [],
    );
    const announced = shown.flatMap((e) => (e.type === "subagent" ? [e] : []));
    assert.equal(announced.length, 1, "the session's own sub-agent");
    const [started] = announced;
    assert.ok(started !== undefined);
    const helperId = started.id;
    assert.ok(helperId.endsWith("-helper"));
    assert.equal(started.title, "Helper");
    assert.equal(started.description, "look up [redacted] please");
    const helperSaid = fromSubagents
      .filter((e) => e.subagent === helperId)
      .flatMap((e) => (e.entry.type === "agentText" ? [e.entry.text] : []))
      .join("");
    assert.equal(
      helperSaid,
      "look up [redacted] please",
      "its streamed words, redacted though the secret was split",
    );
    const nested = fromSubagents.find(
      (e) => e.subagent === helperId && e.entry.type === "subagent",
    );
    assert.ok(nested !== undefined, "it started a sub-agent of its own");
    const readerId = nested.entry.type === "subagent" ? nested.entry.id : "";
    assert.ok(
      fromSubagents.some(
        (e) => e.subagent === readerId && e.entry.type === "toolCall",
      ),
      "whose work is its own",
    );
    assert.ok(!JSON.stringify(turn.seen).includes(SECRET));

    const changes = turn.seen.flatMap((m) =>
      isType(m, "sessionChanged") && m.session.id === session.id
        ? [m.session.subagents]
        : [],
    );
    const last = changes.at(-1) ?? [];
    assert.deepEqual(
      last.map((s) => [s.id, s.parent, s.title, s.state]),
      [
        [helperId, null, "Helper", "idle"],
        [readerId, helperId, "Reader", "idle"],
      ],
      "each finished, nested under the one that started it",
    );
    assert.ok(
      changes.some((list) => list.some((s) => s.state === "working")),
      "and was shown working first",
    );
    send(one.socket, { type: "stop" });
    assert.equal(await first.exited, 0);

    const second = startDaemon(subagentDataDir, ...agentFlag);
    const two = await client(await second.ready);
    const back = two.state.sessions.find((s) => s.id === session.id);
    assert.deepEqual(
      back?.subagents.map((s) => [s.id, s.parent, s.title, s.state]),
      [
        [helperId, null, "Helper", "idle"],
        [readerId, helperId, "Reader", "idle"],
      ],
      "sub-agents survive a restart",
    );
    send(two.socket, { type: "stop" });
    assert.equal(await second.exited, 0);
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
rmSync(restartDataDir, { recursive: true, force: true });
rmSync(subagentDataDir, { recursive: true, force: true });
rmSync(signalDataDir, { recursive: true, force: true });
rmSync(previewDataDir, { recursive: true, force: true });
