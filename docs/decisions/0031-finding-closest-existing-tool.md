# 0031 Finding: how the closest existing tool handles variations

Status: accepted, 2026-12-03. Phase 1, spike 3. Verdict: **go, and lead with what it lacks.**

## Question

Does the closest existing tool already run separate variations as separate environments? If it does, which parts of our plan are already solved elsewhere, and which still set us apart?

## What was tested

Conductor, a desktop app that runs coding agents in parallel in isolated workspaces, was used by hand on this repository. It is the tool this project's author uses daily. For the test, a setup script installed both fixture projects in each new workspace, and two actions started the Vite and Next.js fixtures on the workspace's own ports. These were temporary repository settings in Conductor, removed afterwards. Then:

1. Three workspaces were created, and each ran the Vite fixture.
2. Each workspace's agent was asked for a different visible change.
3. The Next.js fixture was started next to Vite in one workspace.
4. All three workspaces were archived with their servers still running.

Processes, ports, and folders were checked before and after each step. No spike code was written.

## What it does well

- **Each workspace is a separate environment.** It gets its own git worktree, its own block of ten ports, and its own running server. Three ran at once without conflict.
- **It cleans up what it starts.** Archiving stopped the server started from its run button, stopped a server started by hand in its terminal, and removed the workspace's copy. Each server it started runs in its own process group, under a background service Conductor keeps running.
- **The sidebar shows status at a glance.** It lists every workspace with what is running in it. The author found it very intuitive. That is the bar for our variation list in Phase 4.

## What it lacks

- **No live view inside the app.** A running server is opened in the browser. Comparing three variations means three browser tabs, not three frames side by side. This is the core of our canvas (0030).
- **Processes that agents start themselves are not tracked.** Two of the three agents started their own development server to check their change, in the background. Both servers outlived their agents and survived archiving. They kept holding ports and kept serving from folders that no longer existed, until they were stopped by hand. This happened within minutes of ordinary use. It confirms finding 0029: the daemon must track every process in a variation, including those an agent starts.
- **One running action per workspace.** A second service, such as Next.js next to Vite, had to be started by hand in a terminal.
- **The environment setup is not shared.** Scripts and actions live in each person's app settings, not in the repository, so a teammate gets none of them. This is what our recipe in the user's repository solves (0006).
- **Variations share one host.** Each is reached at a different port on the same address, so cookies and storage are not isolated between variations, as distinct hostnames would isolate them (0007).
- **Worktree names accumulate.** The app keeps a link for every branch name a workspace has had, which was 35 for one long-lived workspace. They take no space, but they pile up.

## Interactions to remember

The author runs this tool while building this project, so both apply to work on this repository:

- **Branch names clash with our checks.** The tool names a workspace's branch after the task, under the user's name, which our branch-name check rejects. An agent in such a workspace cannot commit until the branch is renamed.
- **Our git hooks apply to every workspace of this repository,** because the setting is shared by all of its worktrees.

## Decision

Go, as the plan's timing risk anticipated. Running variations as separate environments is already done well by a tool many of our users have, so it is not what sets us apart. Our environment handling must match it on isolation, ports, cleanup of its own processes, and a sidebar that is clear at a glance. It must go further on four points:

- tracking every process, including those agents start
- an environment recipe shared through the repository
- more than one service per variation
- distinct hostnames

Most of our effort should go to what this tool lacks entirely: the live canvas, hands-on adjustment, and combining across variations.

## Not tested

- Other tools.
- Cloud workspaces.
- Projects that need databases or containers.
- Running more than three workspaces at once.

## Revisit when

The tool adds live previews inside the app, or tracking of processes that agents start. Our differences would then narrow, and the plan's priorities should be checked again.
