// The early interface (Phase 3): the sessions the daemon runs, a way to start and discard them, and
// the chosen session's transcript, prompt and snapshots.

import { useState, useSyncExternalStore, type SubmitEvent } from "react";
import type { Session } from "@senta/protocol";
import type { Bridge } from "../bridge.ts";
import type { Client } from "./client.ts";
import { SessionDetail } from "./SessionDetail.tsx";
import type { Connection } from "./view.ts";

export function App({ client, api }: { client: Client; api: Bridge }) {
  const view = useSyncExternalStore(client.subscribe, client.getSnapshot);
  // Which session is shown is the page's own concern, not state worth keeping (decision 0001).
  const [selected, setSelected] = useState<string | undefined>(undefined);
  const current = view.sessions.find((session) => session.id === selected);
  return (
    <main>
      <header>
        <h1>senta</h1>
        <Status connection={view.connection} />
      </header>
      {view.connection.state === "connected" && (
        <>
          <div className="layout">
            <div>
              <NewSession client={client} api={api} agents={view.agents} />
              <Sessions
                client={client}
                sessions={view.sessions}
                selected={selected}
                onSelect={setSelected}
              />
            </div>
            {current === undefined ? (
              <p className="empty pane">
                Choose a session to see its transcript.
              </p>
            ) : (
              <SessionDetail
                key={current.id}
                client={client}
                api={api}
                session={current}
                transcript={view.transcripts[current.id]}
                outcome={view.outcomes[current.id]}
                changes={view.changes[current.id]}
                problems={view.problems.at(-1)?.request ?? 0}
                terminals={view.terminals.filter(
                  (terminal) => terminal.session === current.id,
                )}
              />
            )}
          </div>
          {view.problems.length > 0 && (
            <section className="problems" aria-label="Problems">
              {view.problems.map((problem) => (
                <p key={problem.request}>{problem.reason}</p>
              ))}
            </section>
          )}
        </>
      )}
    </main>
  );
}

function Status({ connection }: { connection: Connection }) {
  switch (connection.state) {
    case "connecting":
      return <p className="status">Connecting to the daemon…</p>;
    case "connected":
      return (
        <p className="status">Connected to daemon {connection.daemonVersion}</p>
      );
    case "failed":
      return (
        <p className="status failed">
          Could not connect to the daemon: {connection.reason}
        </p>
      );
  }
}

function NewSession({
  client,
  api,
  agents,
}: {
  client: Client;
  api: Bridge;
  agents: readonly string[];
}) {
  const [project, setProject] = useState("");
  const [base, setBase] = useState("HEAD");
  const [agent, setAgent] = useState(agents[0] ?? "");
  const chosenAgent = agents.includes(agent) ? agent : (agents[0] ?? "");

  function start(event: SubmitEvent<HTMLFormElement>): void {
    event.preventDefault();
    client.send((request) => ({
      type: "startSession",
      request,
      project,
      base,
      agent: chosenAgent,
    }));
  }

  return (
    <form className="new-session" onSubmit={start}>
      <h2>New session</h2>
      <label>
        Project folder
        <span className="row">
          <input
            value={project}
            onChange={(event) => {
              setProject(event.target.value);
            }}
            placeholder="/path/to/project"
            required
          />
          <button
            type="button"
            onClick={() => {
              void api.chooseFolder().then((folder) => {
                if (folder !== undefined) {
                  setProject(folder);
                }
              });
            }}
          >
            Choose…
          </button>
        </span>
      </label>
      <label>
        Start from
        <input
          value={base}
          onChange={(event) => {
            setBase(event.target.value);
          }}
          required
        />
      </label>
      <label>
        Agent
        <select
          value={chosenAgent}
          onChange={(event) => {
            setAgent(event.target.value);
          }}
        >
          {agents.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <button type="submit" disabled={project === "" || chosenAgent === ""}>
        Start session
      </button>
    </form>
  );
}

function Sessions({
  client,
  sessions,
  selected,
  onSelect,
}: {
  client: Client;
  sessions: readonly Session[];
  selected: string | undefined;
  onSelect: (session: string) => void;
}) {
  return (
    <section aria-label="Sessions">
      <h2>Sessions</h2>
      {sessions.length === 0 ? (
        <p className="empty">No sessions yet.</p>
      ) : (
        <ul className="sessions">
          {sessions.map((session) => (
            <SessionRow
              key={session.id}
              client={client}
              session={session}
              chosen={session.id === selected}
              onSelect={() => {
                onSelect(session.id);
              }}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function state(session: Session): string {
  if (session.busy) {
    return "working";
  }
  return session.active ? "ready" : "stopped";
}

function SessionRow({
  client,
  session,
  chosen,
  onSelect,
}: {
  client: Client;
  session: Session;
  chosen: boolean;
  onSelect: () => void;
}) {
  // Discarding removes the session's copy and all its work, so it takes a second click.
  const [confirming, setConfirming] = useState(false);
  const turns = session.snapshots.length - 1;
  return (
    <li className={chosen ? "session chosen" : "session"}>
      <button className="pick" onClick={onSelect} aria-pressed={chosen}>
        <span className="title">
          <span className={`state ${state(session)}`}>{state(session)}</span>{" "}
          {session.agent} on {session.project}
        </span>
        <span className="detail">
          from {session.base} · {turns} snapshot{turns === 1 ? "" : "s"} after
          the start
          {session.forkedFrom !== null &&
            ` · forked from ${session.forkedFrom}`}
        </span>
      </button>
      {confirming ? (
        <span className="row">
          <button
            className="danger"
            onClick={() => {
              client.send((request) => ({
                type: "discard",
                request,
                session: session.id,
              }));
            }}
          >
            Discard its work
          </button>
          <button
            onClick={() => {
              setConfirming(false);
            }}
          >
            Keep
          </button>
        </span>
      ) : (
        <button
          disabled={session.busy}
          onClick={() => {
            setConfirming(true);
          }}
        >
          Discard…
        </button>
      )}
    </li>
  );
}
