import assert from "node:assert/strict";
import { test } from "node:test";
import { diffRows, splitPath } from "./diff.ts";

await test("a patch becomes numbered rows, with the lines left out between hunks counted", () => {
  const patch = [
    "diff --git a/card.css b/card.css",
    "index 1111111..2222222 100644",
    "--- a/card.css",
    "+++ b/card.css",
    "@@ -3,3 +3,3 @@ .card {",
    "   flex-direction: column;",
    "-  gap: 8px;",
    "+  gap: 16px;",
    "   padding: 0;",
    "@@ -20,2 +20,3 @@",
    "   color: white;",
    "+  border-radius: 10px;",
    "   width: 1px;",
    "\\ No newline at end of file",
  ].join("\n");
  assert.deepEqual(diffRows(patch), [
    { kind: "gap", lines: 2 },
    { kind: "context", number: 3, text: "  flex-direction: column;" },
    { kind: "removed", number: 4, text: "  gap: 8px;" },
    { kind: "added", number: 4, text: "  gap: 16px;" },
    { kind: "context", number: 5, text: "  padding: 0;" },
    { kind: "gap", lines: 14 },
    { kind: "context", number: 20, text: "  color: white;" },
    { kind: "added", number: 21, text: "  border-radius: 10px;" },
    { kind: "context", number: 22, text: "  width: 1px;" },
  ]);
});

await test("a new file has no gap before it, and lines starting with markers keep them", () => {
  const patch = [
    "diff --git a/new.md b/new.md",
    "new file mode 100644",
    "--- /dev/null",
    "+++ b/new.md",
    "@@ -0,0 +1,2 @@",
    "+# Title",
    "+--- a rule, not a header",
  ].join("\n");
  assert.deepEqual(diffRows(patch), [
    { kind: "added", number: 1, text: "# Title" },
    { kind: "added", number: 2, text: "--- a rule, not a header" },
  ]);
  assert.deepEqual(splitPath("src/components/Card.css"), {
    folder: "src/components/",
    name: "Card.css",
  });
  assert.deepEqual(splitPath("README.md"), { folder: "", name: "README.md" });
});
