// What a session changed: from its start, or between any two snapshots, file by file.

import { useEffect, useState } from "react";
import type { FileChange, Session } from "@senta/protocol";
import type { Client } from "./client.ts";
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
}: {
  client: Client;
  session: Session;
  shown: Shown;
  problems: View["problems"];
}) {
  const snapshots = session.snapshots;
  // Unchosen ends follow the session: from its start, to its latest snapshot.
  const [chosenFrom, setFrom] = useState<string | undefined>(undefined);
  const [chosenTo, setTo] = useState<string | undefined>(undefined);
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
      </div>
      <div className="panel-body">
        {refused ? (
          <p className="failed">Could not read these changes.</p>
        ) : current === undefined ? (
          <p className="empty">Looking…</p>
        ) : current.files.length === 0 ? (
          <p className="empty">No changes.</p>
        ) : (
          <ul className="changes">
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
  const [open, setOpen] = useState(false);
  const name =
    file.oldPath === null ? file.path : `${file.oldPath} → ${file.path}`;
  return (
    <li>
      <button
        className="pick"
        aria-expanded={open}
        onClick={() => {
          setOpen((was) => !was);
        }}
      >
        <span className={`kind ${file.kind}`}>{file.kind}</span> {name}{" "}
        <span className="counts">
          {file.binary
            ? "binary"
            : `+${String(file.additions)} −${String(file.deletions)}`}
        </span>
      </button>
      {open && !file.binary && (
        <pre className="patch">
          {file.patch.split("\n").map((line, index) => (
            <span key={index} className={lineKind(line)}>
              {line}
              {"\n"}
            </span>
          ))}
          {file.truncated && (
            <span className="hunk">… the rest of this change is not shown</span>
          )}
        </pre>
      )}
    </li>
  );
}

function lineKind(line: string): string {
  if (line.startsWith("@@")) {
    return "hunk";
  }
  if (line.startsWith("+") && !line.startsWith("+++")) {
    return "added";
  }
  if (line.startsWith("-") && !line.startsWith("---")) {
    return "removed";
  }
  return "";
}
