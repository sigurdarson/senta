// A file's unified diff as a person reads it (decision 0061): each line with the number it has in the
// file it belongs to, added and removed lines marked, and the unchanged lines git left out between
// hunks counted rather than lost.

export type DiffRow =
  | {
      readonly kind: "context" | "added" | "removed";
      /** The line's number: in the new file, or in the old one for a removed line. */
      readonly number: number;
      readonly text: string;
    }
  /** Unchanged lines the patch does not show. */
  | { readonly kind: "gap"; readonly lines: number };

const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;

/** The rows of one file's patch, as git writes it: headers, then hunks. */
export function diffRows(patch: string): DiffRow[] {
  const rows: DiffRow[] = [];
  let old = 0;
  let next = 0;
  let inHunk = false;
  // Where the old file's previous hunk ended, to count the lines left out before the next.
  let oldEnd = 1;
  for (const line of patch.split("\n")) {
    const hunk = HUNK.exec(line);
    if (hunk !== null) {
      old = Number(hunk[1]);
      next = Number(hunk[3]);
      // An empty side starts at 0, as git writes "-0,0" for a new file.
      const skipped = old - oldEnd;
      if (skipped > 0) {
        rows.push({ kind: "gap", lines: skipped });
      }
      oldEnd = old + Number(hunk[2] ?? "1");
      inHunk = true;
      continue;
    }
    if (!inHunk || line.startsWith("\\")) {
      // Headers before the first hunk, and git's note that a file has no final newline.
      continue;
    }
    if (line.startsWith("+")) {
      rows.push({ kind: "added", number: next, text: line.slice(1) });
      next += 1;
    } else if (line.startsWith("-")) {
      rows.push({ kind: "removed", number: old, text: line.slice(1) });
      old += 1;
    } else if (line.startsWith(" ")) {
      rows.push({ kind: "context", number: next, text: line.slice(1) });
      old += 1;
      next += 1;
    }
  }
  return rows;
}

/** A path split for showing: its folder, dimmed, and its name. */
export function splitPath(path: string): { folder: string; name: string } {
  const at = path.lastIndexOf("/");
  return at === -1
    ? { folder: "", name: path }
    : { folder: path.slice(0, at + 1), name: path.slice(at + 1) };
}
