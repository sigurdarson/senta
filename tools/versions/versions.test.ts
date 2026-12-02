import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { checkCargoReq, checkNpmSpec, checkPinnedTool } from "./versions.ts";

const root = join(import.meta.dirname, "..", "..");

await test("exact stable versions and workspace links are accepted", () => {
  assert.equal(checkNpmSpec("a", "1.2.3"), undefined);
  assert.equal(checkNpmSpec("a", "workspace:*"), undefined);
  assert.equal(checkPinnedTool("packageManager", "pnpm@12.25.1"), undefined);
  assert.equal(checkCargoReq("a", "=1.2.3", false), undefined);
  assert.equal(checkCargoReq("a", "*", true), undefined);
});

await test("ranges, tags, and pre-releases are rejected", () => {
  for (const spec of ["^1.2.3", "~1.2.3", ">=1", "1.2", "latest", "*", "1.x"]) {
    assert.match(checkNpmSpec("a", spec) ?? "", /not an exact version/, spec);
  }
  assert.match(checkNpmSpec("a", "2.0.0-rc.1") ?? "", /pre-release/);
  assert.match(
    checkPinnedTool("packageManager", "pnpm@^12") ?? "",
    /not an exact version/,
  );
  assert.match(checkPinnedTool("packageManager", "pnpm") ?? "", /name@version/);
  assert.match(checkCargoReq("a", "1.2.3", false) ?? "", /not pinned/);
  assert.match(checkCargoReq("a", "^1.2", false) ?? "", /not pinned/);
  assert.match(checkCargoReq("a", "=2.0.0-rc.28", false) ?? "", /pre-release/);
});

function manifests(): string[] {
  const found = [join(root, "package.json")];
  for (const folder of ["apps", "packages", "fixtures"]) {
    const dir = join(root, folder);
    if (!existsSync(dir)) {
      continue;
    }
    for (const entry of readdirSync(dir)) {
      const manifest = join(dir, entry, "package.json");
      if (existsSync(manifest)) {
        found.push(manifest);
      }
    }
  }
  return found;
}

function entries(value: unknown): [string, unknown][] {
  return typeof value === "object" && value !== null
    ? Object.entries(value)
    : [];
}

await test("every package.json in the repository pins exact stable versions", () => {
  const problems: string[] = [];
  for (const path of manifests()) {
    const manifest: unknown = JSON.parse(readFileSync(path, "utf8"));
    const fields = new Map(entries(manifest));
    for (const field of [
      "dependencies",
      "devDependencies",
      "optionalDependencies",
      "peerDependencies",
    ]) {
      for (const [name, spec] of entries(fields.get(field))) {
        const problem =
          typeof spec === "string"
            ? checkNpmSpec(name, spec)
            : `${name} has no version`;
        if (problem !== undefined) {
          problems.push(`${path}: ${problem}`);
        }
      }
    }
    const packageManager = fields.get("packageManager");
    if (typeof packageManager === "string") {
      const problem = checkPinnedTool("packageManager", packageManager);
      if (problem !== undefined) {
        problems.push(`${path}: ${problem}`);
      }
    }
    const runtime = new Map(
      entries(new Map(entries(fields.get("devEngines"))).get("runtime")),
    );
    const runtimeVersion = runtime.get("version");
    if (typeof runtimeVersion === "string") {
      const problem = checkNpmSpec("devEngines.runtime", runtimeVersion);
      if (problem !== undefined) {
        problems.push(`${path}: ${problem}`);
      }
    }
  }
  assert.deepEqual(problems, []);
});

await test("every Cargo dependency and the Rust toolchain are pinned to exact stable versions", () => {
  const metadata: unknown = JSON.parse(
    execFileSync(
      "cargo",
      ["metadata", "--format-version", "1", "--no-deps", "--locked"],
      {
        cwd: root,
        encoding: "utf8",
      },
    ),
  );
  const problems: string[] = [];
  for (const [, pkg] of entries(new Map(entries(metadata)).get("packages"))) {
    const fields = new Map(entries(pkg));
    for (const [, dependency] of entries(fields.get("dependencies"))) {
      const dep = new Map(entries(dependency));
      const name = dep.get("name");
      const req = dep.get("req");
      if (typeof name !== "string" || typeof req !== "string") {
        problems.push(`unreadable dependency in ${String(fields.get("name"))}`);
        continue;
      }
      const problem = checkCargoReq(name, req, dep.get("path") !== undefined);
      if (problem !== undefined) {
        problems.push(`crate ${String(fields.get("name"))}: ${problem}`);
      }
    }
  }
  const toolchain = /^channel\s*=\s*"([^"]+)"/m.exec(
    readFileSync(join(root, "rust-toolchain.toml"), "utf8"),
  )?.[1];
  const problem =
    toolchain === undefined
      ? "no channel"
      : checkNpmSpec("rust-toolchain channel", toolchain);
  if (problem !== undefined) {
    problems.push(`rust-toolchain.toml: ${problem}`);
  }
  assert.deepEqual(problems, []);
});
