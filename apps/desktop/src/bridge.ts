// The only surface the preload script exposes to the page. Types only; shared by both sides.

import type { DaemonReady } from "@senta/protocol";

export type ConnectionStatus =
  | { state: "connected"; daemonVersion: string }
  | { state: "failed"; reason: string };

export interface Bridge {
  /** Where the page can reach the daemon this app started, and the token to present. */
  daemon(): Promise<DaemonReady>;
  /** Tells the main process how connecting went. Used by the smoke test. */
  reportStatus(status: ConnectionStatus): void;
}

// Must match the property declared on Window in renderer.ts.
export const BRIDGE_KEY = "senta";

export const CHANNELS: { readonly daemon: string; readonly status: string } = {
  daemon: "daemon:connection",
  status: "daemon:status",
};

export function isConnectionStatus(value: unknown): value is ConnectionStatus {
  if (typeof value !== "object" || value === null || !("state" in value)) {
    return false;
  }
  if (value.state === "connected") {
    return "daemonVersion" in value && typeof value.daemonVersion === "string";
  }
  return (
    value.state === "failed" &&
    "reason" in value &&
    typeof value.reason === "string"
  );
}
