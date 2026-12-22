// Spike: what a git run costs on Windows, by the console of the process that starts it.
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { readFileSync, rmSync, writeFileSync } from "node:fs";

const RUNS = 15;
const COMMANDS = {
  "rev-parse": ["rev-parse", "--verify", "--quiet", "HEAD"],
  log: ["log", "--reverse", "--format=%H %s", "HEAD"],
  numstat: ["diff", "--numstat", "-z", "-M", "HEAD~1", "HEAD"],
  patch: ["diff", "--patch", "-M", "HEAD~1", "HEAD"],
};
const WAYS = [
  { way: "as now", options: {}, times: new Array<number>() },
  {
    way: "no window",
    options: { windowsHide: true },
    times: new Array<number>(),
  },
  {
    way: "no console",
    options: { detached: true },
    times: new Array<number>(),
  },
];
const OUT = "spike-console.txt";

function measure(parent: string): void {
  const lines: string[] = [];
  for (const [command, args] of Object.entries(COMMANDS)) {
    // Taken in turns, so a slow moment of the machine falls on every way alike.
    for (let run = 0; run < RUNS; run += 1) {
      for (const { options, times } of WAYS) {
        const started = performance.now();
        const { status } = spawnSync("git", args, {
          stdio: ["ignore", "pipe", "pipe"],
          ...options,
        });
        if (status !== 0) {
          throw new Error(`git ${command} failed`);
        }
        times.push(performance.now() - started);
      }
    }
    for (const { way, times } of WAYS) {
      const all = times.splice(0).sort((a, b) => a - b);
      const at = (part: number): string =>
        (all[Math.floor(part * (RUNS - 1))] ?? 0).toFixed(0);
      lines.push(
        `${parent} | ${command} | ${way}: median ${at(0.5)} ms, ${at(0)}-${at(1)}`,
      );
    }
  }
  writeFileSync(OUT, lines.join("\n"));
}

const [, script = "", role, parent = ""] = process.argv;
if (role === "child") {
  measure(parent);
} else {
  for (const { name, options } of [
    { name: "parent with console", options: {} },
    {
      name: "parent detached",
      options: { detached: true, windowsHide: true },
    },
  ]) {
    const child = spawn(process.execPath, [script, "child", name], {
      stdio: ["ignore", "pipe", "ignore"],
      ...options,
    });
    await once(child, "exit");
    if (child.exitCode !== 0) {
      throw new Error(`${name}: exit ${String(child.exitCode)}`);
    }
    process.stdout.write(`${readFileSync(OUT, "utf8")}\n`);
    rmSync(OUT);
  }
}
