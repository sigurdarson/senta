// Spike 2: three live frames of the same app, panned and zoomed together, in two ways:
//   iframes - frames inside the page, moved by one CSS transform (what decision 0012 assumes)
//   views   - native WebContentsViews on top of the window, moved and zoomed from the main process
// Usage: electron . <iframes|views> <seconds>

import { spawn, execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { rmSync } from "node:fs";
import { join } from "node:path";
import { app, BrowserWindow, WebContentsView, powerSaveBlocker } from "electron";
import { frameBounds, transformAt } from "./motion.mjs";

const mode = process.argv.find((arg) => arg === "iframes" || arg === "views") ?? "iframes";
const seconds = Number(process.argv.find((arg) => /^\d+$/.test(arg)) ?? 10);
const durationMs = seconds * 1000;
const PORTS = [41100, 41101, 41102];
const repo = join(import.meta.dirname, "..", "..");
const runShim = process.platform === "win32"; // pnpm is a .cmd shim on Windows, which needs a shell

// Each variation gets its own isolated copy, as the product will (finding 0029). One shared folder would
// make the three dev servers fight over Vite's dependency cache.
function makeCopies() {
  return PORTS.map((port) => {
    const dir = join(tmpdir(), `senta-frames-${process.pid}-${port}`);
    execFileSync("git", ["-c", "core.longpaths=true", "worktree", "add", "--detach", "--quiet", dir, "HEAD"], { cwd: repo });
    const project = join(dir, "fixtures", "vite-react");
    execFileSync("pnpm", ["install", "--frozen-lockfile", "--prefer-offline"], { cwd: project, stdio: "ignore", shell: runShim });
    return { dir, project };
  });
}

function removeCopies(copies) {
  for (const { dir } of copies) {
    try { execFileSync("git", ["-c", "core.longpaths=true", "worktree", "remove", "--force", dir], { cwd: repo }); } catch {}
    rmSync(dir, { recursive: true, force: true });
  }
  try { execFileSync("git", ["worktree", "prune"], { cwd: repo }); } catch {}
}

// In each embedded page: record the time between frames it draws while the canvas moves.
// In each page: record the time between drawn frames into a global, without waiting on anything. The
// main process reads it afterwards with a time limit, so a frozen page cannot stall the spike.
const START_RECORDING = `(() => {
  if (window.__sentaDeltas) return "already recording";
  window.__sentaDeltas = []; window.__sentaStart = performance.now(); let last;
  const tick = (now) => { if (last !== undefined) window.__sentaDeltas.push(now - last); last = now; requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  return true;
})()`;
const READ_RECORDING = "JSON.stringify(window.__sentaDeltas ? { deltas: window.__sentaDeltas, elapsed: performance.now() - window.__sentaStart } : null)";

function within(ms, promise) {
  return Promise.race([promise.catch(() => undefined), new Promise((r) => setTimeout(() => r(undefined), ms))]);
}

async function read(frame) {
  const text = await within(2000, frame.executeJavaScript(READ_RECORDING));
  if (text === undefined) return { frozen: true };
  const recording = JSON.parse(text);
  if (recording === null) return { frozen: true };
  const distinct = recording.deltas.filter((d) => d > 0).length;
  return { ...stats(recording.deltas), fps: +(distinct / (recording.elapsed / 1000)).toFixed(1),
           seconds: +(recording.elapsed / 1000).toFixed(1) };
}

function startServers(copies) {
  return PORTS.map((port, i) =>
    spawn(process.execPath.includes("Electron") || process.execPath.includes("electron") ? "node" : process.execPath,
      ["node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", String(port), "--strictPort"],
      { cwd: copies[i].project, detached: process.platform !== "win32", stdio: "ignore" }),
  );
}

function stopServers(servers) {
  for (const server of servers) {
    try {
      if (process.platform === "win32") execFileSync("taskkill", ["/T", "/F", "/PID", String(server.pid)], { stdio: "ignore" });
      else process.kill(-server.pid, "SIGKILL");
    } catch {}
  }
}

async function ready(port) {
  for (let i = 0; i < 300; i += 1) {
    try { if ((await fetch(`http://127.0.0.1:${port}/`)).ok) return; } catch {}
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`port ${port} never became ready`);
}

function stats(allDeltas) {
  // Several callbacks can share one frame's timestamp when sibling iframes share a renderer process;
  // a zero gap is not a drawn frame. Only gaps between distinct frames count.
  const deltas = allDeltas.filter((d) => d > 0);
  if (deltas.length === 0) return { frames: 0, paused: true };
  const sorted = [...deltas].sort((a, b) => a - b);
  const at = (q) => sorted[Math.min(sorted.length - 1, Math.round((sorted.length - 1) * q))] ?? NaN;
  const under = deltas.filter((d) => d < 20).length;
  return { frames: deltas.length, p50: +at(0.5).toFixed(1), p95: +at(0.95).toFixed(1), max: +at(1).toFixed(1),
           under20: +(100 * under / Math.max(1, deltas.length)).toFixed(1) };
}

const t0 = Date.now();
const step = (what) => console.error(`step +${((Date.now() - t0) / 1000).toFixed(1)}s: ${what}`);
let cleanup = () => {};
setTimeout(() => { console.error(`watchdog: gave up after 180 s`); cleanup(); app.exit(2); }, 180_000).unref?.();

async function main() {
  step("making copies");
  const copies = makeCopies();
  const servers = startServers(copies);
  cleanup = () => { stopServers(servers); removeCopies(copies); };
  try {
    await Promise.all(PORTS.map(ready));
    step('servers ready');
    await app.whenReady();
    // Keep macOS from throttling the spike while another app has focus (App Nap), and bring it to the front.
    powerSaveBlocker.start("prevent-app-suspension");
    app.focus({ steal: true });
    step('app ready');
    const win = new BrowserWindow({ width: 1600, height: 1000, show: true, backgroundColor: "#e5e7eb",
      webPreferences: { backgroundThrottling: false } });
    const query = `mode=${mode}&ports=${PORTS.join(",")}&ms=${durationMs}`;
    await win.loadFile(join(import.meta.dirname, "host.html"), { search: query });
    win.focus();
    step('host loaded');

    let targets;
    let views = [];
    if (mode === "views") {
      views = PORTS.map((port) => {
        const view = new WebContentsView({ webPreferences: { backgroundThrottling: false } });
        win.contentView.addChildView(view);
        view.setBounds(frameBounds(PORTS.indexOf(port), transformAt(0)));
        return view;
      });
      await Promise.all(views.map((view, i) => view.webContents.loadURL(`http://127.0.0.1:${PORTS[i]}/`)));
      targets = views.map((view) => view.webContents.mainFrame);
    } else {
      // Wait for the three iframes to load, then find their frames to measure inside them.
      for (let i = 0; i < 100; i += 1) {
        // One target per embedded page: the iframes' own documents, not their subframes.
        targets = win.webContents.mainFrame.frames.filter((f) => f.url.startsWith("http://127.0.0.1:"));
        if (targets.length === PORTS.length) break;
        await new Promise((r) => setTimeout(r, 100));
      }
    }
    step(`targets: ${targets?.length} (${(targets ?? []).map((f) => f.url).join(", ")})`);
    await new Promise((r) => setTimeout(r, 1500)); // let the frames settle before measuring
    step('measuring');

    let timer;
    if (mode === "views" && !process.env.SPIKE_NO_MOTION) {
      // Native views cannot be transformed: move them and zoom their content, about 60 times a second.
      const start = performance.now();
      timer = setInterval(() => {
        const transform = transformAt(performance.now() - start);
        views.forEach((view, i) => {
          view.setBounds(frameBounds(i, transform));
          view.webContents.setZoomFactor(Math.max(0.25, transform.scale));
        });
      }, 1000 / 60);
    }
    const host = win.webContents.mainFrame;
    const pages = [host, ...targets];
    const started = await Promise.all(pages.map((page) => within(2000, page.executeJavaScript(START_RECORDING))));
    step(`recording started in ${started.filter(Boolean).length} of ${pages.length} pages`);
    if (mode === "iframes") step(`motion started: ${await within(2000, host.executeJavaScript("window.startMotion()"))}`);
    const waitStart = Date.now();
    await new Promise((r) => setTimeout(r, durationMs));
    step(`main process waited ${((Date.now() - waitStart) / 1000).toFixed(1)} s for a ${seconds} s timer`);
    clearInterval(timer);
    if (mode === "iframes") await within(2000, host.executeJavaScript("window.stopMotion()"));
    step("reading recordings");
    const [hostStats, ...frames] = await Promise.all(pages.map(read));
    step('measured');

    const memoryMb = Math.round(app.getAppMetrics().reduce((t, m) => t + m.memory.workingSetSize, 0) / 1024);
    const result = { mode, platform: process.platform, seconds, memoryMb, host: hostStats,
                     frames };
    const drawing = [result.host, ...result.frames].filter((f) => !f.paused && !f.frozen);
    const worst = drawing.length === 0 ? 0 : Math.min(...drawing.map((f) => f.under20));
    result.pausedFrames = result.frames.filter((f) => f.paused || f.frozen).length;
    result.verdict = worst >= 95 ? "smooth" : "not smooth";
    console.log(`live frames ${mode} on ${process.platform}: ${result.verdict} (worst drawing page ${worst}% of frames under 20 ms; ${result.pausedFrames} of 3 frames paused or frozen)`);
    console.log(`  host page: ${JSON.stringify(result.host)}`);
    result.frames.forEach((f, i) => console.log(`  frame ${i + 1}: ${JSON.stringify(f)}`));
    console.log(`  memory: ${memoryMb} MB`);
    console.log(`RESULT ${JSON.stringify(result)}`);
  } finally {
    cleanup();
    app.exit(0);
  }
}

main().catch((error) => { console.error(error); app.exit(1); });
