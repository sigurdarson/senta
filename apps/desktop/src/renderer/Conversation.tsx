// A session's conversation, as a chat: the person's prompts in bubbles on the right, the agent's
// replies as text drawn from its Markdown as it streams in, its thinking and its tools as quiet,
// foldable lines, what each turn changed as a card, and a composer at the bottom.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type {
  Session,
  Subagent,
  TurnChanges,
  TurnOutcome,
} from "@senta/protocol";
import { Asks } from "./Asks.tsx";
import type { Block } from "./blocks.ts";
import type { Client } from "./client.ts";
import { splitPath } from "./diff.ts";
import {
  ArrowUpIcon,
  CheckIcon,
  ChevronIcon,
  CrossIcon,
  StopIcon,
  ThinkingIcon,
  ToolIcon,
} from "./icons.tsx";
import { Markdown } from "./Markdown.tsx";
import { NameField } from "./NameField.tsx";

/** What is drawn: blocks, with tools in a row run together into one foldable group. */
type Item =
  | { readonly kind: "block"; readonly block: Block }
  | {
      readonly kind: "tools";
      readonly tools: readonly Extract<
        Block,
        { kind: "tool" | "permission" }
      >[];
    };

export function items(blocks: readonly Block[]): Item[] {
  const out: Item[] = [];
  for (const block of blocks) {
    const last = out.at(-1);
    if (block.kind === "tool" || block.kind === "permission") {
      if (last?.kind === "tools") {
        out[out.length - 1] = { kind: "tools", tools: [...last.tools, block] };
      } else {
        out.push({ kind: "tools", tools: [block] });
      }
    } else {
      out.push({ kind: "block", block });
    }
  }
  return out;
}

export function Conversation({
  client,
  session,
  subagent,
  blocks,
  outcome,
  onOpenSubagent,
  onOpenChanges,
}: {
  client: Client;
  session: Session;
  /** A sub-agent whose work this is, read-only: it takes its work from the session's agent. */
  subagent: Subagent | undefined;
  blocks: readonly Block[];
  outcome: TurnOutcome | undefined;
  onOpenSubagent: (id: string) => void;
  /** Shows the changes between two snapshots in the right panel. */
  onOpenChanges: (from: string, to: string) => void;
}) {
  const scroller = useRef<HTMLDivElement>(null);
  // Follows new text to the bottom, unless the person scrolled up to read.
  const following = useRef(true);
  useLayoutEffect(() => {
    const element = scroller.current;
    if (element !== null && following.current) {
      element.scrollTop = element.scrollHeight;
    }
  });
  const shown = items(blocks);
  const last = blocks.at(-1);
  const busy =
    subagent === undefined ? session.busy : subagent.state === "working";
  // Working, and the agent has not said anything since: it is thinking.
  const thinking =
    busy &&
    session.asks.length === 0 &&
    (last === undefined || last.kind === "prompt" || last.kind === "thought");
  return (
    <div className="conversation">
      <div
        className="messages"
        ref={scroller}
        onScroll={(event) => {
          const element = event.currentTarget;
          following.current =
            element.scrollHeight - element.scrollTop - element.clientHeight <
            40;
        }}
      >
        <div className="column">
          {shown.length === 0 && !busy && (
            <p className="empty start">
              {subagent === undefined ? (
                <>
                  Tell the agent what to do. It works in its own copy of{" "}
                  {session.project}, so nothing reaches your project until you
                  promote it.
                </>
              ) : (
                "This sub-agent has not reported anything yet."
              )}
            </p>
          )}
          {shown.map((item, index) => (
            <Message
              key={index}
              client={client}
              session={session}
              item={item}
              live={busy && index === shown.length - 1}
              onOpenSubagent={onOpenSubagent}
              onOpenChanges={onOpenChanges}
            />
          ))}
          {thinking && last?.kind !== "thought" && (
            <p className="thinking-line">
              <ThinkingIcon />
              <span className="shimmer">Thinking…</span>
            </p>
          )}
          {subagent === undefined && (
            <Ending outcome={session.busy ? undefined : outcome} />
          )}
        </div>
      </div>
      <Asks client={client} session={session} subagent={subagent} />
      {subagent === undefined ? (
        <Composer client={client} session={session} />
      ) : (
        <p className="composer-note detail">
          A sub-agent takes its work from the session&apos;s agent.
        </p>
      )}
    </div>
  );
}

