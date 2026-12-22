// The page's connection to the daemon, exactly as a browser client will make it: over WebSocket,
// with the token (decision 0005). It keeps the view that the daemon's messages describe, and lets
// React read it as an external store.

import {
  PROTOCOL_VERSION,
  type ClientMessage,
  type DaemonMessage,
} from "@senta/protocol";
import type { Bridge, ConnectionStatus } from "../bridge.ts";
import { Requests } from "./requests.ts";
import { apply, initial, type View } from "./view.ts";

// Every message type the daemon sends. A record keyed by the type, so the compiler refuses to build
// until a new message type is added here too.
const KNOWN: Record<DaemonMessage["type"], true> = {
  welcome: true,
  rejected: true,
  state: true,
  failed: true,
  sessionStarted: true,
  transcript: true,
  history: true,
  turnEnded: true,
  sessionEnded: true,
  sessionChanged: true,
  changes: true,
  terminalOpened: true,
  terminalOutput: true,
  terminalAttached: true,
  terminalClosed: true,
  snapshot: true,
  restored: true,
};
const MESSAGE_TYPES: ReadonlySet<string> = new Set(Object.keys(KNOWN));

function isMessage(value: unknown): value is DaemonMessage {
  return (
    typeof value === "object" &&
    value !== null &&
    "type" in value &&
    typeof value.type === "string" &&
    MESSAGE_TYPES.has(value.type)
  );
}

export class Client {
  #view: View = initial;
  readonly #listeners = new Set<() => void>();
  #socket: WebSocket | undefined;
  #next = 1;
  /** What sessions show, asked for once each. */
  readonly requests = new Requests((make) => this.send(make));
  /** Who shows each terminal, given its output as it comes. Kept out of the view: it is large. */
  readonly #terminals = new Map<string, Set<(data: string) => void>>();

  /**
   * Shows a terminal: `write` gets what it printed recently, then what it prints from now on.
   * Returns a function that stops it.
   */
  attachTerminal(terminal: string, write: (data: string) => void): () => void {
    let attached = false;
    const early: string[] = [];
    const live = (data: string): void => {
      if (attached) {
        write(data);
      } else {
        early.push(data);
      }
    };
    const listeners = this.#terminals.get(terminal) ?? new Set();
    listeners.add(live);
    this.#terminals.set(terminal, listeners);
    const request = this.send((r) => ({
      type: "attachTerminal",
      request: r,
      terminal,
    }));
    this.#attaching.set(request, (data: string) => {
      // What it printed before attaching, then whatever arrived while waiting. Output printed
      // just as it attached can show twice; none is lost.
      write(data);
      attached = true;
      for (const chunk of early.splice(0)) {
        write(chunk);
      }
    });
    return () => {
      listeners.delete(live);
      this.#attaching.delete(request);
    };
  }

  readonly #attaching = new Map<number, (data: string) => void>();

  /** For React: called whenever the view changes. Returns a function that stops it. */
  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  /** For React: the current view. The same object until something changes. */
  readonly getSnapshot = (): View => this.#view;

  #set(view: View): void {
    this.#view = view;
    for (const listener of this.#listeners) {
      listener();
    }
  }

  /** Connects and is welcomed. Resolves with how that went, timed for the smoke test. */
  async connect(api: Bridge): Promise<ConnectionStatus> {
    const started = performance.now();
    const since = (): number => Math.round(performance.now() - started);
    const daemon = await api.daemon();
    const steps = { address: since(), open: 0, welcome: 0 };
    const socket = new WebSocket(`ws://127.0.0.1:${String(daemon.port)}`);
    this.#socket = socket;
    return new Promise((resolve) => {
      const fail = (reason: string): void => {
        this.#set({ ...this.#view, connection: { state: "failed", reason } });
        resolve({ state: "failed", reason });
      };
      socket.addEventListener("open", () => {
        steps.open = since();
        const hello: ClientMessage = {
          type: "hello",
          token: daemon.token,
          protocolVersion: PROTOCOL_VERSION,
        };
        socket.send(JSON.stringify(hello));
      });
      socket.addEventListener("message", (event) => {
        const data: unknown = event.data;
        const message: unknown =
          typeof data === "string" ? JSON.parse(data) : undefined;
        if (!isMessage(message)) {
          fail(`unexpected message: ${String(data)}`);
          return;
        }
        if (message.type === "terminalOutput") {
          for (const write of this.#terminals.get(message.terminal) ?? []) {
            write(message.data);
          }
          return;
        }
        if (message.type === "terminalAttached") {
          this.#attaching.get(message.request)?.(message.data);
          this.#attaching.delete(message.request);
          return;
        }
        if (message.type === "failed") {
          this.requests.refused(message.request);
        }
        if (
          message.type === "changes" &&
          this.requests.overtaken(message.session, message.request)
        ) {
          return;
        }
        if (message.type === "welcome") {
          steps.welcome = since();
          resolve({
            state: "connected",
            daemonVersion: message.daemonVersion,
            steps,
          });
        }
        this.#set(apply(this.#view, message));
      });
      socket.addEventListener("close", () => {
        fail("the daemon closed the connection");
      });
    });
  }

  /**
   * Sends a request, made by `make` around the number the client gives it, and returns that number,
   * which a `failed` reply would carry.
   */
  send(make: (request: number) => ClientMessage): number {
    const number = this.#next;
    this.#next += 1;
    this.#socket?.send(JSON.stringify(make(number)));
    return number;
  }
}
