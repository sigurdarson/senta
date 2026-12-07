// The window's colours are named once, as tokens in the stylesheet's :root blocks, one for each theme
// (decision 0057). Everything else uses the tokens, so the light and dark themes stay in step and a
// colour cannot be added for one theme and forgotten in the other.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const root = join(import.meta.dirname, "..", "..");
const stylesheet = join(
  root,
  "apps",
  "desktop",
  "src",
  "renderer",
  "styles.css",
);

const RAW_COLOUR =
  /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb)\(|\b(?:white|black)\b(?![-\w])/i;

/** Raw colours outside the token blocks, and tokens the dark theme sets that the light one lacks. */
export function strayColours(css: string): string[] {
  const problems: string[] = [];
  const themes: Set<string>[] = [];
  let inRoot = false;
  let depth = 0;
  let rootDepth = 0;
  css.split("\n").forEach((line, index) => {
    const code = line.replace(/\/\*.*?\*\//g, "");
    if (/:root\s*\{/.test(code)) {
      inRoot = true;
      rootDepth = depth;
      themes.push(new Set());
    }
    if (inRoot) {
      const name = /^\s*(--[\w-]+)\s*:/.exec(code)?.[1];
      if (name !== undefined) {
        themes.at(-1)?.add(name);
      }
    } else if (RAW_COLOUR.test(code.replace(/white-space/g, ""))) {
      problems.push(
        `line ${String(index + 1)}: ${line.trim()} (use a colour token)`,
      );
    }
    depth +=
      (code.match(/\{/g) ?? []).length - (code.match(/\}/g) ?? []).length;
    if (inRoot && depth <= rootDepth) {
      inRoot = false;
    }
  });
  const [light, ...others] = themes;
  for (const dark of others) {
    for (const name of dark) {
      if (light !== undefined && !light.has(name)) {
        problems.push(`${name} is set for the dark theme only`);
      }
    }
  }
  return problems;
}

await test("raw colours outside the tokens, and dark-only colours, are found", () => {
  const sample = [
    ":root {",
    "  --paper: oklch(0.97 0 0);",
    "  --line: color-mix(in oklch, var(--paper) 10%, transparent);",
    "}",
    "@media (prefers-color-scheme: dark) {",
    "  :root {",
    "    --paper: oklch(0.13 0 0);",
    "    --extra: #123456;",
    "  }",
    "}",
    ".a { color: var(--paper); white-space: nowrap; }",
    ".b { color: #fff; background: rgb(0 0 0); }",
    ".c { color: white; }",
  ].join("\n");
  const found = strayColours(sample);
  assert.equal(found.length, 3, found.join("\n"));
  assert.ok(found.some((p) => p.includes("--extra")));
});

await test("the window's stylesheet names every colour as a token, in both themes", () => {
  assert.deepEqual(strayColours(readFileSync(stylesheet, "utf8")), []);
});