function Message({
  client,
  session,
  item,
  live,
  onOpenSubagent,
  onOpenChanges,
}: {
  client: Client;
  session: Session;
  item: Item;
  live: boolean;
  onOpenSubagent: (id: string) => void;
  onOpenChanges: (from: string, to: string) => void;
}) {
  if (item.kind === "tools") {
    return <Tools tools={item.tools} live={live} />;
  }
  const block = item.block;
  switch (block.kind) {
    case "prompt":
      return (
        <div className="from-person">
          <p className="bubble">{block.text}</p>
        </div>
      );
    case "reply":
      return <Markdown text={block.text} />;
    case "thought":
      return <Thought text={block.text} live={live} />;
    case "subagent":
      return (
        <button
          className="quiet-line subagent-line"
          title="Show its work"
          onClick={() => {
            onOpenSubagent(block.id);
          }}
        >
          <ToolIcon />
          <span>Started {block.title ?? "a sub-agent"}</span>
          {block.description !== null && (
            <span className="label dim">{block.description}</span>
          )}
          <ChevronIcon open={false} size={12} />
        </button>
      );
    case "changes":
      return (
        <TurnCard
          client={client}
          session={session}
          changes={block.changes}
          onOpen={() => {
            onOpenChanges(block.changes.from, block.changes.to);
          }}
        />
      );
    case "tool":
    case "permission":
      return null;
  }
}

/** How many files a card lists before it says how many more there are. */
const CARD_FILES = 5;

/**
 * What one turn changed, where it ended (decision 0063): its files, which open the change in the
 * right panel, and what can be done with the point it reached.
 */
function TurnCard({
  client,
  session,
  changes,
  onOpen,
}: {
  client: Client;
  session: Session;
  changes: TurnChanges;
  onOpen: () => void;
}) {
  const [naming, setNaming] = useState(false);
  const snapshot = session.snapshots.find((one) => one.id === changes.to);
  const latest = session.snapshots.at(-1)?.id === changes.to;
  const files = changes.files;
  const additions = files.reduce((sum, file) => sum + file.additions, 0);
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0);
  const more = files.length - CARD_FILES;
  return (
    <section className="turn-card" aria-label="Changes in this turn">
      <button className="turn-head" title="Show these changes" onClick={onOpen}>
        <span>
          {files.length === 1
            ? "1 file changed"
            : `${String(files.length)} files changed`}
        </span>
        <Counts additions={additions} deletions={deletions} />
        <span className="spacer" />
        {snapshot?.kept != null && (
          <span className="turn-kept">★ {snapshot.kept}</span>
        )}
      </button>
      <ul className="turn-files">
        {files.slice(0, CARD_FILES).map((file) => {
          const { name, folder } = splitPath(file.path);
          return (
            <li key={file.path}>
              <button className="turn-file" title={file.path} onClick={onOpen}>
                <span className="file-name">{name}</span>
                <span className="file-folder">{folder}</span>
                {file.kind !== "modified" && file.kind !== "renamed" && (
                  <span className="file-kind">{file.kind}</span>
                )}
                <Counts additions={file.additions} deletions={file.deletions} />
              </button>
            </li>
          );
        })}
        {more > 0 && (
          <li className="turn-more">
            {more === 1 ? "and 1 more file" : `and ${String(more)} more files`}
          </li>
        )}
      </ul>
      <div className="turn-actions">
        {naming ? (
          <NameField
            initial={snapshot?.kept ?? ""}
            placeholder="What makes this worth keeping?"
            onDone={(name) => {
              client.send((request) => ({
                type: "keep",
                request,
                session: session.id,
                snapshot: changes.to,
                name,
              }));
              setNaming(false);
            }}
            onCancel={() => {
              setNaming(false);
            }}
          />
        ) : (
          <>
            <button
              className="compact"
              onClick={() => {
                setNaming(true);
              }}
            >
              {snapshot?.kept == null ? "Keep…" : "Rename…"}
            </button>
            {!latest && (
              <button
                className="compact"
                disabled={session.busy}
                title="Put the copy's files back as they were at the end of this turn"
                onClick={() => {
                  client.send((request) => ({
                    type: "restore",
                    request,
                    session: session.id,
                    snapshot: changes.to,
                  }));
                }}
              >
                Restore to here
              </button>
            )}
            <button
              className="compact"
              title="Start a new session from the files as they were at the end of this turn"
              onClick={() => {
                client.send((request) => ({
                  type: "fork",
                  request,
                  session: session.id,
                  snapshot: changes.to,
                }));
              }}
            >
              Fork from here
            </button>
          </>
        )}
      </div>
    </section>
  );
}

/** Lines added and removed, each left out when there are none. */
function Counts({
  additions,
  deletions,
}: {
  additions: number;
  deletions: number;
}) {
  return (
    <span className="file-counts">
      {additions > 0 && <span className="plus">+{additions}</span>}
      {deletions > 0 && <span className="minus">−{deletions}</span>}
    </span>
  );
}

function Thought({ text, live }: { text: string; live: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="thought">
      <button
        className="quiet-line"
        aria-expanded={open}
        onClick={() => {
          setOpen((was) => !was);
        }}
      >
        <ThinkingIcon />
        <span className={live ? "shimmer" : ""}>
          {live ? "Thinking…" : "Thought"}
        </span>
        <ChevronIcon open={open} size={12} />
      </button>
      {open && <p className="thought-text">{text}</p>}
    </div>
  );
}

