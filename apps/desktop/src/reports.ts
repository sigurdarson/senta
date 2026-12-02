// Local error reports: one JSON file per error, never uploaded. See docs/decisions/0027.
// Pure functions, so redaction and retention can be tested without Electron.

export type ReportSource = "main" | "renderer" | "process";

export interface ReportInput {
  source: ReportSource;
  time: Date;
  message: string;
  stack?: string | undefined;
  details?: Readonly<Record<string, string | number>> | undefined;
  appVersion: string;
  platform: string;
}

export const KEPT_REPORTS = 20;
const REDACTED = "[redacted]";

/** Replaces every occurrence of each secret, such as the daemon token, before anything is written. */
export function redact(text: string, secrets: readonly string[]): string {
  return secrets
    .filter((secret) => secret.length > 0)
    .reduce((result, secret) => result.split(secret).join(REDACTED), text);
}

export function formatReport(
  input: ReportInput,
  secrets: readonly string[],
): string {
  const report = {
    source: input.source,
    time: input.time.toISOString(),
    appVersion: input.appVersion,
    platform: input.platform,
    message: input.message,
    stack: input.stack,
    details: input.details,
  };
  return `${redact(JSON.stringify(report, null, 2), secrets)}\n`;
}

/** Sortable by time, unique enough for one process, and safe as a file name on every platform. */
export function reportFileName(
  time: Date,
  source: ReportSource,
  sequence: number,
): string {
  const stamp = time.toISOString().replace(/[:.]/g, "-");
  return `${stamp}-${source}-${String(sequence)}.json`;
}

/** The report files to delete so that only the newest `keep` remain. */
export function reportsToPrune(
  fileNames: readonly string[],
  keep: number,
): string[] {
  const reports = fileNames.filter((name) => name.endsWith(".json")).sort();
  return reports.slice(0, Math.max(0, reports.length - keep));
}
