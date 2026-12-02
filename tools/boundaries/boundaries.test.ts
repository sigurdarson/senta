import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { checkImports, checkManifests, type Workspace } from "./boundaries.ts";

const root = join(import.meta.dirname, "repo");

function workspace(
  name: string,
  kind: Workspace["kind"],
  folder: string,
  extra: Partial<Workspace> = {},
): Workspace {
  return {
    name,
    kind,
    dir: join(root, folder),
    exports: ["."],
    dependencies: [],
    ...extra,
  };
}

const protocol = workspace("@senta/protocol", "package", "packages/protocol", {
  exports: [".", "./client"],
});
const ui = workspace("@senta/ui", "package", "packages/ui", {
  dependencies: ["@senta/protocol"],
});
const desktop = workspace("@senta/desktop", "app", "apps/desktop", {
  dependencies: ["@senta/protocol"],
});
const all = [protocol, ui, desktop];

function problems(file: string, specifier: string): string[] {
  return checkImports(all, [
    { path: join(root, file), specifiers: [specifier] },
  ]);
}

await test("an app may import a package it depends on, at an exported path", () => {
  assert.deepEqual(problems("apps/desktop/src/main.ts", "@senta/protocol"), []);
  assert.deepEqual(
    problems("apps/desktop/src/main.ts", "@senta/protocol/client"),
    [],
  );
});

await test("relative imports inside a workspace and third-party imports are allowed", () => {
  assert.deepEqual(
    problems("apps/desktop/src/renderer/renderer.ts", "../bridge.ts"),
    [],
  );
  assert.deepEqual(problems("packages/ui/src/index.ts", "./button.ts"), []);
  assert.deepEqual(problems("apps/desktop/src/main.ts", "electron"), []);
  assert.deepEqual(problems("apps/desktop/src/main.ts", "node:path"), []);
});

await test("nothing may import an app", () => {
  assert.match(
    problems("packages/ui/src/index.ts", "@senta/desktop").join(),
    /Nothing may depend on an app/,
  );
  assert.match(
    problems("packages/ui/src/index.ts", "@senta/desktop/src/bridge.ts").join(),
    /Nothing may depend on an app/,
  );
});

await test("a relative path may not reach into another workspace or outside", () => {
  assert.match(
    problems(
      "apps/desktop/src/main.ts",
      "../../../packages/protocol/src/generated.ts",
    ).join(),
    /reaches into package @senta\/protocol by path/,
  );
  assert.match(
    problems(
      "packages/ui/src/index.ts",
      "../../../apps/desktop/src/bridge.ts",
    ).join(),
    /reaches into app/,
  );
  assert.match(
    problems("packages/ui/src/index.ts", "../../../tools/x.ts").join(),
    /reaches outside/,
  );
});

await test("only exported paths of a package may be imported", () => {
  assert.match(
    problems(
      "apps/desktop/src/main.ts",
      "@senta/protocol/src/generated.ts",
    ).join(),
    /not part of the public surface/,
  );
});

await test("a package must be declared as a dependency before it is imported", () => {
  const app = workspace("@senta/web", "app", "apps/web");
  const result = checkImports(
    [...all, app],
    [
      {
        path: join(root, "apps/web/src/main.ts"),
        specifiers: ["@senta/protocol"],
      },
    ],
  );
  assert.match(result.join(), /without declaring it/);
});

await test("files outside any workspace are not checked", () => {
  assert.deepEqual(problems("tools/x.ts", "../apps/desktop/src/main.ts"), []);
});

await test("a package may not list an app as a dependency", () => {
  const leaky = workspace("@senta/leaky", "package", "packages/leaky", {
    dependencies: ["@senta/desktop"],
  });
  assert.match(
    checkManifests([...all, leaky]).join(),
    /package @senta\/leaky depends on app @senta\/desktop/,
  );
  assert.deepEqual(checkManifests(all), []);
});
