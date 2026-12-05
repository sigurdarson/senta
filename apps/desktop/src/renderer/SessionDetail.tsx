// One session: its transcript, a prompt, its preview, and its snapshots to restore or fork from.

import { useEffect, useState, type SubmitEvent } from "react";
import type { Session, TranscriptEntry, TurnOutcome } from "@senta/protocol";
import { blocks, type Block } from "./blocks.ts";
import type { Client } from "./client.ts";

export function SessionDetail({
  client,
  session,
  transcript,
  outcome,
}: {
  client: Client;
  session: Session;
  transcript: readonly (TranscriptEntry | undefined)[] | undefined;
  outcome: TurnOutcome | undefined;
}) {
  const id = session.id;
  const known = transcript !== undefined;
  // A session's earlier turns are asked for once, when it is first shown.
  useEffect(() => {
    if (!known) {
      client.send((request) => ({ type: "history", request, session: id }));
    }
  }, [client, id, known]);

  return (
    <section className="pane" aria-label="Session">
      <Transcript blocks={blocks(transcript ?? [])} />
      <Ending outcome={session.busy ? undefined : outcome} />
      <Prompt client={client} session={session} />
      <PreviewControl client={client} session={session} />
      <Snapshots client={client} session={session} />
    </section>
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

function PreviewControl({
  client,
  session,
}: {
  client: Client;
  session: Session;
}) {
  const preview = session.preview;
  const running = preview.type === "running" || preview.type === "starting";
  return (
    <section aria-label="Preview">
      <h2>Preview</h2>
      <p className={preview.type === "failed" ? "failed" : "detail"}>
        {preview.type === "stopped" && "Not running."}
        {preview.type === "starting" &&
          "Starting… A first start installs dependencies, which can take a while."}
        {preview.type === "running" && `Running at ${preview.url}`}
        {preview.type === "failed" && `Could not run: ${preview.reason}`}
      </p>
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
    </section>
  );
}

function Snapshots({ client, session }: { client: Client; session: Session }) {
  const newestFirst = [...session.snapshots].reverse();
  return (
    <section aria-label="Snapshots">
      <h2>Snapshots</h2>
      <ul className="snapshots">
        {newestFirst.map((snapshot, index) => (
          <li key={snapshot.id}>
            <span>{snapshot.label}</span>
            <span className="row">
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
          </li>
        ))}
      </ul>
    </section>
  );
}
