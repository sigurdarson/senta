// Reads every workspace and its TypeScript sources, then checks the dependency rules.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import ts from "typescript";
import {
  checkImports,
  checkManifests,
  type SourceFile,
  type Workspace,
  type WorkspaceKind,
} from "./boundaries.ts";

const root = resolve(import.meta.dirname, "..", "..");
const WORKSPACE_ROOTS: readonly [string, WorkspaceKind][] = [
  ["apps", "app"],
  ["packages", "package"],
];
const SKIPPED_DIRECTORIES = new Set(["node_modules", "dist"]);
const SOURCE_FILE = /\.(?:[cm]?ts|tsx)$/;

function stringList(value: unknown): string[] {
  if (typeof value !== "object" || value === null) {
    return [];
  }
  return Object.keys(value);
}

function readWorkspace(
  dir: string,
  kind: WorkspaceKind,
): Workspace | undefined {
  let manifest: unknown;
  try {
    manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  } catch {
    return undefined;
  }
  if (
    typeof manifest !== "object" ||
    manifest === null ||
    !("name" in manifest) ||
    typeof manifest.name !== "string"
  ) {
    return undefined;
  }
  const field = (key: string): unknown =>
    key in manifest ? Reflect.get(manifest, key) : undefined;
  const exportsField = field("exports");
  return {
    name: manifest.name,
    kind,
    dir,
    exports:
      typeof exportsField === "string" ? ["."] : stringList(exportsField),
    dependencies: [
      ...stringList(field("dependencies")),
      ...stringList(field("devDependencies")),
      ...stringList(field("peerDependencies")),
    ],
  };
}

function workspaces(): Workspace[] {
  const found: Workspace[] = [];
  for (const [folder, kind] of WORKSPACE_ROOTS) {
    let entries: string[];
    try {
      entries = readdirSync(join(root, folder));
    } catch {
      continue;
    }
    for (const entry of entries) {
      const workspace = readWorkspace(join(root, folder, entry), kind);
      if (workspace !== undefined) {
        found.push(workspace);
      }
    }
  }
  return found;
}

function sourceFiles(dir: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      if (!SKIPPED_DIRECTORIES.has(entry)) {
        files.push(...sourceFiles(path));
      }
    } else if (SOURCE_FILE.test(entry)) {
      files.push(path);
    }
  }
  return files;
}

function read(path: string): SourceFile {
  const info = ts.preProcessFile(readFileSync(path, "utf8"), true, true);
  return { path, specifiers: info.importedFiles.map((file) => file.fileName) };
}

const all = workspaces();
const problems = [
  ...checkManifests(all),
  ...checkImports(
    all,
    all.flatMap((workspace) => sourceFiles(workspace.dir).map(read)),
  ),
];
for (const problem of problems) {
  console.error(`✖ ${problem}`);
}
if (problems.length > 0) {
  console.error("See the architecture boundaries in AGENTS.md.");
  process.exitCode = 1;
} else {
  console.log(
    `Dependency boundaries hold across ${String(all.length)} workspaces.`,
  );
}
