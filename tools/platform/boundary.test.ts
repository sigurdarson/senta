// Enforces the platform boundary in Rust: only platform.rs files may name an operating system, a path
// separator, or OS-specific std modules. TypeScript is covered by the lint rules in eslint.config.js.

import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join, relative } from "node:path";
import { test } from "node:test";

const root = join(import.meta.dirname, "..", "..");
const PLATFORM_SPECIFIC =
  /\btarget_os\b|\btarget_family\b|cfg!?\(\s*(?:not\(\s*)?(?:windows|unix)\b|std::env::consts\b|\bMAIN_SEPARATOR\b|std::os::/;

function rustFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((entry) => {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      return entry === "target" ? [] : rustFiles(path);
    }
    return entry.endsWith(".rs") ? [path] : [];
  });
}

export function violations(
  files: readonly { path: string; text: string }[],
): string[] {
  return files
    .filter((file) => basename(file.path) !== "platform.rs")
    .flatMap((file) =>
      file.text
        .split("\n")
        .flatMap((line, index) =>
          PLATFORM_SPECIFIC.test(line)
            ? [`${file.path}:${String(index + 1)}: ${line.trim()}`]
            : [],
        ),
    );
}

await test("platform-specific Rust is found outside platform.rs and allowed inside it", () => {
  const found = violations([
    { path: "a/handshake.rs", text: "#[cfg(windows)]\nfn f() {}" },
    { path: "a/x.rs", text: "let os = std::env::consts::OS;" },
    { path: "a/y.rs", text: 'if cfg!(target_os = "macos") {}' },
    { path: "a/z.rs", text: "use std::os::unix::fs::symlink;" },
    { path: "a/w.rs", text: "#[cfg(not(unix))]" },
    { path: "a/platform.rs", text: "#[cfg(windows)]\nstd::env::consts::OS" },
    { path: "a/ok.rs", text: "let unix_time = 0; // windows of time" },
  ]);
  assert.equal(found.length, 5, found.join("\n"));
});

await test("no Rust outside platform.rs assumes an operating system", () => {
  const files = rustFiles(join(root, "crates")).map((path) => ({
    path: relative(root, path),
    text: readFileSync(path, "utf8"),
  }));
  assert.deepEqual(violations(files), []);
});
