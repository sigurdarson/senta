// "Documents describe intent, decisions, constraints, and reasons. They contain no code samples"
// (AGENTS.md). Code in documents goes stale and misleads, so fenced code blocks are rejected.

import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { test } from "node:test";

const root = join(import.meta.dirname, "..", "..");
const ROOT_DOCUMENTS = [
  "AGENTS.md",
  "README.md",
  "CONTRIBUTING.md",
  "SECURITY.md",
];
// A fence opens with three or more backticks or tildes, indented by at most three spaces.
const FENCE = /^ {0,3}(?:`{3,}|~{3,})/;

export function codeBlocks(path: string, text: string): string[] {
  return text
    .split("\n")
    .flatMap((line, index) =>
      FENCE.test(line) ? [`${path}:${String(index + 1)}`] : [],
    );
}

function markdownFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((entry) => {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      return markdownFiles(path);
    }
    return entry.endsWith(".md") ? [path] : [];
  });
}

await test("fenced code blocks are found, inline code is not", () => {
  assert.deepEqual(codeBlocks("a.md", "Run `pnpm check` first."), []);
  assert.deepEqual(codeBlocks("a.md", "text\n```sh\npnpm check\n```"), [
    "a.md:2",
    "a.md:4",
  ]);
  assert.deepEqual(codeBlocks("a.md", "   ~~~\nx\n   ~~~"), [
    "a.md:1",
    "a.md:3",
  ]);
  assert.deepEqual(
    codeBlocks("a.md", "    ``` is indented code, not a fence"),
    [],
  );
});

await test("no document in the repository contains a code sample", () => {
  const documents = [
    ...ROOT_DOCUMENTS.map((name) => join(root, name)).filter((path) =>
      existsSync(path),
    ),
    ...markdownFiles(join(root, "docs")),
  ];
  const found = documents.flatMap((path) =>
    codeBlocks(relative(root, path), readFileSync(path, "utf8")),
  );
  assert.deepEqual(found, []);
});
