// The session the smoke test opens to time it: a real one, made by the real daemon with the fake
// agent (decision 0042), as long as a session a person has worked in for a while (decision 0065).

import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
} from "@senta/protocol";
import { executableName } from "./platform.ts";

const TURNS_THAT_WRITE = 10;
const REPLY = Array(12)
  .fill(
    "The headline stays short and says plainly where forms are hosted, so a reader knows it first.",
  )
  .join(" ");
const TIMEOUT_MS = 60_000;

const programs = join(import.meta.dirname, "..", "..", "..", "target", "debug");

/** Makes a small project with one file per turn that writes, so the session changes them all. */
function makeProject(folder: string): void {
  mkdirSync(join(folder, "src"), { recursive: true });
  for (let turn = 1; turn <= TURNS_THAT_WRITE; turn += 1) {
    writeFileSync(join(folder, "src", `part-${String(turn)}.ts`), "before\n");
  }
  // A hook that runs this sets variables that would point git at this repository instead.
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")),
  );
  const git = (...args: string[]): void => {
    execFileSync("git", args, { cwd: folder, env, stdio: "ignore" });
  };
  git("init", "--quiet");
  git("add", ".");
  git(
    "-c",
    "user.name=smoke",
    "-c",
    "user.email=smoke@localhost",
    "-c",
    "commit.gpgsign=false",
    "commit",
    "--quiet",
    "-m",
    "Start",
  );
}

/** What the person asks, turn by turn: a change to one file, then a longer reply. */
function prompts(): string[] {
  return Array.from({ length: TURNS_THAT_WRITE }, (_, index) => [
    `write src/part-${String(index + 1)}.ts after turn ${String(index + 1)}`,
    `say ${REPLY}`,
  ]).flat();
}

function isDaemonMessage(value: unknown): value is DaemonMessage {
  return (
    typeof value === "object" &&
    value !== null &&
    "type" in value &&
    typeof value.type === "string"
  );
}

/** Works through a session in the daemon at `port`, then asks the daemon to stop. */
async function work(
  port: number,
  token: string,
  project: string,
): Promise<void> {
  const socket = new WebSocket(`ws://127.0.0.1:${String(port)}`);
  const send = (message: ClientMessage): void => {
    socket.send(JSON.stringify(message));
  };
  const left = prompts();
  let session: string | undefined;
  await new Promise<void>((resolve, reject) => {
    const next = (): void => {
      const text = left.shift();
      if (text === undefined) {
        send({ type: "stop" });
        resolve();
      } else if (session !== undefined) {
        send({ type: "prompt", request: 2, session, text });
      }
    };
    socket.addEventListener("open", () => {
      send({ type: "hello", token, protocolVersion: PROTOCOL_VERSION });
      send({
        type: "startSession",
        request: 1,
        project,
        base: "HEAD",
        agent: "fake",
      });
    });
    socket.addEventListener("error", () => {
      reject(new Error("could not reach the daemon"));
    });
    socket.addEventListener("message", (event) => {
      const data: unknown = event.data;
      const message: unknown =
        typeof data === "string" ? JSON.parse(data) : undefined;
      if (!isDaemonMessage(message)) {
        return;
      }
      if (message.type === "failed") {
        reject(new Error(message.reason));
      } else if (message.type === "sessionStarted") {
        session = message.session.id;
        next();
      } else if (message.type === "turnEnded") {
        if (message.outcome.type === "completed") {
          next();
        } else {
          reject(new Error(`a turn ended as ${message.outcome.type}`));
        }
      }
    });
  });
}

/** Fills the daemon data folder `daemonData` with one session, on a project made in `project`. */
export async function seedSession(
  daemonData: string,
  project: string,
): Promise<void> {
  makeProject(project);
  const child = spawn(
    join(programs, executableName("daemon")),
    [
      "--data-dir",
      daemonData,
      "--agent",
      `fake=${join(programs, executableName("fake-agent"))}`,
    ],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  const exited = new Promise<void>((resolve) => {
    child.once("exit", () => {
      resolve();
    });
  });
  // A daemon that does not finish is stopped, which ends its output or the wait for its exit.
  const timeout = setTimeout(() => {
    console.error("smoke test: the session to open took too long to make");
    child.kill();
  }, TIMEOUT_MS);
  try {
    for await (const line of createInterface({ input: child.stdout })) {
      const ready: unknown = JSON.parse(line);
      if (
        typeof ready !== "object" ||
        ready === null ||
        !("port" in ready) ||
        !("token" in ready) ||
        typeof ready.port !== "number" ||
        typeof ready.token !== "string"
      ) {
        throw new Error("the daemon announced an invalid connection");
      }
      await Promise.race([
        work(ready.port, ready.token, project),
        exited.then(() => {
          throw new Error("the daemon exited before the session was made");
        }),
      ]);
      await exited;
      return;
    }
    throw new Error("the daemon exited before announcing where to connect");
  } finally {
    clearTimeout(timeout);
    child.kill();
  }
}
