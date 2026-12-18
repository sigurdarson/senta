import assert from "node:assert/strict";
import { test } from "node:test";
import { PANEL, SIDEBAR, columnWidth, fitColumns } from "./layout.ts";

await test("a column snaps to the scale and stays within its limits and the centre's room", () => {
  assert.equal(columnWidth(301, SIDEBAR, 1600, 384), 304, "snapped to 8");
  assert.equal(columnWidth(100, SIDEBAR, 1600, 384), SIDEBAR.min);
  assert.equal(columnWidth(900, SIDEBAR, 1600, 384), SIDEBAR.max);
  assert.equal(
    columnWidth(700, PANEL, 1280, 272),
    608,
    "the centre keeps 400 pixels",
  );
  assert.equal(
    columnWidth(700, PANEL, 900, 480),
    PANEL.min,
    "never below its own minimum, even in a small window",
  );
});

await test("a smaller window, or the sidebar coming back, takes room from the panel first", () => {
  assert.deepEqual(
    fitColumns({ sidebar: 272, panel: 880 }, 1280, true),
    { sidebar: 272, panel: 608 },
    "the sidebar comes back as it was and the panel makes room",
  );
  assert.deepEqual(
    fitColumns({ sidebar: 272, panel: 880 }, 1280, false),
    { sidebar: 272, panel: 880 },
    "a hidden sidebar takes no room",
  );
  assert.deepEqual(
    fitColumns({ sidebar: 400, panel: 384 }, 1000, true),
    { sidebar: 280, panel: 320 },
    "once the panel is at its minimum, the sidebar gives way",
  );
});
