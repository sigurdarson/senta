// Writes local error reports and turns on Electron's crash dumps. Nothing is ever uploaded.
// Reports are diagnostics, not product state (decision 0027).

import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { app, crashReporter } from "electron";
import { platformName } from "./platform.ts";
import {
  formatReport,
  KEPT_REPORTS,
  reportFileName,
  reportsToPrune,
  type ReportSource,
} from "./reports.ts";

export interface ErrorReporter {
  /** The folder reports are written to. The daemon writes its own reports here too. */
  readonly dir: string;
  /** How many reports this run has written. */
  readonly written: number;
  /** A value that must never appear in a report, such as the daemon token. */
  addSecret(secret: string): void;
  report(
    source: ReportSource,
    message: string,
    stack?: string,
    details?: Readonly<Record<string, string | number>>,
  ): void;
}

/** Must run before the app is ready, so the crash handler watches every process from the start. */
export function startErrorReporting(): ErrorReporter {
  const dir = join(app.getPath("userData"), "reports");
  mkdirSync(dir, { recursive: true });
  app.setPath("crashDumps", join(dir, "crashes"));
  crashReporter.start({ uploadToServer: false });
  for (const name of reportsToPrune(readdirSync(dir), KEPT_REPORTS)) {
    rmSync(join(dir, name), { force: true });
  }

  const secrets: string[] = [];
  let written = 0;
  return {
    dir,
    get written() {
      return written;
    },
    addSecret(secret) {
      secrets.push(secret);
    },
    report(source, message, stack, details) {
      written += 1;
      const time = new Date();
      const text = formatReport(
        {
          source,
          time,
          message,
          stack,
          details,
          appVersion: app.getVersion(),
          platform: platformName(),
        },
        secrets,
      );
      try {
        writeFileSync(join(dir, reportFileName(time, source, written)), text);
      } catch (error: unknown) {
        // Reporting must never take the app down with it.
        console.error("could not write an error report:", error);
      }
    },
  };
}

export function describeError(error: unknown): {
  message: string;
  stack?: string;
} {
  return error instanceof Error
    ? {
        message: error.message,
        ...(error.stack === undefined ? {} : { stack: error.stack }),
      }
    : { message: String(error) };
}
