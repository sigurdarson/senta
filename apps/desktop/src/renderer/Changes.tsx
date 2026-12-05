// What a session changed: from its start, or between any two snapshots, file by file.

import { useEffect, useState } from "react";
import type { FileChange, Session } from "@senta/protocol";
import type { Client } from "./client.ts";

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
}: {
  client: Client;
  session: Session;
  shown: Shown;
}) {
  const snapshots = session.snapshots;
  // Unchosen ends follow the session: from its start, to its latest snapshot.
  const [chosenFrom, setFrom] = useState<string | undefined>(undefined);
  const [chosenTo, setTo] = useState<string | undefined>(undefined);
  const from = chosenFrom ?? snapshots[0]?.id;
  const to = chosenTo ?? snapshots.at(-1)?.id;
  const id = session.id;
  useEffect(() => {
    if (from !== undefined && to !== undefined) {
      client.send((request) => ({
        type: "changes",
        request,
        session: id,
        from,
        to,
      }));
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

  return (
    <section aria-label="Changes">
      <h2>Changes</h2>
      {from !== undefined && to !== undefined && (
        <p className="row detail">
          From {pick(from, setFrom)} to {pick(to, setTo)}
        </p>
      )}
      {current === undefined ? (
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
