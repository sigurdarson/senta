# Development plan

This is a living document. It describes what we are building, the decisions already made, and the order of work. It contains no code. When a decision changes, update this document in the same change.

## 1. Product

### What it is

A local-first desktop tool that runs coding agents in parallel on isolated variations of a real repository. Each variation can appear as a live, running frame on an optional canvas. A person can adjust the running interface by hand, combine parts from different variations, and promote one variation to a pull request.

### Who it is for

People who work across design and code: design engineers, and engineers who want their hands on the design. They can run it locally and they feel the problem today.

Designers earlier on the path into engineering arrive second, through a team. They join a room a teammate hosts, with no setup, and do more over time. The bridge is a path inside the product.

### Tiers

The project is open source under the MIT license, and every tier below is free today. Charging, if it ever happens, will be considered later and only for hosted cloud environments. See decision record 0018.

1. **Free, local, solo.** The tool sets up environments on the user's machine. The user brings their own agent.
2. **Team.** A shared room. Each teammate can run the same environment locally from the same recipe, and guests join in a browser without setup.
3. **Cloud.** The same environment runs on a remote machine so it stays available and nobody has to host.

### Product principles

- **The variation is the unit.** A variation is a branch, an isolated working copy, a running environment, an agent session, and a history, treated as one thing.
- **The canvas is a view.** The agent workflow is complete with the canvas closed. Opening the canvas shows what already exists.
- **Version control is the exit, not the interface.** Work is saved continuously without ceremony. A person marks a point worth keeping. Only promotion produces a pull request. Branching and merging vocabulary stays out of the interface.
- **Alternatives are seen side by side.** Comparing means looking at running variations together, not switching between them.
- **Small rounds.** Default to about three variations per round, each with a stated intent, then another round.
- **Hands on the work.** A person can change what they see directly, because feel cannot be judged from a diff.
- **Editing within limits.** What may be changed, and by whom, is declared. The same limits scope what an agent may touch.
- **One writer per variation.** Everyone can watch and comment. Anyone who disagrees starts a new variation from the same point.
- **Anyone authors, an engineer approves the merge.**
- **Judge on the running interface, review code once.** Only the promoted variation goes through code review.

## 2. Architecture decisions

These are settled unless a decision record says otherwise.

- **A headless daemon is the core.** Written in Rust. It owns worktrees, agent processes, terminals, development servers, the local proxy, snapshots, local storage, and sync. It has no interface of its own.
- **The interface is a thin client.** An Electron shell with a TypeScript and React interface. Electron is chosen because the product displays other people's running web applications and needs one consistent browser engine on every platform, with frames that can be moved and scaled like any other element.
- **One protocol, defined once.** The daemon and its clients speak a typed protocol. Client types are generated from the daemon's definitions.
- **The same daemon runs everywhere.** On the user's machine, on a teammate's machine, and on a remote machine. A cloud environment is our daemon running somewhere else, not a different system.
- **A browser client can connect to any daemon.** This is how guests take part without installing anything.
- **The environment recipe lives in the user's repository.** One description of how to prepare and run the project: installation, environment values, services, data, ports. It drives all three tiers. Respect existing conventions before inventing new ones.
- **Each variation gets its own address.** Variations are reachable by distinct local hostnames so sessions, cookies, and rendering are isolated.
- **Frames have a lifecycle.** Live, parked, replaced by a snapshot image, or fully suspended. Resource use is controlled by moving frames down this ladder.
- **Agents are brought, not built.** The tool drives the user's own agent through an adapter layer, using an open agent protocol where one exists. Local models are supported through the same layer.
- **Version control through the standard command line tool.** Reliability over elegance.
- **Local state in an embedded database.**
- **The canvas is built in the interface layer.** No drawing engine. Frames are embedded pages, positioned and scaled.
- **Build before buy for the core.** Buy only commodities such as sign-in and payments.
- **Platforms.** macOS, Windows, and Linux are all supported. macOS is polished first, and all three are built and tested in CI from the first commit.
- **Initial project support is narrow and stated plainly.** Start with two common web frameworks, Vite with React and Next.js, and one package manager, pnpm. Widen only when the fixtures prove it.

## 3. Engineering philosophy

