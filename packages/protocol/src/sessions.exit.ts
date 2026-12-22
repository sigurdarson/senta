// Phase 3's exit test: several agents run in parallel on a fixture, any turn can be undone, and
// closing and reopening the interface loses nothing. It drives the real daemon exactly as the
// interface does, over its protocol, with the fake agent (decision 0042), on a repository made from
// the vite-react fixture. It runs as its own step, like Phase 2's exit test (decision 0039), so its
// name does not end in .test.ts and the main check does not pick it up.

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
  type DaemonReady,
  type Session,
  type TranscriptEntry,
} from "./index.ts";

const root = join(import.meta.dirname, "..", "..", "..");
const AGENTS = 3;

function git(dir: string, ...args: string[]): string {
  return execFileSync("git", args, { cwd: dir, encoding: "utf8" });
}

/** A repository holding the fixture's committed files, as a person's project would be. */
function fixtureRepository(into: string): string {
  const project = join(into, "project");
  const fixture = join(root, "fixtures", "vite-react");
  for (const file of git(fixture, "ls-files").split("\n").filter(Boolean)) {
    mkdirSync(dirname(join(project, file)), { recursive: true });
    copyFileSync(join(fixture, file), join(project, file));
  }
  git(project, "init", "--quiet", "--initial-branch=main");
  git(project, "add", ".");
  git(
    project,
    "-c",
    "user.name=Exit test",
    "-c",
    "user.email=exit-test@example.invalid",
    "commit",
    "--quiet",
    "--message",
    "Fixture",
  );
  return project;
}

function built(name: string, pkg: string): string {
  const output = execFileSync(
    "cargo",
    ["build", "--quiet", "--locked", "--package", pkg, "--message-format=json"],
    { cwd: root, encoding: "utf8" },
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

/** A client of the daemon, as the interface is: it connects, is welcomed, and reads the state. */
class Client {
  readonly #socket: WebSocket;
  readonly #queue: unknown[] = [];
  #wake: (() => void) | undefined;
  #next = 1;

  private constructor(socket: WebSocket) {
    this.#socket = socket;
    socket.addEventListener("message", (event) => {
      const data: unknown = event.data;
      this.#queue.push(typeof data === "string" ? JSON.parse(data) : data);
      this.#wake?.();
    });
  }

  static async open(
    at: DaemonReady,
  ): Promise<{ client: Client; state: Of<"state"> }> {
    const socket = new WebSocket(`ws://127.0.0.1:${String(at.port)}`);
    await new Promise<void>((resolve, reject) => {
      socket.addEventListener("open", () => {
        resolve();
      });
      socket.addEventListener("error", () => {
        reject(new Error("could not connect to the daemon"));
      });
    });
    const client = new Client(socket);
    client.send({
      type: "hello",
      token: at.token,
      protocolVersion: PROTOCOL_VERSION,
    });
    await client.until("welcome");
    const state = (await client.until("state")).message;
    return { client, state };
  }

  send(message: ClientMessage): void {
    this.#socket.send(JSON.stringify(message));
  }

  request(make: (request: number) => ClientMessage): number {
    const request = this.#next;
    this.#next += 1;
    this.send(make(request));
    return request;
  }

  /**
   * Waits for the first message not yet taken that has `type` and matches, and takes it. Other
   * messages stay, in order, for later calls; `seen` is those that arrived before it. A refused
   * request fails the test at once.
   */
  async until<T extends DaemonMessage["type"]>(
    type: T,
    where: (message: Of<T>) => boolean = () => true,
  ): Promise<{ message: Of<T>; seen: unknown[] }> {
    for (;;) {
      const refused = this.#queue.find((m) => isType(m, "failed"));
      if (isType(refused, "failed")) {
        throw new Error(`the daemon refused a request: ${refused.reason}`);
      }
      const at = this.#queue.findIndex((m) => isType(m, type) && where(m));
      const message = this.#queue[at];
      if (at >= 0 && isType(message, type)) {
        const seen = this.#queue.slice(0, at + 1);
        this.#queue.splice(at, 1);
        return { message, seen };
      }
      await new Promise<void>((resolve) => {
        this.#wake = resolve;
      });
    }
  }

  async history(session: string): Promise<TranscriptEntry[]> {
    const request = this.request((r) => ({
      type: "history",
      request: r,
      session,
    }));
    return (await this.until("history", (m) => m.request === request)).message
      .entries;
  }

  async close(): Promise<void> {
    const closed = new Promise<void>((resolve) => {
      this.#socket.addEventListener("close", () => {
        resolve();
      });
    });
    this.#socket.close();
    await closed;
  }
}

