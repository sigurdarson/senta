// A transcript as a person reads it: the agent's streamed parts joined into whole replies, and each
// tool call shown once, as it stands now, with what the daemon answered when the agent asked to use it.
// Each sub-agent's work is a transcript of its own, read from the same entries (decision 0058).

import type { ToolStatus, TranscriptEntry, TurnChanges } from "@senta/protocol";

export type Block =
  | { readonly kind: "prompt"; readonly text: string }
  | { readonly kind: "reply"; readonly text: string }
  | { readonly kind: "thought"; readonly text: string }
  | {
      readonly kind: "tool";
      readonly id: string;
      readonly title: string;
      readonly status: ToolStatus;
      /** Whether the daemon allowed it, if the agent asked. */
      readonly allowed: boolean | undefined;
    }
  | {
      readonly kind: "permission";
      readonly title: string;
      readonly allowed: boolean;
    }
  | {
      readonly kind: "subagent";
      readonly id: string;
      readonly title: string | null;
      readonly description: string | null;
    }
  /** What a turn changed, where it ended (decision 0063). */
  | { readonly kind: "changes"; readonly changes: TurnChanges };

/**
 * The blocks of a transcript, in order: the session's own, or with `subagent`, that sub-agent's.
 * Places not yet known are skipped.
 */
export function blocks(
  entries: readonly (TranscriptEntry | undefined)[],
  subagent?: string,
): Block[] {
  const out: Block[] = [];
  const tools = new Map<string, number>();
  for (const recorded of entries) {
    const entry = ofLane(recorded, subagent);
    if (entry === undefined) {
      continue;
    }
    const last = out.at(-1);
    switch (entry.type) {
      case "prompt":
        out.push({ kind: "prompt", text: entry.text });
        break;
      case "agentText":
      case "agentThought": {
        const kind = entry.type === "agentText" ? "reply" : "thought";
        if (last?.kind === kind) {
          out[out.length - 1] = { kind, text: last.text + entry.text };
        } else {
          out.push({ kind, text: entry.text });
        }
        break;
      }
      case "toolCall":
        tools.set(entry.id, out.length);
        out.push({
          kind: "tool",
          id: entry.id,
          title: entry.title,
          status: entry.status,
          allowed: undefined,
        });
        break;
      case "toolCallUpdate": {
        const at = tools.get(entry.id);
        const tool = at === undefined ? undefined : out[at];
        if (at !== undefined && tool?.kind === "tool") {
          out[at] = {
            ...tool,
            title: entry.title ?? tool.title,
            status: entry.status ?? tool.status,
          };
        }
        break;
      }
      case "permission": {
        const at = tools.get(entry.toolCall);
        const tool = at === undefined ? undefined : out[at];
        if (at !== undefined && tool?.kind === "tool") {
          out[at] = { ...tool, allowed: entry.allowed };
        } else {
          out.push({
            kind: "permission",
            title: entry.title ?? "a tool",
            allowed: entry.allowed,
          });
        }
        break;
      }
      case "subagent":
        out.push({
          kind: "subagent",
          id: entry.id,
          title: entry.title,
          description: entry.description,
        });
        break;
      case "turnEnd":
        if (entry.changes !== null) {
          out.push({ kind: "changes", changes: entry.changes });
        }
        break;
      case "fromSubagent":
        break;
    }
  }
  return out;
}

/** An entry as one agent's transcript holds it, or nothing if it is another agent's. */
function ofLane(
  entry: TranscriptEntry | undefined,
  subagent: string | undefined,
): TranscriptEntry | undefined {
  if (entry?.type === "fromSubagent") {
    return entry.subagent === subagent ? entry.entry : undefined;
  }
  return subagent === undefined ? entry : undefined;
}
