// The page. It connects to the daemon exactly as a browser client will: over WebSocket, with the token.

import { PROTOCOL_VERSION, type ClientMessage } from "@senta/protocol";
import type { Bridge, ConnectionStatus } from "../bridge.ts";

// The preload script exposes the bridge under this name. See bridge.ts.
declare global {
  interface Window {
    readonly senta: Bridge;
  }
}

function welcomeVersion(data: unknown): string | undefined {
  if (typeof data !== "string") {
    return undefined;
  }
  const message: unknown = JSON.parse(data);
  if (
    typeof message === "object" &&
    message !== null &&
    "type" in message &&
    message.type === "welcome" &&
    "daemonVersion" in message &&
    typeof message.daemonVersion === "string"
  ) {
    return message.daemonVersion;
  }
  return undefined;
}

async function connect(api: Bridge): Promise<ConnectionStatus> {
  const started = performance.now();
  const since = (): number => Math.round(performance.now() - started);
  const daemon = await api.daemon();
  const steps = { address: since(), open: 0, welcome: 0 };
  const socket = new WebSocket(`ws://127.0.0.1:${String(daemon.port)}`);
  return new Promise((resolve) => {
    socket.addEventListener("open", () => {
      steps.open = since();
      const hello: ClientMessage = {
        type: "hello",
        token: daemon.token,
        protocolVersion: PROTOCOL_VERSION,
      };
      socket.send(JSON.stringify(hello));
    });
    socket.addEventListener(
      "message",
      (event) => {
        const data: unknown = event.data;
        steps.welcome = since();
        const version = welcomeVersion(data);
        resolve(
          version === undefined
            ? { state: "failed", reason: `unexpected reply: ${String(data)}` }
            : { state: "connected", daemonVersion: version, steps },
        );
      },
      { once: true },
    );
    socket.addEventListener("close", () => {
      resolve({ state: "failed", reason: "the daemon closed the connection" });
    });
  });
}

// Uncaught errors on the page go to the local error reports.
window.addEventListener("error", (event) => {
  const error: unknown = event.error;
  window.senta.reportError({
    message: event.message,
    ...(error instanceof Error && error.stack !== undefined
      ? { stack: error.stack }
      : {}),
  });
});
window.addEventListener("unhandledrejection", (event) => {
  const reason: unknown = event.reason;
  window.senta.reportError(
    reason instanceof Error
      ? {
          message: reason.message,
          ...(reason.stack === undefined ? {} : { stack: reason.stack }),
        }
      : { message: String(reason) },
  );
});

async function start(): Promise<void> {
  const api = window.senta;
  const status = await connect(api).catch(
    (error: unknown): ConnectionStatus => ({
      state: "failed",
      reason: String(error),
    }),
  );
  const line = document.getElementById("status");
  if (line !== null) {
    line.textContent =
      status.state === "connected"
        ? `Connected to daemon ${status.daemonVersion}.`
        : `Could not connect to the daemon: ${status.reason}`;
  }
  api.reportStatus(status);
}

void start();
