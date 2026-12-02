// Which fixture projects to check, as pure functions so the selection can be tested.

/** The fixture directory a changed path belongs to, such as "vite-react", or undefined. */
export function fixtureOf(changedPath: string): string | undefined {
  const parts = changedPath.split("/");
  return parts[0] === "fixtures" && parts.length > 2 ? parts[1] : undefined;
}

/**
 * The fixtures to check. Without a list of changed paths, every fixture is checked. With one, only
 * fixtures that changed are checked, plus every fixture if the check itself changed.
 */
export function selectFixtures(
  all: readonly string[],
  changedPaths?: readonly string[],
): string[] {
  if (
    changedPaths === undefined ||
    changedPaths.some((path) => path.startsWith("tools/fixtures/"))
  ) {
    return [...all];
  }
  const changed = new Set(changedPaths.map(fixtureOf));
  return all.filter((fixture) => changed.has(fixture));
}

/** How to run pnpm itself: directly if it is an executable, through Node if it is a script. */
export function pnpmCommand(
  execPath: string,
  nodePath: string,
): { command: string; prefix: string[] } {
  return /\.[cm]?js$/.test(execPath)
    ? { command: nodePath, prefix: [execPath] }
    : { command: execPath, prefix: [] };
}
