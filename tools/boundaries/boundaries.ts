// The dependency rules from AGENTS.md, as pure functions over workspaces and their imports.
// Applications depend on shared packages, never the reverse, and packages are used only through
// their declared public surface.

import { dirname, isAbsolute, relative, resolve } from "node:path";

export type WorkspaceKind = "app" | "package";

export interface Workspace {
  name: string;
  kind: WorkspaceKind;
  /** Absolute path of the workspace directory. */
  dir: string;
  /** Subpaths the package exports, such as "." or "./client". */
  exports: readonly string[];
  /** Names listed in dependencies, devDependencies, and peerDependencies. */
  dependencies: readonly string[];
}

export interface SourceFile {
  /** Absolute path of the file. */
  path: string;
  /** Every module specifier the file imports, exports from, or requires. */
  specifiers: readonly string[];
}

function contains(dir: string, path: string): boolean {
  const inside = relative(dir, path);
  return inside === "" || (!inside.startsWith("..") && !isAbsolute(inside));
}

function owner(
  workspaces: readonly Workspace[],
  path: string,
): Workspace | undefined {
  return workspaces.find((workspace) => contains(workspace.dir, path));
}

function describe(workspace: Workspace): string {
  return `${workspace.kind} ${workspace.name}`;
}

export function checkManifests(workspaces: readonly Workspace[]): string[] {
  const problems: string[] = [];
  for (const workspace of workspaces) {
    for (const dependency of workspace.dependencies) {
      const target = workspaces.find(
        (candidate) => candidate.name === dependency,
      );
      if (target?.kind === "app") {
        problems.push(
          `${describe(workspace)} depends on ${describe(target)}. Nothing may depend on an app.`,
        );
      }
    }
  }
  return problems;
}

export function checkImports(
  workspaces: readonly Workspace[],
  files: readonly SourceFile[],
): string[] {
  const problems: string[] = [];
  for (const file of files) {
    const from = owner(workspaces, file.path);
    if (from === undefined) {
      continue;
    }
    for (const specifier of file.specifiers) {
      const problem = checkSpecifier(workspaces, from, file.path, specifier);
      if (problem !== undefined) {
        problems.push(`${file.path}: ${problem}`);
      }
    }
  }
  return problems;
}

function checkSpecifier(
  workspaces: readonly Workspace[],
  from: Workspace,
  path: string,
  specifier: string,
): string | undefined {
  if (specifier.startsWith(".")) {
    const target = resolve(dirname(path), specifier);
    if (contains(from.dir, target)) {
      return undefined;
    }
    const other = owner(workspaces, target);
    return other === undefined
      ? `"${specifier}" reaches outside ${describe(from)}.`
      : `"${specifier}" reaches into ${describe(other)} by path. Import it by its package name.`;
  }
  const target = workspaces.find(
    (workspace) =>
      specifier === workspace.name ||
      specifier.startsWith(`${workspace.name}/`),
  );
  if (target === undefined || target === from) {
    return undefined;
  }
  if (target.kind === "app") {
    return `imports ${describe(target)}. Nothing may depend on an app.`;
  }
  const subpath =
    specifier === target.name ? "." : `.${specifier.slice(target.name.length)}`;
  if (!target.exports.includes(subpath)) {
    return `"${specifier}" is not part of the public surface of ${describe(target)}. Import from what its package.json exports.`;
  }
  if (!from.dependencies.includes(target.name)) {
    return `imports ${describe(target)} without declaring it as a dependency.`;
  }
  return undefined;
}
