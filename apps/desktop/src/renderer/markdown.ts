// A small reader for the Markdown agents write: headings, paragraphs, lists, quotes, fenced code,
// rules, and inline code, bold, italics and links. It makes a tree for React to draw, never markup,
// so nothing an agent writes can run in the page. Text still streaming in reads as it would once
// finished: an unclosed code block runs to the end.

export type Inline =
  | { readonly type: "text"; readonly text: string }
  | { readonly type: "code"; readonly text: string }
  | { readonly type: "strong"; readonly children: readonly Inline[] }
  | { readonly type: "em"; readonly children: readonly Inline[] }
  | {
      readonly type: "link";
      readonly href: string;
      readonly children: readonly Inline[];
    };

export type Block =
  | { readonly type: "paragraph"; readonly children: readonly Inline[] }
  | {
      readonly type: "heading";
      readonly level: number;
      readonly children: readonly Inline[];
    }
  | {
      readonly type: "list";
      readonly ordered: boolean;
      readonly items: readonly (readonly Inline[])[];
    }
  | { readonly type: "quote"; readonly children: readonly Inline[] }
  | { readonly type: "code"; readonly language: string; readonly text: string }
  | { readonly type: "rule" };

const FENCE = /^\s*(```|~~~)\s*([\w+-]*)\s*$/;
const HEADING = /^(#{1,6})\s+(.*)$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d+[.)]\s+(.*)$/;
const QUOTE = /^\s*>\s?(.*)$/;
const RULE = /^\s*([-*_])(\s*\1){2,}\s*$/;

/** The blocks of a Markdown text. */
export function parse(source: string): Block[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index] ?? "";
    const fence = FENCE.exec(line);
    if (fence !== null) {
      const marker = fence[1] ?? "```";
      const body: string[] = [];
      index += 1;
      while (
        index < lines.length &&
        !(lines[index] ?? "").trim().startsWith(marker)
      ) {
        body.push(lines[index] ?? "");
        index += 1;
      }
      index += 1;
      blocks.push({
        type: "code",
        language: fence[2] ?? "",
        text: body.join("\n"),
      });
      continue;
    }
    if (line.trim() === "") {
      index += 1;
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading !== null) {
      blocks.push({
        type: "heading",
        level: (heading[1] ?? "#").length,
        children: inline(heading[2] ?? ""),
      });
      index += 1;
      continue;
    }
    if (RULE.test(line)) {
      blocks.push({ type: "rule" });
      index += 1;
      continue;
    }
    const ordered = NUMBERED.test(line);
    if (ordered || BULLET.test(line)) {
      const pattern = ordered ? NUMBERED : BULLET;
      const items: Inline[][] = [];
      while (index < lines.length) {
        const item = pattern.exec(lines[index] ?? "");
        if (item !== null) {
          items.push(inline(item[1] ?? ""));
        } else if (
          (lines[index] ?? "").trim() !== "" &&
          /^\s{2,}/.test(lines[index] ?? "") &&
          items.length > 0
        ) {
          // An indented line continues the item above it.
          const last = items.pop() ?? [];
          items.push([
            ...last,
            { type: "text", text: " " },
            ...inline((lines[index] ?? "").trim()),
          ]);
        } else {
          break;
        }
        index += 1;
      }
      blocks.push({ type: "list", ordered, items });
      continue;
    }
    if (QUOTE.test(line)) {
      const quoted: string[] = [];
      while (index < lines.length && QUOTE.test(lines[index] ?? "")) {
        quoted.push(QUOTE.exec(lines[index] ?? "")?.[1] ?? "");
        index += 1;
      }
      blocks.push({ type: "quote", children: inline(quoted.join(" ")) });
      continue;
    }
    const paragraph: string[] = [];
    while (index < lines.length) {
      const next = lines[index] ?? "";
      if (
        next.trim() === "" ||
        FENCE.test(next) ||
        HEADING.test(next) ||
        BULLET.test(next) ||
        NUMBERED.test(next) ||
        QUOTE.test(next) ||
        RULE.test(next)
      ) {
        break;
      }
      paragraph.push(next.trim());
      index += 1;
    }
    blocks.push({ type: "paragraph", children: inline(paragraph.join(" ")) });
  }
  return blocks;
}

/** The inline parts of one line or paragraph of text. */
export function inline(text: string): Inline[] {
  const out: Inline[] = [];
  let plain = "";
  const flush = (): void => {
    if (plain !== "") {
      out.push({ type: "text", text: plain });
      plain = "";
    }
  };
  let at = 0;
  while (at < text.length) {
    const rest = text.slice(at);
    if (rest.startsWith("`")) {
      const end = text.indexOf("`", at + 1);
      if (end > at + 1) {
        flush();
        out.push({ type: "code", text: text.slice(at + 1, end) });
        at = end + 1;
        continue;
      }
    }
    const link = /^\[([^\]]+)\]\(([^)\s]+)\)/.exec(rest);
    if (link !== null) {
      flush();
      out.push({
        type: "link",
        href: link[2] ?? "",
        children: inline(link[1] ?? ""),
      });
      at += link[0].length;
      continue;
    }
    const strong = /^(\*\*|__)(?=\S)([\s\S]*?\S)\1/.exec(rest);
    if (strong !== null) {
      flush();
      out.push({ type: "strong", children: inline(strong[2] ?? "") });
      at += strong[0].length;
      continue;
    }
    // Only stars make italics: underscores sit inside names such as file_name too often.
    const em = /^\*(?=\S)([^*]*?\S)\*(?!\*)/.exec(rest);
    if (em !== null) {
      flush();
      out.push({ type: "em", children: inline(em[1] ?? "") });
      at += em[0].length;
      continue;
    }
    plain += text[at] ?? "";
    at += 1;
  }
  flush();
  return out;
}
