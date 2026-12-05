// The centre column for one session: its title and menu, its tabs (the agent and its terminals), the
// conversation or a terminal, and a status row (decision 0055). The preview, changes and snapshots
// are in the right panel, whose parts are here too.

import { useEffect, useRef, useState, type SubmitEvent } from "react";
import type {
  Session,
  TerminalInfo,
  TranscriptEntry,
  TurnOutcome,
} from "@senta/protocol";
import { TerminalView } from "./TerminalView.tsx";
import { isPreviewUrl, type Bridge } from "../bridge.ts";
import { blocks, type Block } from "./blocks.ts";
import type { Client } from "./client.ts";
import { baseName, sessionLabel, sessionState } from "./sessions.ts";

export function SessionDetail({
  client,
  session,
  transcript,
  outcome,
  terminals,
}: {
  client: Client;
  session: Session;
  transcript: readonly (TranscriptEntry | undefined)[] | undefined;
  outcome: TurnOutcome | undefined;
  terminals: readonly TerminalInfo[];
}) {
  const id = session.id;
  // Which tab is shown: the agent, or one of the session's terminals.
  const [tab, setTab] = useState<string | undefined>(undefined);
  const shown = terminals.find((terminal) => terminal.id === tab);
  // A terminal this page asked for is shown as soon as it opens.
  const [opening, setOpening] = useState<number | undefined>(undefined);
  const known = useRef(new Set(terminals.map((terminal) => terminal.id)));
  useEffect(() => {
    const fresh = terminals.find((terminal) => !known.current.has(terminal.id));
    known.current = new Set(terminals.map((terminal) => terminal.id));
    if (opening !== undefined && fresh !== undefined) {
      setTab(fresh.id);
      setOpening(undefined);
    }
  }, [terminals, opening]);
  const hasHistory = transcript !== undefined;
  // A session's earlier turns are asked for once, when it is first shown.
  useEffect(() => {
    if (!hasHistory) {
      client.send((request) => ({ type: "history", request, session: id }));
    }
  }, [client, id, hasHistory]);

  return (
    <section className="centre" aria-label="Session">
      <TitleRow client={client} session={session} />
      <nav className="tabs" aria-label="Tabs">
        <button
          className={shown === undefined ? "tab chosen" : "tab"}
          onClick={() => {
            setTab(undefined);
          }}
        >
          <span className={`dot ${sessionState(session)}`} /> Agent
        </button>
        {terminals.map((terminal, index) => (
          <span
            key={terminal.id}
            className={shown?.id === terminal.id ? "tab chosen" : "tab"}
          >
            <button
              className="tab-label"
              onClick={() => {
                setTab(terminal.id);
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
                  terminal: terminal.id,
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
          title="New terminal"
          onClick={() => {
            const request = client.send((r) => ({
              type: "openTerminal",
              request: r,
              session: id,
              cols: 80,
              rows: 24,
            }));
            setOpening(request);
          }}
        >
          +
        </button>
      </nav>
      <div className="body">
        {shown === undefined ? (
          <>
            <Transcript blocks={blocks(transcript ?? [])} />
            <Ending outcome={session.busy ? undefined : outcome} />
            <Prompt client={client} session={session} />
          </>
        ) : (
          <TerminalView key={shown.id} client={client} terminal={shown.id} />
        )}
      </div>
      <StatusRow session={session} terminals={terminals.length} />
    </section>
  );
}

function TitleRow({ client, session }: { client: Client; session: Session }) {
  // Discarding removes the session's copy and all its work, so it takes a second click.
  const [menu, setMenu] = useState(false);
  const [confirming, setConfirming] = useState(false);
  return (
    <header className="title-row">
      <span className="title-main">{sessionLabel(session)}</span>
      <span className="title-dim">{baseName(session.project)}</span>
      <span className="title-dim small">from {session.base}</span>
      {session.forkedFrom !== null && (
        <span className="title-dim small">
          forked from {session.forkedFrom.slice(0, 6)}
        </span>
      )}
      <span className="spacer" />
      <span className="menu-anchor">
        <button
          className="icon-button"
          aria-label="Session menu"
          aria-expanded={menu}
          onClick={() => {
            setMenu((was) => !was);
            setConfirming(false);
          }}
        >
          ···
        </button>
        {menu && (
          <div className="popover" role="menu">
            {confirming ? (
              <>
                <p className="detail">
                  This removes the session&apos;s copy and all its work.
                </p>
                <button
                  className="danger"
                  role="menuitem"
                  onClick={() => {
                    client.send((request) => ({
                      type: "discard",
                      request,
                      session: session.id,
                    }));
                    setMenu(false);
                  }}
                >
                  Discard its work
                </button>
              </>
            ) : (
              <button
                role="menuitem"
                disabled={session.busy}
                onClick={() => {
                  setConfirming(true);
                }}
              >
                Discard session…
              </button>
            )}
          </div>
        )}
      </span>
    </header>
  );
}

function StatusRow({
  session,
  terminals,
}: {
  session: Session;
  terminals: number;
}) {
  const state = sessionState(session);
  const kept = session.snapshots.filter((s) => s.kept !== null).length;
  return (
    <footer className="status-row">
      <span className={`status-${state}`}>
        {state === "working"
          ? `${session.agent} is working`
          : state === "ready"
            ? `${session.agent} is ready`
            : state === "failed"
              ? "The preview failed"
              : `${session.agent} starts with the next prompt`}
      </span>
      <span className="sep">·</span>
      <span>
        {session.snapshots.length} snapshot
        {session.snapshots.length === 1 ? "" : "s"}
        {kept > 0 && `, ${String(kept)} kept`}
      </span>
      {terminals > 0 && (
        <>
          <span className="sep">·</span>
          <span>
            {terminals} terminal{terminals === 1 ? "" : "s"}
          </span>
        </>
      )}
      <span className="spacer" />
      <span className="dim">
        {session.preview.type === "running"
          ? "Preview running"
          : session.preview.type === "starting"
            ? "Preview starting…"
            : ""}
      </span>
    </footer>
  );
}

function Transcript({ blocks: shown }: { blocks: Block[] }) {
  if (shown.length === 0) {
    return <p className="empty">Nothing yet. Send a prompt to begin.</p>;
  }
  return (
    <ol className="transcript">
      {shown.map((block, index) => (
        <li key={index} className={block.kind}>
          {describe(block)}
        </li>
      ))}
    </ol>
  );
}

function describe(block: Block): string {
  switch (block.kind) {
    case "prompt":
    case "reply":
    case "thought":
      return block.text;
    case "tool": {
      const answer =
        block.allowed === undefined
          ? ""
          : block.allowed
            ? ", allowed"
            : ", denied";
      return `${block.title} — ${block.status}${answer}`;
    }
    case "permission":
      return `${block.allowed ? "Allowed" : "Denied"}: ${block.title}`;
  }
}

function Ending({ outcome }: { outcome: TurnOutcome | undefined }) {
  switch (outcome?.type) {
    case undefined:
    case "completed":
      return null;
    case "cancelled":
      return <p className="ending">The turn was cancelled.</p>;
    case "refused":
      return <p className="ending">The agent declined to continue.</p>;
    case "limit":
      return <p className="ending">The agent reached a limit.</p>;
    case "failed":
      return <p className="ending failed">The turn failed: {outcome.reason}</p>;
  }
}

function Prompt({ client, session }: { client: Client; session: Session }) {
  const [text, setText] = useState("");

  function send(event: SubmitEvent<HTMLFormElement>): void {
    event.preventDefault();
    client.send((request) => ({
      type: "prompt",
      request,
      session: session.id,
      text,
    }));
    setText("");
  }

  return (
    <form className="prompt-form" onSubmit={send}>
      <textarea
        value={text}
        onChange={(event) => {
          setText(event.target.value);
        }}
        placeholder={
          session.active
            ? "Tell the agent what to do"
            : "Tell the agent what to do. It starts again with this prompt."
        }
        rows={3}
        aria-label="Prompt"
      />
      <span className="row">
        <button type="submit" disabled={session.busy || text.trim() === ""}>
          Send
        </button>
        {session.busy && (
          <button
            type="button"
            onClick={() => {
              client.send((request) => ({
                type: "cancel",
                request,
                session: session.id,
              }));
            }}
          >
            Stop this turn
          </button>
        )}
      </span>
    </form>
  );
}

export function PreviewControl({
  client,
  api,
  session,
}: {
  client: Client;
  api: Bridge;
  session: Session;
}) {
  const preview = session.preview;
  const running = preview.type === "running" || preview.type === "starting";
  // Changing the key reloads the frame from its address.
  const [loads, setLoads] = useState(0);
  const url =
    preview.type === "running" && isPreviewUrl(preview.url)
      ? preview.url
      : undefined;
  return (
    <section aria-label="Preview">
      <p className={preview.type === "failed" ? "failed" : "detail"}>
        {preview.type === "stopped" && "Not running."}
        {preview.type === "starting" &&
          "Starting… A first start installs dependencies, which can take a while."}
        {preview.type === "running" && `Running at ${preview.url}`}
        {preview.type === "failed" && `Could not run: ${preview.reason}`}
      </p>
      <span className="row">
        <button
          onClick={() => {
            client.send((request) => ({
              type: running ? "stopPreview" : "startPreview",
              request,
              session: session.id,
            }));
          }}
        >
          {running ? "Stop preview" : "Start preview"}
        </button>
        {url !== undefined && (
          <>
            <button
              onClick={() => {
                setLoads((count) => count + 1);
              }}
            >
              Reload
            </button>
            <button
              onClick={() => {
                api.openPreview(url);
              }}
            >
              Open in browser
            </button>
          </>
        )}
      </span>
      {url !== undefined && (
        <>
          {/* The project runs on its own origin, sandboxed, without popups or access to the app. */}
          <iframe
            key={loads}
            className="preview"
            src={url}
            title={`Preview of ${session.agent} on ${session.project}`}
            sandbox="allow-scripts allow-same-origin allow-forms allow-modals"
          />
        </>
      )}
    </section>
  );
}

export function Snapshots({
  client,
  api,
  session,
  problems,
}: {
  client: Client;
  api: Bridge;
  session: Session;
  problems: number;
}) {
  const newestFirst = [...session.snapshots].reverse();
  // The kept point whose promotion is being written, and those sent and not yet answered.
  const [promoting, setPromoting] = useState<string | undefined>(undefined);
  const [sent, setSent] = useState<ReadonlySet<string>>(new Set());
  // A failed promotion is reported as a problem; the button can be used again.
  useEffect(() => {
    setSent(new Set());
  }, [problems]);
  // The snapshot being named for keeping, or "now" for the copy as it is now.
  const [naming, setNaming] = useState<string | undefined>(undefined);
  const keep = (snapshot: string | null, name: string): void => {
    client.send((request) => ({
      type: "keep",
      request,
      session: session.id,
      snapshot,
      name,
    }));
    setNaming(undefined);
  };
  return (
    <section aria-label="Snapshots">
      {naming === "now" ? (
        <NameField
          placeholder="What makes this worth keeping?"
          onDone={(name) => {
            keep(null, name);
          }}
          onCancel={() => {
            setNaming(undefined);
          }}
        />
      ) : (
        <button
          disabled={session.busy}
          onClick={() => {
            setNaming("now");
          }}
        >
          Keep the current state…
        </button>
      )}
      <ul className="snapshots">
        {newestFirst.map((snapshot, index) => (
          <li
            key={snapshot.id}
            className={snapshot.kept === null ? "" : "kept"}
          >
            {naming === snapshot.id ? (
              <NameField
                initial={snapshot.kept ?? ""}
                placeholder="Name this point"
                onDone={(name) => {
                  keep(snapshot.id, name);
                }}
                onCancel={() => {
                  setNaming(undefined);
                }}
              />
            ) : (
              <span>
                {snapshot.kept === null ? (
                  snapshot.label
                ) : (
                  <>
                    <strong>★ {snapshot.kept}</strong>{" "}
                    <span className="detail-inline">{snapshot.label}</span>
                  </>
                )}
              </span>
            )}
            <span className="row">
              {snapshot.promoted !== null &&
                (snapshot.promoted.url === null ? (
                  <span className="detail-inline">
                    Pushed as {snapshot.promoted.branch}
                  </span>
                ) : (
                  <button
                    onClick={() => {
                      if (snapshot.promoted?.url != null) {
                        api.openPullRequest(snapshot.promoted.url);
                      }
                    }}
                  >
                    Pull request ↗
                  </button>
                ))}
              {snapshot.kept !== null && snapshot.promoted === null && (
                <button
                  disabled={sent.has(snapshot.id)}
                  onClick={() => {
                    setPromoting(snapshot.id);
                  }}
                >
                  {sent.has(snapshot.id) ? "Promoting…" : "Promote…"}
                </button>
              )}
              <button
                onClick={() => {
                  setNaming(snapshot.id);
                }}
              >
                {snapshot.kept === null ? "Keep…" : "Rename…"}
              </button>
              {snapshot.kept !== null && (
                <button
                  onClick={() => {
                    client.send((request) => ({
                      type: "unkeep",
                      request,
                      session: session.id,
                      snapshot: snapshot.id,
                    }));
                  }}
                >
                  Unkeep
                </button>
              )}
              {index > 0 && (
                <button
                  disabled={session.busy}
                  onClick={() => {
                    client.send((request) => ({
                      type: "restore",
                      request,
                      session: session.id,
                      snapshot: snapshot.id,
                    }));
                  }}
                >
                  Restore
                </button>
              )}
              <button
                onClick={() => {
                  client.send((request) => ({
                    type: "fork",
                    request,
                    session: session.id,
                    snapshot: snapshot.id,
                  }));
                }}
              >
                Fork
              </button>
            </span>
            {promoting === snapshot.id && snapshot.kept !== null && (
              <PromoteForm
                name={snapshot.kept}
                onSend={(title, body) => {
                  client.send((request) => ({
                    type: "promote",
                    request,
                    session: session.id,
                    snapshot: snapshot.id,
                    title,
                    body,
                  }));
                  setSent((was) => new Set([...was, snapshot.id]));
                  setPromoting(undefined);
                }}
                onCancel={() => {
                  setPromoting(undefined);
                }}
              />
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** What the pull request will say. Promoting makes one commit with these words and pushes it. */
function PromoteForm({
  name,
  onSend,
  onCancel,
}: {
  name: string;
  onSend: (title: string, body: string) => void;
  onCancel: () => void;
}) {
  const [title, setTitle] = useState(name);
  const [body, setBody] = useState("");
  return (
    <form
      className="promote"
      onSubmit={(event) => {
        event.preventDefault();
        onSend(title, body);
      }}
    >
      <p className="detail">
        Promoting makes a pull request from this point, on the project&apos;s
        remote. Your repository&apos;s own checks run as it is pushed.
      </p>
      <input
        autoFocus
        value={title}
        aria-label="Title"
        onChange={(event) => {
          setTitle(event.target.value);
        }}
      />
      <textarea
        value={body}
        rows={4}
        aria-label="Description"
        placeholder="What it changes, and why"
        onChange={(event) => {
          setBody(event.target.value);
        }}
      />
      <span className="row">
        <button type="submit" disabled={title.trim() === ""}>
          Open pull request
        </button>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
      </span>
    </form>
  );
}

function NameField({
  initial = "",
  placeholder,
  onDone,
  onCancel,
}: {
  initial?: string;
  placeholder: string;
  onDone: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initial);
  return (
    <form
      className="row"
      onSubmit={(event) => {
        event.preventDefault();
        onDone(name);
      }}
    >
      <input
        autoFocus
        value={name}
        maxLength={100}
        placeholder={placeholder}
        onChange={(event) => {
          setName(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            onCancel();
          }
        }}
      />
      <button type="submit" disabled={name.trim() === ""}>
        Keep
      </button>
      <button type="button" onClick={onCancel}>
        Cancel
      </button>
    </form>
  );
}
