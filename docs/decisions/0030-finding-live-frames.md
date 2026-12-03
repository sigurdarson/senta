# 0030 Finding: three live frames with pan and zoom

Status: accepted, 2026-12-03. Phase 1, spike 2. Verdict: **go with iframes, as decision 0012 assumed.**

## Question

Can the desktop shell show three live, running copies of the same application side by side, and pan and zoom them smoothly within the performance budget? And should frames be embedded as iframes in the page, which decision 0012 assumes, or as Electron's native views?

## What was tested

A throwaway Electron program, never merged, from pull request #31 (decision 0028), ran three Vite fixture servers, each in its own isolated copy, and showed them side by side. It followed one scripted pan-and-zoom path for 10 seconds in two ways:

- **Iframes:** frames inside the page, all moved together by one CSS transform.
- **Native views:** each frame an Electron view placed over the window, moved and zoomed from the main process about 60 times a second.

Each embedded page recorded the time between the frames it drew, with its own clock. The agreed bar was 95% of frames under 20 milliseconds on a Mac. Linux and Windows results were recorded for comparison.

## Results

Each figure is the share of frames under 20 milliseconds on the worst page, then the whole app's memory.

- **Iframes:**
  - On a developer Mac, run in the foreground: 100%, every page at 120 frames a second, the display's refresh rate. The 95th-percentile gap was 8.4 milliseconds. Memory was 620 MB.
  - On the CI Mac: 97%, 577 MB.
  - On Linux: 99.4%, 811 MB.
  - On Windows: 99.8%, 449 MB.
- **Native views:**
  - On a developer Mac, run in the foreground: 100%, every page at 120 frames a second, but 2,528 MB, about four times the iframes.
  - On the CI Mac: 61%, at 33 to 46 frames a second with stalls up to 1.4 seconds, and 1,715 MB.
  - On Linux: 99.8%, 1,153 MB.
  - On Windows: 100%, 562 MB.

## Findings

- **Iframes moved by one transform are smooth.** They passed the bar on every platform, with no dropped frames on real Mac hardware, and they used the least memory everywhere.
- **Native views are the wrong tool for a canvas, though not because of smoothness.** On real Mac hardware they were as smooth as iframes, and they only failed the bar on the CI Mac. But they used about four times the memory of iframes on the developer Mac, and three times on the CI Mac. They also cannot be scaled visually: zooming one changes its page's layout instead of shrinking it, which a canvas needs.
- **Chromium slows or pauses frames that are off-screen,** including their timers. A frame partly outside the window drew 10 to 65 frames a second instead of the full rate. This is useful for the frame lifecycle (0008), because off-screen frames cost little without any work from us. Anything that talks to a frame must not wait on it, because a paused frame may never answer.
- **Every live frame needs its own isolated copy of the project.** Three development servers sharing one folder fought over Vite's dependency cache, and one never started.
- **A fresh copy's first page load takes 15 to 25 seconds,** while the development server prepares its dependencies. This adds to finding 0029's case for preparing copies ahead of time.
- **Three live frames exceed today's memory budget.** With three frames the app used 450 to 810 MB, against the shell's current 512 MB limit, which covers an empty window. Phase 5 needs a memory budget that accounts for live frames per frame, set from measurements and approved, rather than the current limit being raised quietly.
- **Electron's main process is throttled when the app is in the background on macOS.** Its timers ran three and a half times slow while another app had focus. Nothing time-critical should depend on the interface's main process. This fits the architecture, which puts processes and timing in the daemon.

## Decision

Go. Frames are iframes moved by CSS transforms in the interface layer, as decision 0012 says. Native views are not used for the canvas, because of their memory cost and because they cannot be scaled visually. Phase 5 builds the frame lifecycle on top of Chromium's own throttling of off-screen frames, and gives each live frame its own isolated copy and a measured memory budget.

## Not tested

- More than three frames.
- Interacting with a frame while panning.
- Heavier applications than the Vite fixture, and the Next.js fixture.
- Frames served from distinct local hostnames (0007).

## Revisit when

Many frames, or heavy applications, break the smoothness bar with iframes. Revisit also if Chromium changes how it throttles off-screen frames.
