# 0029 Finding: preparing and running a project from a recipe

Status: accepted, 2026-12-02. Phase 1, spike 1. Verdict: **go, with changes.**

## Question

Can the tool take a project, make a fresh isolated working copy, prepare it, run its development server, and stop it again, repeatedly and reliably, with nothing left behind, on all three platforms?

## What was tested

A throwaway Rust program, never merged, from pull request #29 (decision 0028), ran full cycles on both fixture projects. Each cycle had these steps:

1. Create an isolated copy with git worktree.
2. Copy the environment example file.
3. Install from the lockfile through pnpm's shared store.
4. Start the development server, in its own process group on macOS and Linux, or in a job object on Windows.
5. Wait for the first successful page.
6. Stop the whole process tree.
7. Check that no process survived, that the port was free, and that the copy was gone.

There were 40 cycles on a developer Mac, and 10 cycles per fixture on each platform in CI, run twice.

## Results

The final CI run was clean on every platform: 60 cycles, no surviving process, no busy port, and no leftover copy. Median times were:

- **Creating a copy:** 10 ms on Linux, about 55 ms on macOS, and about 120 ms on Windows. Windows occasionally took up to 3.8 s, probably while scanning new files for malware.
- **Installing, once the shared store holds the packages:**
  - Linux: 0.05–0.2 s
  - macOS: 0.14–0.4 s
  - Windows: 0.5 s for Vite and 6.8 s for Next.js
  - The first install on a fresh machine downloads everything. That took up to 104 seconds once on macOS.
- **Ready, meaning the first successful page:**
  - Vite: 0.24–0.56 s
  - Next.js: 2.0–3.7 s, because Next.js compiles a page on its first request
- **Stopping the whole tree:** milliseconds on every platform.

## Findings

- **Isolated copies through git worktree are fast and clean.** They are the right base for variations.
- **A process group does not contain everything on macOS and Linux.** A helper that detaches into its own session escapes the group and keeps running after the group is stopped. The spike missed this at first and reported success. It only caught it after recording every descendant process while the server ran, then checking each one after stopping. Vite and Next.js left nothing behind, but a user's project can. The daemon must track descendants, not only the group, and treat any survivor as an error to stop and report.
- **Windows job objects contain the whole tree, but stopping is always forced.** Background processes on Windows have no polite stop request. Closing the job ends every process at once, which is acceptable for development servers. A process assigned to a job just after it starts leaves a brief window in which a grandchild could escape. The daemon should start processes suspended and assign them before they run.
- **Windows needs long paths turned on.** Dependency folders such as those Next.js installs exceed the 260-character path limit. Git failed to delete every Next.js copy until its long-path setting was turned on. The daemon's own file operations must handle long paths on Windows too.
- **Package managers on Windows are command-script shims,** which only a shell can run. The daemon must resolve the package manager's real executable rather than go through a shell, in line with the platform boundary.
- **The first install on a machine is the slow part.** Later copies reuse the shared store and prepare in well under a second, except on Windows. This supports preparing copies ahead of time, under the plan's principle of removing waiting.

## Decision

Go. Phase 2 builds environments and variations on git worktree copies, pnpm's shared store, and the following:

- Readiness detected by the first successful page.
- Stopping by process group plus descendant tracking on macOS and Linux, and by job object, with processes started suspended, on Windows.
- Long-path handling on Windows.
- Resolving the package manager's real executable.

The safe wrapper crates the spike used for process groups and job objects are candidates for the daemon. Adding them still needs approval with a written reason, as for any dependency.

## Not tested

- A distinct local address per variation (0007).
- Environment values beyond copying a placeholder file.
- Several copies running at once.
- Projects other than the two fixtures.

These belong to Phase 2.

## Revisit when

A real project leaves processes behind that descendant tracking cannot stop. On Linux, control groups would then be the next step. Revisit also if Windows preparation time proves too slow in daily use.
