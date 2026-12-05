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
  /** Asks the person to choose a folder. Resolves with its path, or undefined if they cancel. */
  chooseFolder(): Promise<string | undefined>;
  /** Opens a session's preview in the person's browser. Anything but a preview address is ignored. */
  openPreview(url: string): void;
  /** Opens a pull request in the person's browser. Anything but a pull request's address is ignored. */
  openPullRequest(url: string): void;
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
  readonly folder: string;
  readonly preview: string;
  readonly pullRequest: string;
} = {
  daemon: "daemon:connection",
  status: "daemon:status",
  error: "page:error",
  folder: "dialog:folder",
  preview: "shell:preview",
  pullRequest: "shell:pull-request",
};

/**
 * Whether `url` is a session's preview address as the daemon gives it: plain http, on a hostname
 * under localhost, which only this machine can reach (decision 0037). The page shows only such
 * addresses in its frames, and only such addresses are opened in a browser.
 */
export function isPreviewUrl(url: string): boolean {
  if (!URL.canParse(url)) {
    return false;
  }
  const parsed = new URL(url);
  return (
    parsed.protocol === "http:" &&
    parsed.hostname.endsWith(".localhost") &&
    parsed.username === "" &&
    parsed.password === ""
  );
}

/**
 * Whether `url` looks like a pull request's address, as the GitHub command-line tool gives it: https,
 * with a path ending in /pull/ and a number. Only such addresses are opened in a browser.
 */
export function isPullRequestUrl(url: string): boolean {
  if (!URL.canParse(url)) {
    return false;
  }
  const parsed = new URL(url);
  return (
    parsed.protocol === "https:" &&
    parsed.username === "" &&
    parsed.password === "" &&
    /^\/[^/]+\/[^/]+\/pull\/\d+\/?$/.test(parsed.pathname)
  );
}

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
