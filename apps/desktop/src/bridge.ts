// The only surface the preload script exposes to the page. Types only; shared by both sides.

import type { DaemonReady } from "@senta/protocol";

export type ConnectionStatus =
  | {
      state: "connected";
      daemonVersion: string;
      /** Milliseconds from asking for the daemon's address to each connection step, for the smoke test. */
      steps: { address: number; open: number; welcome: number };
    }
  | { state: "failed"; reason: string };

export interface Bridge {
  /** Where the page can reach the daemon this app started, and the token to present. */
  daemon(): Promise<DaemonReady>;
  /** Tells the main process how connecting went. Used by the smoke test. */
  reportStatus(status: ConnectionStatus): void;
  /** Records an error from the page in the local error reports. */
  reportError(error: PageError): void;
}

export interface PageError {
  message: string;
  stack?: string;
}

// Must match the property declared on Window in renderer.ts.
export const BRIDGE_KEY = "senta";

export const CHANNELS: {
  readonly daemon: string;
  readonly status: string;
  readonly error: string;
} = {
  daemon: "daemon:connection",
  status: "daemon:status",
  error: "page:error",
};

export function isConnectionStatus(value: unknown): value is ConnectionStatus {
  if (typeof value !== "object" || value === null || !("state" in value)) {
    return false;
  }
  if (value.state === "connected") {
    return (
      "daemonVersion" in value &&
      typeof value.daemonVersion === "string" &&
      "steps" in value &&
      typeof value.steps === "object" &&
      value.steps !== null
    );
  }
  return (
    value.state === "failed" &&
    "reason" in value &&
    typeof value.reason === "string"
  );
}

export function isPageError(value: unknown): value is PageError {
  return (
    typeof value === "object" &&
    value !== null &&
    "message" in value &&
    typeof value.message === "string" &&
    (!("stack" in value) ||
      value.stack === undefined ||
      typeof value.stack === "string")
  );
}