/** Sends a prompt to each session and waits until every one of those turns has ended. */
async function turns(
  client: Client,
  prompts: Map<string, string>,
): Promise<void> {
  const waiting = new Set(prompts.keys());
  for (const [session, text] of prompts) {
    client.request((request) => ({ type: "prompt", request, session, text }));
  }
  while (waiting.size > 0) {
    const { message } = await client.until("turnEnded", (m) =>
      waiting.has(m.session),
    );
    assert.deepEqual(message.outcome, { type: "completed" }, message.session);
    waiting.delete(message.session);
  }
}

function startDaemon(data: string, daemon: string, agent: string) {
  const child = spawn(
    daemon,
    ["--data-dir", data, "--agent", `fake=${agent}`],
    {
      stdio: ["ignore", "pipe", "inherit"],
    },
  );
  const exited = new Promise<number | null>((resolve) => {
    child.once("exit", (code) => {
      resolve(code);
    });
  });
  const ready = new Promise<DaemonReady>((resolve, reject) => {
    createInterface({ input: child.stdout }).once("line", (line) => {
      const parsed: unknown = JSON.parse(line);
      if (
        typeof parsed === "object" &&
        parsed !== null &&
        "port" in parsed &&
        typeof parsed.port === "number" &&
        "token" in parsed &&
        typeof parsed.token === "string"
      ) {
        resolve({ port: parsed.port, token: parsed.token });
      } else {
        reject(new Error(`unexpected ready line: ${line}`));
      }
    });
  });
  return { child, exited, ready };
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function labels(session: Session): string[] {
  return session.snapshots.map((snapshot) => snapshot.label);
}

const work = mkdtempSync(join(tmpdir(), "senta-exit-3-"));
const began = performance.now();
/** Says how long each stage took, so a slow stage in CI can be found. */
function stage(name: string): void {
  console.log(
    `exit test: ${name} at ${String(Math.round(performance.now() - began))} ms`,
  );
}
const data = join(work, "daemon");
const started: ReturnType<typeof startDaemon>[] = [];

await test(
  "Phase 3: agents in parallel on a fixture, every turn undoable, nothing lost across restarts",
  { timeout: 300_000 },
  async () => {
    const project = fixtureRepository(work);
    const daemonPath = built("daemon", "daemon");
    const agentPath = built("fake-agent", "agents");
    const first = startDaemon(data, daemonPath, agentPath);
    started.push(first);
    const ready = await first.ready;
    const { client: one } = await Client.open(ready);

    stage("daemon ready");
    // Several agents, each in its own copy of the fixture, all started at once.
    const requests = Array.from({ length: AGENTS }, () =>
      one.request((request) => ({
        type: "startSession",
        request,
        project,
        base: "main",
        agent: "fake",
      })),
    );
    const sessions: string[] = [];
    for (const request of requests) {
      sessions.push(
        (await one.until("sessionStarted", (m) => m.request === request))
          .message.session.id,
      );
    }
    const copy = (session: string): string => join(data, "copies", session);
    const read = (session: string, file: string): string | undefined =>
      existsSync(join(copy(session), file))
        ? readFileSync(join(copy(session), file), "utf8")
        : undefined;

    stage("sessions started");
    // Three turns in every session, run in parallel across sessions.
    const steps = [
      (i: number) => `write src/notes.txt agent ${String(i)} first`,
      (i: number) => `write src/notes.txt agent ${String(i)} second`,
      (i: number) => `write src/extra.txt agent ${String(i)} extra`,
    ];
    for (const step of steps) {
      await turns(one, new Map(sessions.map((s, i) => [s, step(i)])));
    }
    sessions.forEach((session, i) => {
      assert.equal(read(session, "src/notes.txt"), `agent ${String(i)} second`);
      assert.equal(read(session, "src/extra.txt"), `agent ${String(i)} extra`);
    });
    assert.ok(
      !existsSync(join(project, "src", "notes.txt")),
      "the project itself is never changed",
    );

    stage("parallel turns done");
    // Any turn can be undone: each session goes back one turn at a time, to its start.
    const { state: before } = await Client.open(ready);
    for (const [i, session] of sessions.entries()) {
      const snapshots =
        before.sessions.find((s) => s.id === session)?.snapshots ?? [];
      const at = (label: string): string => {
        const found = snapshots.find((s) => s.label === label);
        assert.ok(found !== undefined, `${session} has a snapshot ${label}`);
        return found.id;
      };
      const expected: [string, string | undefined, string | undefined][] = [
        ["turn 2", `agent ${String(i)} second`, undefined],
        ["turn 1", `agent ${String(i)} first`, undefined],
        ["start", undefined, undefined],
      ];
      for (const [label, notes, extra] of expected) {
        one.request((request) => ({
          type: "restore",
          request,
          session,
          snapshot: at(label),
        }));
        await one.until("restored", (m) => m.session === session);
        assert.equal(
          read(session, "src/notes.txt"),
          notes,
          `${session} at ${label}`,
        );
        assert.equal(
          read(session, "src/extra.txt"),
          extra,
          `${session} at ${label}`,
        );
      }
      // And undoing is itself undone, back to where the turns ended.
      one.request((request) => ({
        type: "restore",
        request,
        session,
        snapshot: at("turn 3"),
      }));
      await one.until("restored", (m) => m.session === session);
      assert.equal(read(session, "src/extra.txt"), `agent ${String(i)} extra`);
    }

    stage("every turn undone");
    // Closing the interface while an agent works loses nothing: the turn carries on, and the
    // interface opened again sees everything, including what happened while it was closed.
    const slow = sessions[0];
    assert.ok(slow !== undefined);
    one.request((request) => ({
      type: "prompt",
      request,
      session: slow,
      text: "sleep 1500",
    }));
    await one.until(
      "transcript",
      (m) => m.session === slow && m.entry.type === "prompt",
    );
    const seenBefore = new Map<string, TranscriptEntry[]>();
    for (const session of sessions) {
      seenBefore.set(session, await one.history(session));
    }
    await one.close();
    const { client: two, state: reopened } = await Client.open(ready);
    assert.deepEqual(
      reopened.sessions.map((s) => s.id).sort(),
      [...sessions].sort(),
    );
    await two.until("turnEnded", (m) => m.session === slow);
    for (const session of sessions) {
      const history = await two.history(session);
      const earlier = seenBefore.get(session) ?? [];
      assert.deepEqual(history.slice(0, earlier.length), earlier, session);
    }
    const stateAfter = (await Client.open(ready)).state;

    stage("interface reopened");
    // Restarting the daemon itself loses nothing either: sessions, snapshots and transcripts return.
    two.send({ type: "stop" });
    assert.equal(await first.exited, 0);
    const second = startDaemon(data, daemonPath, agentPath);
    started.push(second);
    const { client: three, state: afterRestart } = await Client.open(
      await second.ready,
    );
    for (const session of sessions) {
      const was = stateAfter.sessions.find((s) => s.id === session);
      const now = afterRestart.sessions.find((s) => s.id === session);
      assert.ok(was !== undefined && now !== undefined, session);
      assert.deepEqual(labels(now), labels(was), session);
      assert.equal(
        now.active,
        false,
        "its agent starts again with the next prompt",
      );
      assert.ok((await three.history(session)).length > 0);
    }
    await turns(
      three,
      new Map(sessions.map((s, i) => [s, `write src/after.txt ${String(i)}`])),
    );

    stage("daemon restarted");
    // Discarding every session leaves nothing behind: no agent, no copy, no snapshot repository.
    const pids = sessions.map((session) =>
      // The fake agent keeps it in the copy's git folder.
      Number(
        readFileSync(
          join(
            git(copy(session), "rev-parse", "--absolute-git-dir").trim(),
            "fake-agent.pid",
          ),
          "utf8",
        ),
      ),
    );
    for (const session of sessions) {
      three.request((request) => ({ type: "discard", request, session }));
      await three.until("sessionEnded", (m) => m.session === session);
    }
    three.send({ type: "stop" });
    assert.equal(await second.exited, 0);
    assert.deepEqual(pids.filter(isAlive), [], "every agent was stopped");
    assert.deepEqual(readdirSync(join(data, "copies")), []);
    assert.deepEqual(readdirSync(join(data, "snapshots")), []);
    assert.deepEqual(readdirSync(join(data, "transcripts")), []);
    assert.equal(git(project, "worktree", "list").trim().split("\n").length, 1);
    stage("cleaned up");
  },
);

for (const daemon of started) {
  if (daemon.child.exitCode === null && daemon.child.signalCode === null) {
    daemon.child.kill();
  }
}
rmSync(work, { recursive: true, force: true });
