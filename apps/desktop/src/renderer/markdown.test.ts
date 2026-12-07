import assert from "node:assert/strict";
import { test } from "node:test";
import { inline, parse } from "./markdown.ts";

await test("an agent's reply reads as headings, paragraphs, lists and code", () => {
  const blocks = parse(
    [
      "## Where things are",
      "",
      "The tree is **clean**,",
      "and nothing waits.",
      "",
      "- **HEAD is detached** at `4ab7811`",
      "- The working tree is clean.",
      "",
      "1. One",
      "2. Two",
      "",
      "```ts",
      "const x = 1;",
      "```",
      "",
      "> quoted",
      "---",
    ].join("\n"),
  );
  assert.deepEqual(
    blocks.map((block) => block.type),
    ["heading", "paragraph", "list", "list", "code", "quote", "rule"],
  );
  assert.deepEqual(blocks[1], {
    type: "paragraph",
    children: [
      { type: "text", text: "The tree is " },
      { type: "strong", children: [{ type: "text", text: "clean" }] },
      { type: "text", text: ", and nothing waits." },
    ],
  });
  assert.deepEqual(blocks[4], {
    type: "code",
    language: "ts",
    text: "const x = 1;",
  });
  const lists = blocks.filter((block) => block.type === "list");
  assert.deepEqual(
    lists.map((list) => [list.ordered, list.items.length]),
    [
      [false, 2],
      [true, 2],
    ],
  );
});

await test("inline code, links and italics, without mistaking names for italics", () => {
  assert.deepEqual(inline("run `pnpm check` in file_name_here and *now*"), [
    { type: "text", text: "run " },
    { type: "code", text: "pnpm check" },
    { type: "text", text: " in file_name_here and " },
    { type: "em", children: [{ type: "text", text: "now" }] },
  ]);
  assert.deepEqual(inline("see [the PR](https://github.com/a/b/pull/1)"), [
    { type: "text", text: "see " },
    {
      type: "link",
      href: "https://github.com/a/b/pull/1",
      children: [{ type: "text", text: "the PR" }],
    },
  ]);
  assert.deepEqual(inline("2 * 3 * 4 and a lone ` tick"), [
    { type: "text", text: "2 * 3 * 4 and a lone ` tick" },
  ]);
});

await test("text still streaming in reads as it would once finished", () => {
  assert.deepEqual(parse("Here:\n\n```sh\nls -la"), [
    { type: "paragraph", children: [{ type: "text", text: "Here:" }] },
    { type: "code", language: "sh", text: "ls -la" },
  ]);
  assert.deepEqual(inline("half **bold"), [
    { type: "text", text: "half **bold" },
  ]);
});
