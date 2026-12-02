// Installs and builds each fixture project with its own lockfile, as a user's project would be.
// With --if-changed <base>, only fixtures changed since <base> are checked. The push hook uses this;
// CI always checks every fixture.

import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pnpmCommand, selectFixtures } from "./fixtures.ts";

const root = resolve(import.meta.dirname, "..", "..");
const fixturesDir = join(root, "fixtures");

function allFixtures(): string[] {
  if (!existsSync(fixturesDir)) {
    return [];
  }
  return readdirSync(fixturesDir)
    .filter((entry) => existsSync(join(fixturesDir, entry, "package.json")))
    .sort();
}

function changedSince(base: string): string[] {
  const git = (...args: string[]): string[] =>
    execFileSync("git", args, { cwd: root, encoding: "utf8" })
      .split("\n")
      .filter(Boolean);
  return [
    ...git("diff", "--name-only", `${base}...HEAD`),
    ...git("diff", "--name-only", "HEAD"),
  ];
}

function changedPaths(): string[] | undefined {
  const flag = process.argv.indexOf("--if-changed");
  if (flag === -1) {
    return undefined;
  }
  const base = process.argv[flag + 1];
  if (base === undefined) {
    throw new Error("--if-changed needs a base revision, such as origin/main");
  }
  return changedSince(base);
}

const execPath = process.env["npm_execpath"];
if (execPath === undefined) {
  throw new Error("run this through pnpm, for example pnpm run fixtures");
}
const pnpm = pnpmCommand(execPath, process.execPath);

const selected = selectFixtures(allFixtures(), changedPaths());
if (selected.length === 0) {
  console.log("No fixture changed. Skipping the fixture check.");
}
let failed = false;
for (const fixture of selected) {
  const cwd = join(fixturesDir, fixture);
  for (const args of [
    ["install", "--frozen-lockfile"],
    ["run", "build"],
  ]) {
    console.log(`fixture ${fixture}: pnpm ${args.join(" ")}`);
    const result = spawnSync(pnpm.command, [...pnpm.prefix, ...args], {
      cwd,
      stdio: "inherit",
    });
    if (result.status !== 0) {
      console.error(`✖ fixture ${fixture}: pnpm ${args.join(" ")} failed`);
      failed = true;
      break;
    }
  }
}
if (failed) {
  process.exitCode = 1;
}
