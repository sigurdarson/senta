import assert from "node:assert/strict";
import { test } from "node:test";
import {
  formatReport,
  redact,
  reportFileName,
  reportsToPrune,
} from "./reports.ts";

const time = new Date("2026-12-02T10:20:30.456Z");

await test("secrets are redacted everywhere in a report", () => {
  const token = "a".repeat(64);
  const report = formatReport(
    {
      source: "renderer",
      time,
      message: `could not connect with ${token}`,
      stack: `Error: ${token}\n    at connect`,
      details: { url: `ws://127.0.0.1:1234/?t=${token}` },
      appVersion: "0.0.0",
      platform: "darwin",
    },
    [token],
  );
  assert.equal(report.includes(token), false, report);
  assert.equal(report.split("[redacted]").length - 1, 3);
});

await test("an empty secret redacts nothing", () => {
  assert.equal(redact("unchanged", [""]), "unchanged");
});

await test("a report is readable JSON with its source, time, and message", () => {
  const parsed: unknown = JSON.parse(
    formatReport(
      {
        source: "main",
        time,
        message: "boom",
        appVersion: "0.0.0",
        platform: "linux",
      },
      [],
    ),
  );
  assert.deepEqual(parsed, {
    source: "main",
    time: "2026-12-02T10:20:30.456Z",
    appVersion: "0.0.0",
    platform: "linux",
    message: "boom",
  });
});

await test("file names sort by time and contain no characters Windows forbids", () => {
  const name = reportFileName(time, "process", 2);
  assert.equal(name, "2026-12-02T10-20-30-456Z-process-2.json");
  assert.doesNotMatch(name, /[<>:"/\\|?*]/);
  assert.ok(reportFileName(new Date("2026-12-03T00:00:00Z"), "main", 1) > name);
});

await test("only the newest reports are kept", () => {
  const names = ["c.json", "a.json", "b.json", "notes.txt"];
  assert.deepEqual(reportsToPrune(names, 2), ["a.json"]);
  assert.deepEqual(reportsToPrune(names, 5), []);
});
