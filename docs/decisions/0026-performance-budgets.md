# 0026 Performance budgets

Status: accepted, 2026-12-02

## Context

AGENTS.md makes budgets tests: startup time, memory use, time to open a workspace, and each CI stage have limits, exceeding one fails the build, and no limit is raised without approval. Phase 0 asks for these to be wired in as failing checks.

## Decision

- **Startup time** runs from the app process starting until its page is connected to the daemon. **Memory** is the total held by all of the app's processes at that moment. The smoke test launches the app three times, each as a fresh process, and fails if the median of either is over budget. It runs locally and in CI. A single launch failed once on a CI machine that was three to four times slower in every phase, including Electron's own start before any of our code. The median ignores one stalled launch, while a real regression slows every launch and still fails. Every launch must still connect and report no errors. The smoke test also prints how long each startup phase took, so a slowdown can be traced to where it happens.
- **Startup limits are per platform,** because a cold first launch on a fresh CI machine differs widely between platforms. One shared limit would be meaningless on the fastest. **The memory limit is shared,** because memory was steady across platforms and between runs.
- **The CI stage budget covers the steps that run our code,** the full check and the fixtures, with a limit per platform. Setup steps that download from the network, such as installing pnpm, Rust, and the dependencies, each have their own separate limit. Network speed is outside our control: one install took 125 seconds instead of the usual 1 to 9, and another took 43 seconds. Those delays must not fail the budget for our code, but a download that hangs still stops. Waiting in the queue for a machine does not count.
- **Phase 2's exit test has its own CI step and its own limit per platform.** It was measured at 10 seconds on Linux, 24 on macOS, and 124 on Windows, where each fresh copy installs its dependencies slowly. Inside the main check it brought Windows to 97 percent of its limit. Its limits, about twice the slowest run, are 1 minute on Linux, 2 on macOS, and 4 on Windows, approved in conversation.
- **Limits were set from measurements,** taken from two CI runs on each platform, with about twice the slowest result as headroom. The tighter memory headroom reflects how steady memory was. The limits live next to what they govern, in the desktop app and in the CI workflow, and this record does not repeat them.
- **Raising any limit needs approval,** with the measurement that justifies it.

## The GPU process on Linux CI

Linux CI machines have no graphics card. Chromium usually rendered there without a separate GPU process. In 2 of 42 measured launches, though, it started a software-rendering GPU process of about 140 MB, which pushed memory over budget although the code had not changed.

The smoke test on Linux CI therefore runs with the GPU disabled. Chromium then starts a lighter GPU process of about 70 MB on every launch, so memory is the same from launch to launch, at about 450 MB. That is higher than the roughly 380 MB of launches without a GPU process, but it is predictable. Real GPU memory is still measured on macOS and Windows, which have graphics hardware.

## Not covered yet

- The daemon's own memory. It is small today, and measuring another process's memory needs a cross-platform method, which will be added when the daemon does real work.
- Time to open a workspace. Workspaces arrive in Phase 2, and so does their budget. It was added in Phase 4, for opening a session, by 0065.

## Alternatives rejected

- **One startup limit for every platform.** Simpler, but it would let Linux become many times slower before anything failed.
- **Measuring without failing.** Numbers nobody is forced to look at drift. A budget only works as a test.
- **Tighter limits.** They would catch smaller regressions, but cold-start noise on CI machines would cause failures, and each one would have to be investigated as a bug.

## Revisit when

A limit is hit by a real, accepted change, which needs approval and a measurement. Revisit also if CI machines change enough that the measurements no longer hold, or when the daemon and workspaces gain their own budgets.
