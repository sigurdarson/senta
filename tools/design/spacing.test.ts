// The window's sizes sit on an 8-point scale (decision 0056). This keeps them there: sizes are named
// once, as tokens at the top of the stylesheet, and everything else uses the tokens. Hairlines and
// strokes of 1 or 2 pixels are the only raw sizes allowed below the tokens. Icon sizes are held to the
// scale by their type, in icons.tsx.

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

/** The px sizes in `css` that break the scale, each with its line. */
export function offScale(css: string): string[] {
  const problems: string[] = [];
  const start = css.indexOf(":root {");
  const end = css.indexOf("\n}", start);
  css.split("\n").forEach((line, index) => {
    const at = css.split("\n").slice(0, index).join("\n").length;
    const inTokens = at > start && at < end;
    const code = line.replace(/\/\*.*?\*\//g, "");
    for (const match of code.matchAll(/(\d+(?:\.\d+)?)px/g)) {
      const value = Number(match[1]);
      const place = `line ${String(index + 1)}: ${line.trim()}`;
      if (inTokens) {
        // Type is its own scale: its sizes are free, and its lines sit on the half step of 4.
        // Every other token is a whole step of 8, apart from the half step itself.
        const type = code.includes("--text-");
        const line = code.includes("--line");
        if (line && value % 4 !== 0) {
          problems.push(`${place} (a line off the 4-pixel grid)`);
        }
        // Controls sit on the half step too, at 28: tight enough beside 13-pixel text.
        const control = code.includes("--control");
        if (control && value % 4 !== 0) {
          problems.push(`${place} (a control off the 4-pixel grid)`);
        }
        if (!type && !line && !control && value !== 4 && value % 8 !== 0) {
          problems.push(`${place} (not a multiple of 8)`);
        }
      } else if (value !== 1 && value !== 2) {
        problems.push(`${place} (use a token)`);
      }
    }
  });
  return problems;
}

await test("raw sizes and off-scale tokens are found, hairlines and tokens pass", () => {
  const sample = [
    ":root {",
    "  --space-1: 8px;",
    "  --space-2: 12px;",
    "  --panel: 380px;",
    "  --text-body: 13px;",
    "}",
    ".a { padding: var(--space-1); border: 1px solid; left: calc(var(--space-2) - 1px); }",
    ".b { margin: 10px; }",
  ].join("\n");
  const found = offScale(sample);
  assert.equal(found.length, 3, found.join("\n"));
  assert.ok(found.some((p) => p.includes("--space-2")));
  assert.ok(found.some((p) => p.includes("--panel")));
  assert.ok(found.some((p) => p.includes("margin: 10px")));
});

await test("the window's stylesheet stays on the 8-point scale", () => {
  assert.deepEqual(offScale(readFileSync(stylesheet, "utf8")), []);
});
