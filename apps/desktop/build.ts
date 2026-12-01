// Bundles the main process, the preload script, and the page into dist/. See docs/decisions/0024.

import { copyFile, mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import * as esbuild from "esbuild";

const root = import.meta.dirname;
const dist = join(root, "dist");

await rm(dist, { recursive: true, force: true });
await mkdir(join(dist, "renderer"), { recursive: true });

const shared: esbuild.BuildOptions = {
  bundle: true,
  logLevel: "warning",
  sourcemap: "linked",
};

await Promise.all([
  // The main process is an ES module running on Electron's Node.
  esbuild.build({
    ...shared,
    entryPoints: [join(root, "src/main.ts")],
    outfile: join(dist, "main.js"),
    platform: "node",
    format: "esm",
    external: ["electron"],
  }),
  // Sandboxed preload scripts must be a single CommonJS file that only requires electron.
  esbuild.build({
    ...shared,
    entryPoints: [join(root, "src/preload.ts")],
    outfile: join(dist, "preload.cjs"),
    platform: "node",
    format: "cjs",
    external: ["electron"],
  }),
  esbuild.build({
    ...shared,
    entryPoints: [join(root, "src/renderer/renderer.ts")],
    outfile: join(dist, "renderer/renderer.js"),
    platform: "browser",
    format: "esm",
  }),
  copyFile(
    join(root, "src/renderer/index.html"),
    join(dist, "renderer/index.html"),
  ),
]);
