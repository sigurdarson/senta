import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { fixtureOf, pnpmCommand, selectFixtures } from "./fixtures.ts";

const all = ["next-app", "vite-react"];

await test("fixtureOf finds the fixture a path belongs to", () => {
  assert.equal(fixtureOf("fixtures/vite-react/src/App.tsx"), "vite-react");
  assert.equal(fixtureOf("fixtures/README.md"), undefined);
  assert.equal(fixtureOf("apps/desktop/src/main.ts"), undefined);
});

await test("every fixture is checked when no change list is given", () => {
  assert.deepEqual(selectFixtures(all), all);
});

await test("only changed fixtures are checked when a change list is given", () => {
  assert.deepEqual(
    selectFixtures(all, ["fixtures/vite-react/src/App.tsx", "README.md"]),
    ["vite-react"],
  );
  assert.deepEqual(selectFixtures(all, ["apps/desktop/src/main.ts"]), []);
});

await test("every fixture is checked when the check itself changed", () => {
  assert.deepEqual(selectFixtures(all, ["tools/fixtures/cli.ts"]), all);
});

await test("pnpm runs directly when it is an executable and through Node when it is a script", () => {
  assert.deepEqual(pnpmCommand("/x/pnpm", "/node"), {
    command: "/x/pnpm",
    prefix: [],
  });
  assert.deepEqual(pnpmCommand("/x/pnpm.exe", "/node"), {
    command: "/x/pnpm.exe",
    prefix: [],
  });
  assert.deepEqual(pnpmCommand("/x/pnpm.cjs", "/node"), {
    command: "/node",
    prefix: ["/x/pnpm.cjs"],
  });
});

await test("formatting skips generated files and local-only folders", async () => {
  const { getFileInfo } = await import("prettier");
  const root = join(import.meta.dirname, "..", "..");
  for (const generated of [
    "fixtures/next-app/.next/build-manifest.json",
    "fixtures/vite-react/dist/index.html",
    "fixtures/vite-react/node_modules/react/package.json",
    // Conductor's per-workspace scratch folder. Git ignores it locally, which Prettier does not read.
    ".context/notes/review.html",
  ]) {
    const info = await getFileInfo(join(root, generated), {
      ignorePath: [join(root, ".gitignore"), join(root, ".prettierignore")],
    });
    assert.equal(info.ignored, true, generated);
  }
});
