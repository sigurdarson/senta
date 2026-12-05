// Bundles the main process, the preload script, and the page into dist/. See docs/decisions/0024.

import { copyFile, mkdir, rm } from "node:fs/promises";
import { createRequire } from "node:module";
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
  // The page uses React's production build, which is smaller and faster to start than its
  // development build. The smoke test measures what people run.
  esbuild.build({
    ...shared,
    entryPoints: [join(root, "src/renderer/main.tsx")],
    outfile: join(dist, "renderer/renderer.js"),
    platform: "browser",
    format: "esm",
    jsx: "automatic",
    minify: true,
    define: { "process.env.NODE_ENV": '"production"' },
  }),
  copyFile(
    join(root, "src/renderer/index.html"),
    join(dist, "renderer/index.html"),
  ),
  copyFile(
    join(root, "src/renderer/styles.css"),
    join(dist, "renderer/styles.css"),
  ),
  // xterm.js's own stylesheet, which it needs to lay a terminal out.
  copyFile(
    createRequire(import.meta.url).resolve("@xterm/xterm/css/xterm.css"),
    join(dist, "renderer/xterm.css"),
  ),
]);
