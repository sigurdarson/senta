// The right column for one session (decision 0064): a bar with where its work stands and the one
// next step, over tabs for its changes, its preview and its terminals.

import { useEffect, useRef, useState } from "react";
import type { Session, TerminalInfo } from "@senta/protocol";
import type { Bridge } from "../bridge.ts";
import { Changes } from "./Changes.tsx";
import type { Client } from "./client.ts";
import { PreviewControl, Snapshots, type Asked } from "./SessionDetail.tsx";
import { TerminalView } from "./TerminalView.tsx";
import type { View } from "./view.ts";

/** What the column shows: a tab, a terminal by its id, or the session's history. */
type Shown =
  | { readonly kind: "changes" }
  | { readonly kind: "preview" }
  | { readonly kind: "terminal"; readonly id: string }
  | { readonly kind: "history"; readonly asked: Asked | undefined };

/** Changes asked for from elsewhere, such as a turn in the chat. Each ask has its own `at`. */
export interface Opened {
  readonly session: string;
  readonly from: string;
  readonly to: string;
  readonly at: number;
}

export function RightPanel({
  client,
  api,
  session,
  changes,
  problems,
  opened,
  terminals,
}: {
  client: Client;
  api: Bridge;
  session: Session;
  changes: View["changes"][string] | undefined;
  /** Problems the daemon reported, so a request waiting on an answer can stop waiting. */
  problems: View["problems"];
  opened: Opened | undefined;
  terminals: readonly TerminalInfo[];
}) {
  const [shown, setShown] = useState<Shown>({ kind: "changes" });
  // Changes asked for from the chat bring their tab forward.
  const [seen, setSeen] = useState(opened?.at);
  if (opened !== undefined && opened.at !== seen) {
    setSeen(opened.at);
    setShown({ kind: "changes" });
  }
  // A terminal this column asked for is shown as soon as it opens.
  const [opening, setOpening] = useState<number | undefined>(undefined);
  const known = useRef(new Set(terminals.map((terminal) => terminal.id)));
  useEffect(() => {
    const fresh = terminals.find((terminal) => !known.current.has(terminal.id));
    known.current = new Set(terminals.map((terminal) => terminal.id));
    if (opening !== undefined && fresh !== undefined) {
      setShown({ kind: "terminal", id: fresh.id });
      setOpening(undefined);
    }
  }, [terminals, opening]);
  // A closed terminal's tab gives way to the changes.
  const terminal =
    shown.kind === "terminal"
      ? terminals.find((one) => one.id === shown.id)
      : undefined;
  const view: Shown =
    shown.kind === "terminal" && terminal === undefined
      ? { kind: "changes" }
      : shown;

  const tab = (kind: "changes" | "preview", label: string) => (
    <button
      className={view.kind === kind ? "tab chosen" : "tab"}
      aria-pressed={view.kind === kind}
      onClick={() => {
        setShown({ kind });
      }}
    >
      {label}
      {kind === "preview" && session.preview.type === "running" && (
        <span className="dot ready" />
      )}
    </button>
  );
  return (
    <aside className="right" aria-label="Session details">
      <StatusBar
        session={session}
        api={api}
        history={view.kind === "history"}
        onHistory={(asked) => {
          setShown(
            view.kind === "history" && asked === undefined
              ? { kind: "changes" }
              : { kind: "history", asked },
          );
        }}
      />
      <nav className="tabs" aria-label="Views">
        {tab("changes", "Changes")}
        {tab("preview", "Preview")}
        {terminals.map((one, index) => (
          <span
            key={one.id}
            className={
              view.kind === "terminal" && view.id === one.id
                ? "tab chosen"
                : "tab"
            }
          >
            <button
              className="tab-label"
              onClick={() => {
                setShown({ kind: "terminal", id: one.id });
              }}
            >
              <span className="glyph">›_</span> Terminal {index + 1}
            </button>
            <button
              className="tab-close"
              aria-label={`Close terminal ${String(index + 1)}`}
              onClick={() => {
                client.send((request) => ({
                  type: "closeTerminal",
                  request,
                  terminal: one.id,
                }));
              }}
            >
              ×
            </button>
          </span>
        ))}
        <button
          className="icon-button"
          aria-label="New terminal"
          title="New terminal in this session's copy"
          onClick={() => {
            const request = client.send((r) => ({
              type: "openTerminal",
              request: r,
              session: session.id,
              cols: 80,
              rows: 24,
            }));
            setOpening(request);
          }}
        >
          +
        </button>
      </nav>
      {view.kind === "changes" && (
        <Changes
          client={client}
          session={session}
          shown={changes}
          problems={problems}
          opened={opened}
        />
      )}
      {view.kind === "preview" && (
        <PreviewControl client={client} api={api} session={session} />
      )}
      {terminal !== undefined && (
        <div className="body">
          <TerminalView
            key={terminal.id}
            client={client}
            terminal={terminal.id}
          />
        </div>
      )}
      {view.kind === "history" && (
        <Snapshots
          key={view.asked ?? "list"}
          client={client}
          api={api}
          session={session}
          problems={problems.at(-1)?.request ?? 0}
          asked={view.asked}
        />
      )}
    </aside>
  );
}

/**
 * Where the session's work stands, with its history a click away and one next step: keep a
 * point, promote the newest kept point, or open its pull request.
 */
function StatusBar({
  session,
  api,
  history,
  onHistory,
}: {
  session: Session;
  api: Bridge;
  /** Whether the history is what the column shows. */
  history: boolean;
  /** Shows the history, or with nothing asked hides it again, or opens it to keep or promote. */
  onHistory: (asked: Asked | undefined) => void;
}) {
  const kept = [...session.snapshots].reverse().find((s) => s.kept !== null);
  const promoted = kept?.promoted ?? null;
  const url = promoted?.url ?? null;
  const [dot, text] =
    session.snapshots.length <= 1
      ? ["", "No changes yet"]
      : kept === undefined
        ? ["", "Not kept yet"]
        : promoted === null
          ? ["kept", `Kept: ${kept.kept ?? ""}`]
          : url === null
            ? [
                "blocked",
                `Pushed as ${promoted.branch}, without a pull request`,
              ]
            : ["ready", "Pull request open"];
  return (
    <header className="panel-head status-bar">
      <span className={`dot ${dot}`} />
      <span className="status-text" title={text}>
        {text}
      </span>
      <button
        className={history ? "compact toggle on" : "compact toggle"}
        aria-pressed={history}
        title="Every snapshot of this session, to keep, restore, fork or promote"
        onClick={() => {
          onHistory(undefined);
        }}
      >
        History
      </button>
      {session.snapshots.length > 1 && kept === undefined && (
        <button
          className="compact"
          disabled={session.busy}
          onClick={() => {
            onHistory("keep");
          }}
        >
          Keep a point…
        </button>
      )}
      {kept !== undefined && promoted === null && (
        <button
          className="compact solid"
          onClick={() => {
            onHistory("promote");
          }}
        >
          Promote…
        </button>
      )}
      {url !== null && (
        <button
          className="compact"
          onClick={() => {
            api.openPullRequest(url);
          }}
        >
          #{url.split("/").at(-1)} ↗
        </button>
      )}
    </header>
  );
}