- **The system enforces, people and agents do not.** A rule lives where it cannot be bypassed.
- **The feedback loop is built first.** Fast, honest feedback is what keeps agent-written code on course.
- **Fast never means checking less.** Speed comes from doing the work smarter.
- **Two speeds of verification.** A change gets quick feedback from only what it can affect. Everything runs on every platform before anything reaches the main branch.
- **Measure, then change.** Find the biggest cost first. Prove each change with numbers.
- **Limits make quality automatic.** Budgets fail the build.
- **Fewer moving parts.**
- **Small, provable steps.**
- **Tests earn their place.**
- **Remove waiting wherever it hides.** Anticipate what the user is about to do and prepare it.

## 4. Phases

Each phase ends with exit criteria. Do not start a phase until the previous one meets them.

**Current phase: Phase 4, the solo product, canvas closed.** Phase 0 met its exit criteria on 2026-12-02, Phase 1 on 2026-12-03, Phase 2 on 2026-12-04, and Phase 3 on 2026-12-05.

### Phase 0: Foundation

**Status:** complete, 2026-12-02. Rules that only review can judge, such as that the daemon owns all state and that tests earn their place, are not enforced automatically.

**Goal:** an empty application that passes through the whole pipeline.

- Repository layout: applications, the daemon and its libraries, shared packages, fixture projects, documentation.
- Strict settings for both languages, formatting, and linting.
- Local hooks that run the same checks as CI.
- CI with the two speeds described above, on all three platforms, for pull requests into `main` and into feature branches.
- Checks on branch names, commit messages, and pull request titles, so the git conventions in AGENTS.md hold without anyone having to remember them.
- Protocol definition and generated client types, with one trivial message proving the round trip.
- Fixture projects: a small set of real, representative projects the tool must handle.
- Performance budgets wired in as failing checks.
- Crash and error reporting.
- A decision record folder with the decisions from section 2.

**Exit:** the empty application builds, launches, and talks to the daemon on all three platforms. A change that breaks any rule is rejected automatically.

### Phase 1: Validation spikes

**Status:** complete, 2026-12-03. Every spike has a finding with a verdict: decision records 0029 (go, with changes), 0030 (go with iframes), 0031 (go, and lead with what the closest tool lacks), and 0032 (go, with the judgement calls made visible).

**Goal:** retire the biggest unknowns cheaply. Spike code is thrown away. Findings become decision records.

1. Preparing and running a real project in a fresh isolated working copy, repeatedly, from a recipe.
2. Three live frames of the same application side by side in the shell, with smooth pan and zoom.
3. A hands-on test of the closest existing tool, to learn whether it already runs separate variations as separate environments.
4. A manual run of the combine flow on about ten pairs of agent-made variations, measuring how often the result is correct.

**Exit:** each spike has a written finding and a go, change, or stop decision.

### Phase 2: Environments and variations

**Status:** complete, 2026-12-04. The decisions are in records 0033 to 0039. Each variation is reached by its own hostname without a proxy for now (0037). Two things are left for later phases: output from development servers is discarded until Phase 3's transcripts can redact it, and what to do when the machine has no room comes with Phases 4 and 5.

**Goal:** one action takes a fixture project from nothing to a running variation.

- The recipe: discovery, preparation, running, stopping.
- Isolated working copies owned by the tool.
- Environment values copied safely into each variation.
- A distinct local address per variation.
- Process supervision and cleanup.
- Resource awareness: know what the machine can hold.

**Exit:** every fixture starts, stops, and restarts cleanly many times in a row. No leftover processes, ports, or files. Works on all three platforms.

### Phase 3: Agent sessions

**Goal:** run an agent inside a variation and trust what happened.

- The adapter layer, through the Agent Client Protocol (0040), and the first supported agents, starting with Claude.
- Streaming transcripts.
- An automatic snapshot at every agent turn and every human save.
- Interrupt, resume, and fork from any snapshot.
- Sessions survive an interface restart.
- An early, functional interface: a list of variations and each agent's live transcript, so Phase 3's work can be seen and used as it is built. Phase 4 grows from it. This is the first real interface, so React arrives here (0024).

**Exit:** several agents run in parallel on a fixture. Any turn can be undone. Closing and reopening the interface loses nothing.

