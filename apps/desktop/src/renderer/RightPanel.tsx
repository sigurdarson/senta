// The right column for one session: its preview, its changes and its snapshots, under a bar that
// offers the next step for its newest kept point (decision 0055).

import { useState } from "react";
import type { Session } from "@senta/protocol";
import type { Bridge } from "../bridge.ts";
import { Changes } from "./Changes.tsx";
import type { Client } from "./client.ts";
import { PreviewControl, Snapshots } from "./SessionDetail.tsx";
import type { View } from "./view.ts";

type Panel = "preview" | "changes" | "snapshots";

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
}: {
  client: Client;
  api: Bridge;
  session: Session;
  changes: View["changes"][string] | undefined;
  /** Problems the daemon reported, so a request waiting on an answer can stop waiting. */
  problems: View["problems"];
  opened: Opened | undefined;
}) {
  const [panel, setPanel] = useState<Panel>("changes");
  // Changes asked for from the chat bring their tab forward.
  const [seen, setSeen] = useState(opened?.at);
  if (opened !== undefined && opened.at !== seen) {
    setSeen(opened.at);
    setPanel("changes");
  }
  const tab = (name: Panel, label: string) => (
    <button
      className={panel === name ? "panel-tab chosen" : "panel-tab"}
      aria-pressed={panel === name}
      onClick={() => {
        setPanel(name);
      }}
    >
      {label}
      {name === "preview" && session.preview.type === "running" && (
        <span className="dot ready" />
      )}
    </button>
  );
  return (
    <aside className="right" aria-label="Session details">
      <header className="panel-head">
        {tab("preview", "Preview")}
        {tab("changes", "Changes")}
        {tab("snapshots", "Snapshots")}
      </header>
      <NextStep
        session={session}
        api={api}
        onOpenSnapshots={() => {
          setPanel("snapshots");
        }}
      />
      {panel === "preview" && (
        <PreviewControl client={client} api={api} session={session} />
      )}
      {panel === "changes" && (
        <Changes
          client={client}
          session={session}
          shown={changes}
          problems={problems}
          opened={opened}
        />
      )}
      {panel === "snapshots" && (
        <Snapshots
          client={client}
          api={api}
          session={session}
          problems={problems.at(-1)?.request ?? 0}
        />
      )}
    </aside>
  );
}

/**
 * Where the session's work stands, coloured by it, with one next step: keep a point, promote the
 * newest kept point, or open its pull request.
 */
function NextStep({
  session,
  api,
  onOpenSnapshots,
}: {
  session: Session;
  api: Bridge;
  onOpenSnapshots: () => void;
}) {
  const kept = [...session.snapshots].reverse().find((s) => s.kept !== null);
  if (session.snapshots.length <= 1) {
    return null;
  }
  if (kept === undefined) {
    return (
      <div className="next-step working">
        <span>Not kept yet</span>
        <button onClick={onOpenSnapshots}>Keep a point…</button>
      </div>
    );
  }
  const promoted = kept.promoted;
  if (promoted === null) {
    return (
      <div className="next-step working">
        <span>Kept: {kept.kept}</span>
        <button className="solid" onClick={onOpenSnapshots}>
          Promote…
        </button>
      </div>
    );
  }
  if (promoted.url === null) {
    return (
      <div className="next-step blocked">
        <span>Pushed as {promoted.branch}, without a pull request</span>
      </div>
    );
  }
  const url = promoted.url;
  return (
    <div className="next-step done">
      <span>Pull request open</span>
      <button
        onClick={() => {
          api.openPullRequest(url);
        }}
      >
        #{url.split("/").at(-1)} ↗
      </button>
    </div>
  );
}