function ToolLine({
  tool,
}: {
  tool: Extract<Block, { kind: "tool" | "permission" }>;
}) {
  if (tool.kind === "permission") {
    return (
      <p className={tool.allowed ? "tool-line" : "tool-line denied"}>
        {tool.allowed ? <CheckIcon size={12} /> : <CrossIcon size={12} />}
        <span>
          {tool.allowed ? "Allowed" : "Denied"}: {tool.title}
        </span>
      </p>
    );
  }
  const failed = tool.status === "failed" || tool.allowed === false;
  const done = tool.status === "completed";
  return (
    <p className={failed ? "tool-line denied" : "tool-line"}>
      {failed ? (
        <CrossIcon size={12} />
      ) : done ? (
        <CheckIcon size={12} />
      ) : (
        <span className="spinner" />
      )}
      <span className="tool-title">{tool.title}</span>
      {tool.allowed === false && <span className="tag">denied</span>}
    </p>
  );
}

function Tools({
  tools,
  live,
}: {
  tools: readonly Extract<Block, { kind: "tool" | "permission" }>[];
  live: boolean;
}) {
  const [open, setOpen] = useState(false);
  const only = tools[0];
  if (tools.length === 1 && only !== undefined) {
    return <ToolLine tool={only} />;
  }
  const running = tools.some(
    (tool) =>
      tool.kind === "tool" &&
      tool.status !== "completed" &&
      tool.status !== "failed",
  );
  const failed = tools.filter(
    (tool) =>
      (tool.kind === "tool" &&
        (tool.status === "failed" || tool.allowed === false)) ||
      (tool.kind === "permission" && !tool.allowed),
  ).length;
  return (
    <div className="tools">
      <button
        className="quiet-line"
        aria-expanded={open}
        onClick={() => {
          setOpen((was) => !was);
        }}
      >
        <ToolIcon size={12} />
        <span className={live && running ? "shimmer" : ""}>
          {live && running ? "Working" : "Used"} {tools.length} tools
          {failed > 0 && `, ${String(failed)} refused or failed`}
        </span>
        <ChevronIcon open={open} size={12} />
      </button>
      {open && (
        <div className="tool-list">
          {tools.map((tool, index) => (
            <ToolLine key={index} tool={tool} />
          ))}
        </div>
      )}
    </div>
  );
}

function Ending({ outcome }: { outcome: TurnOutcome | undefined }) {
  switch (outcome?.type) {
    case undefined:
    case "completed":
      return null;
    case "cancelled":
      return <p className="ending">Stopped.</p>;
    case "refused":
      return <p className="ending">The agent declined to continue.</p>;
    case "limit":
      return <p className="ending">The agent reached a limit.</p>;
    case "failed":
      return <p className="ending failed">The turn failed: {outcome.reason}</p>;
  }
}

/** How tall the composer's field grows before it scrolls: six bars, as styles.css says. */
const COMPOSER_MAX = 240;

/**
 * Where the person writes, on one line that grows as they write more, with the agent and the send
 * button beside it. Enter sends; Shift and Enter starts a new line.
 */
function Composer({ client, session }: { client: Client; session: Session }) {
  const [text, setText] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  // Grows with what is written, up to a limit, then scrolls.
  useEffect(() => {
    const element = field.current;
    if (element !== null) {
      element.style.height = "auto";
      element.style.height = `${String(Math.min(element.scrollHeight, COMPOSER_MAX))}px`;
    }
  }, [text]);
  const send = (): void => {
    if (session.busy || text.trim() === "") {
      return;
    }
    client.send((request) => ({
      type: "prompt",
      request,
      session: session.id,
      text,
    }));
    setText("");
  };
  return (
    <div className="composer-wrap">
      <form
        className="composer"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea
          ref={field}
          value={text}
          rows={1}
          aria-label="Message"
          placeholder="Message the agent"
          onChange={(event) => {
            // The agent starts while the prompt is written, so sending it need not wait for that
            // (decision 0068).
            if (text === "" && !session.active) {
              client.send((request) => ({
                type: "wakeAgent",
                request,
                session: session.id,
              }));
            }
            setText(event.target.value);
          }}
          onKeyDown={(event) => {
            if (
              event.key === "Enter" &&
              !event.shiftKey &&
              !event.nativeEvent.isComposing
            ) {
              event.preventDefault();
              send();
            }
          }}
        />
        <span className="chip">{session.agent}</span>
        {session.busy ? (
          <button
            type="button"
            className="round"
            aria-label="Stop this turn"
            title="Stop this turn"
            onClick={() => {
              client.send((request) => ({
                type: "cancel",
                request,
                session: session.id,
              }));
            }}
          >
            <StopIcon />
          </button>
        ) : (
          <button
            type="submit"
            className="round solid"
            aria-label="Send"
            title="Send"
            disabled={text.trim() === ""}
          >
            <ArrowUpIcon />
          </button>
        )}
      </form>
    </div>
  );
}