**Status:** complete, 2026-12-05. The decisions are in records 0040 to 0048, and the exit test runs with Phase 2's in its own CI step. Claude was checked by hand through the daemon. Four things are left for later phases: snapshots after a person's own edits come with those edits in Phase 4; an agent decides itself when to ask for permission, so the daemon's rule (0042) covers only what it asks, which Phase 6's declared limits should revisit; output from development servers is still discarded; and a fork does not carry the agent's conversation (0047).

### Phase 4: The solo product, canvas closed

**Goal:** a tool the author uses daily for real work.

- Workspace and variation list, status at a glance.
- Review of changes, a terminal, a preview.
- Mark a point as kept. Promote a variation to a pull request.
- Anticipatory loading so navigation feels instant.

**Exit:** the author builds this project with this tool. This is the first public release, free and local.

### Phase 5: Live frames and the canvas

**Goal:** see variations side by side as running applications.

- The canvas as an optional view over existing variations.
- The frame lifecycle and its resource limits.
- Rounds of about three variations with stated intents.
- Snapshot images for anything not live.

**Exit:** three live variations and many snapshots stay smooth within the performance budget.

### Phase 6: Hands-on adjustment

**Goal:** a person can change what they see and keep the change.

- An element identity layer that maps what is on screen to its source.
- Selection that can move up and down the element tree.
- Instant visual adjustment, then a real change written to the source.
- Adjustments prefer existing design tokens. When a value is shared, the tool asks what scope was meant.
- Agents expose the parameters that govern feel, such as motion, as controls a person can tune.
- Declared limits on what may be changed, by role.

**Exit:** on the fixtures, common adjustments to spacing, type, color, copy, and motion write back correctly and reversibly.

### Phase 7: Combining across variations

**Goal:** "this part from one, that part from another" works and can be trusted.

- A pick records three things: which variation, which element, and which aspect (structure, style, copy, layout, or behavior).
- Element identity that holds across variations.
- A plan shown to the person before anything is generated, naming the host variation.
- A check of what each picked part depends on, with unmet needs raised as choices.
- The agent receives exact locations and each variation's difference from the shared starting point.
- Verification of the result against the original picked parts, visually and by the standard checks.
- A record of where every part came from. Each pick can be reverted alone.
- An internal evaluation set to measure progress.

**Exit:** the evaluation set passes at an agreed rate, and failures are reported clearly instead of silently.

### Phase 8: Rooms and teams

**Goal:** people work on a feature together.

- A sync service with one authoritative room per feature.
- Presence, comments anchored to frames and snapshots, queued prompts.
- A browser client for guests.
- The same environment reproduced on each teammate's machine from the recipe.
- Safe sharing of environment values.
- Roles: who may prompt, adjust, create variations, and promote.
- Accounts and teams.

**Exit:** two people on different machines work in one room for a full feature, and a guest takes part with no setup.

### Phase 9: Cloud environments

**Goal:** environments that stay available without a host.

- The daemon running on a remote machine, reached the same way as a local one.
- Suspend when idle, wake on demand.
- Separate data per variation where a variation changes the data model.
- Usage metering and cost limits.
- Billing, if cloud use is charged for.
- Remote variations receive test credentials only.

**Exit:** a room keeps working when every laptop is closed, at a predictable cost.

## 5. Risks

- **Timing.** Larger tools hold parts of this and can add the rest. Ship the solo product early and put effort into what they lack: hands-on adjustment and combining across variations.
- **Real projects are messy.** Environment setup is the most likely place to stall. Keep the supported scope narrow and honest.
- **Combining can look right and be wrong.** Always plan, verify, and report.
- **Review load.** Many variations must not mean many code reviews.
- **Three platforms.** The cost is paid continuously in CI, not at the end.
- **Agent-written code.** Stability depends on the rules being enforced by the system.
- **Open maintenance.** A public repository brings issues and contributions. The checks, the contribution guide, and the issue forms have to carry most of the quality bar, so review stays possible for a small team.
- **Secrets and exposed environments.** Treat every shared or remote environment as public by default.

## 6. Open questions

- Which sync approach fits rooms best.
- Whether every teammate's local copy can show the same data, or whether shared data is needed.
- How far the element identity layer can go beyond the first supported framework.
- Whether to charge for cloud environments, and how.
