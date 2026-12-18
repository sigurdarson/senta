// What a session changed: from its start, or between any two snapshots, file by file.

import { useEffect, useState } from "react";
import type { FileChange, Session } from "@senta/protocol";
import type { Client } from "./client.ts";
import { diffRows, splitPath } from "./diff.ts";
import { ChevronIcon } from "./icons.tsx";
import type { Opened } from "./RightPanel.tsx";
import type { View } from "./view.ts";

type Shown =
  | {
      readonly from: string;
      readonly to: string;
      readonly files: readonly FileChange[];
    }
  | undefined;

export function Changes({
  client,
  session,
  shown,
  problems,
  opened,
}: {
  client: Client;
  session: Session;
  shown: Shown;
  problems: View["problems"];
  /** Changes asked for from elsewhere, which replace the ends chosen here. */
  opened: Opened | undefined;
}) {
  const snapshots = session.snapshots;
  // Unchosen ends follow the session: from its start, to its latest snapshot.
  const [chosenFrom, setFrom] = useState(opened?.from);
  const [chosenTo, setTo] = useState(opened?.to);
  const [seen, setSeen] = useState(opened?.at);
  if (opened !== undefined && opened.at !== seen) {
    setSeen(opened.at);
    setFrom(opened.from);
    setTo(opened.to);
  }
  const from = chosenFrom ?? snapshots[0]?.id;
  const to = chosenTo ?? snapshots.at(-1)?.id;
  const id = session.id;
  // The request for the changes shown, so a refusal of it ends the wait.
  const [asked, setAsked] = useState<number | undefined>(undefined);
  useEffect(() => {
    if (from !== undefined && to !== undefined) {
      const request = client.send((request) => ({
        type: "changes",
        request,
        session: id,
        from,
        to,
      }));
      setAsked(request);
    }
  }, [client, id, from, to]);

  const current =
    shown !== undefined && shown.from === from && shown.to === to
      ? shown
      : undefined;
  const pick = (value: string, set: (id: string) => void) => (
    <select
      value={value}
      onChange={(event) => {
        set(event.target.value);
      }}
    >
      {snapshots.map((snapshot) => (
        <option key={snapshot.id} value={snapshot.id}>
          {snapshot.label}
        </option>
      ))}
    </select>
  );

  // Long lines wrap, so a narrow panel shows all of a change; unwrapped, they scroll sideways.
  const [wrap, setWrap] = useState(true);
  const refused =
    current === undefined &&
    problems.some((problem) => problem.request === asked);
  return (
    <section className="panel" aria-label="Changes">
      <div className="panel-tools detail">
        {from !== undefined && to !== undefined && (
          <>
            From {pick(from, setFrom)} to {pick(to, setTo)}
          </>
        )}
        <span className="spacer" />
        <button
          className={wrap ? "compact toggle on" : "compact toggle"}
          aria-pressed={wrap}
          title={wrap ? "Long lines wrap" : "Long lines scroll sideways"}
          onClick={() => {
            setWrap((was) => !was);
          }}
        >
          Wrap
        </button>
      </div>
      <div className="panel-body">
        {refused ? (
          <p className="failed">Could not read these changes.</p>
        ) : current === undefined ? (
          <p className="empty">Looking…</p>
        ) : current.files.length === 0 ? (
          <p className="empty">No changes.</p>
        ) : (
          <ul className={wrap ? "changes wrapped" : "changes"}>
            {current.files.map((file) => (
              <File key={file.path} file={file} />
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}

function File({ file }: { file: FileChange }) {
  const [open, setOpen] = useState(true);
  const { folder, name } = splitPath(file.path);
  return (
    <li className="file-card">
      <button
        className="file-head"
        aria-expanded={open}
        title={
          file.oldPath === null ? file.path : `${file.oldPath} → ${file.path}`
        }
        onClick={() => {
          setOpen((was) => !was);
        }}
      >
        <ChevronIcon open={open} size={12} />
        <span className="file-name">{name}</span>
        <span className="file-folder">
          {file.oldPath === null ? folder : `from ${file.oldPath}`}
        </span>
        {file.kind !== "modified" && file.kind !== "renamed" && (
          <span className="file-kind">{file.kind}</span>
        )}
        {file.binary ? (
          <span className="file-kind">binary</span>
        ) : (
          <span className="file-counts">
            {file.additions > 0 && (
              <span className="plus">+{file.additions}</span>
            )}
            {file.deletions > 0 && (
              <span className="minus">−{file.deletions}</span>
            )}
          </span>
        )}
      </button>
      {open && !file.binary && (
        <Diff patch={file.patch} truncated={file.truncated} />
      )}
    </li>
  );
}

/** A file's change, line by line, with the unchanged lines between its hunks counted. */
function Diff({ patch, truncated }: { patch: string; truncated: boolean }) {
  const rows = diffRows(patch);
  return (
    <div className="diff" role="table" aria-label="Changed lines">
      <div className="diff-lines">
        {rows.map((row, index) =>
          row.kind === "gap" ? (
            <div key={index} className="diff-row gap" role="row">
              <span className="diff-number" />
              <span className="diff-text">
                {row.lines === 1
                  ? "1 unchanged line"
                  : `${String(row.lines)} unchanged lines`}
              </span>
            </div>
          ) : (
            <div key={index} className={`diff-row ${row.kind}`} role="row">
              <span className="diff-number">{row.number}</span>
              <span className="diff-text">{row.text}</span>
            </div>
          ),
        )}
        {truncated && (
          <div className="diff-row gap" role="row">
            <span className="diff-number" />
            <span className="diff-text">
              The rest of this change is too long to show.
            </span>
          </div>
        )}
      </div>
    </div>
  );
}
