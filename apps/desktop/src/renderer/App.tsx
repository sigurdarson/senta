// The window: projects and sessions on the left, the chosen session's agent and terminals in the
// middle, and its preview, changes and snapshots on the right (decision 0055).

import { useState, useSyncExternalStore, type SubmitEvent } from "react";
import type { Bridge } from "../bridge.ts";
import type { Client } from "./client.ts";
import { RightPanel } from "./RightPanel.tsx";
import { SessionDetail } from "./SessionDetail.tsx";
import { Sidebar } from "./Sidebar.tsx";
import type { Connection } from "./view.ts";

export function App({ client, api }: { client: Client; api: Bridge }) {
  const view = useSyncExternalStore(client.subscribe, client.getSnapshot);
  // What is shown is the page's own concern, not state worth keeping (decision 0001).
  const [selected, setSelected] = useState<string | undefined>(undefined);
  // Starting a session: false, or the project to start it in, or "" for any.
  const [starting, setStarting] = useState<string | false>(false);
  const current = view.sessions.find((session) => session.id === selected);
  const startNew = (project?: string): void => {
    setStarting(project ?? "");
  };
  return (
    <div className="window">
      <Sidebar
        sessions={view.sessions}
        selected={selected}
        connection={view.connection}
        onSelect={setSelected}
        onNew={startNew}
      />
      {current === undefined ? (
        <Welcome
          connection={view.connection}
          onNew={() => {
            startNew();
          }}
        />
      ) : (
        <>
          <SessionDetail
            key={current.id}
            client={client}
            session={current}
            transcript={view.transcripts[current.id]}
            outcome={view.outcomes[current.id]}
            terminals={view.terminals.filter(
              (terminal) => terminal.session === current.id,
            )}
          />
          <RightPanel
            key={`${current.id}-panel`}
            client={client}
            api={api}
            session={current}
            changes={view.changes[current.id]}
            problems={view.problems.at(-1)?.request ?? 0}
          />
        </>
      )}
      {starting !== false && (
        <NewSession
          client={client}
          api={api}
          agents={view.agents}
          project={starting}
          onClose={() => {
            setStarting(false);
          }}
        />
      )}
      {view.problems.length > 0 && (
        <section className="notices" aria-label="Problems">
          {view.problems.map((problem) => (
            <p key={problem.request} className="notice">
              {problem.reason}
            </p>
          ))}
        </section>
      )}
    </div>
  );
}

function Welcome({
  connection,
  onNew,
}: {
  connection: Connection;
  onNew: () => void;
}) {
  return (
    <section className="welcome" aria-label="Welcome">
      {connection.state === "failed" ? (
        <p className="failed">
          Could not connect to the daemon: {connection.reason}
        </p>
      ) : connection.state === "connecting" ? (
        <p className="dim">Connecting to the daemon…</p>
      ) : (
        <>
          <h1>Put an agent to work on a copy of your project</h1>
          <p className="dim">
            Each session works in its own copy, saved at every turn, so any turn
            can be undone, and nothing reaches your project until you promote
            it.
          </p>
          <button className="solid" onClick={onNew}>
            New session
          </button>
        </>
      )}
    </section>
  );
}

function NewSession({
  client,
  api,
  agents,
  project: initial,
  onClose,
}: {
  client: Client;
  api: Bridge;
  agents: readonly string[];
  project: string;
  onClose: () => void;
}) {
  const [project, setProject] = useState(initial);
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
    onClose();
  }

  return (
    <div
      className="overlay"
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          onClose();
        }
      }}
    >
      <form className="dialog" onSubmit={start} aria-label="New session">
        <h2>New session</h2>
        <label>
          Project folder
          <span className="row">
            <input
              autoFocus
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
        <span className="row end">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="solid"
            disabled={project === "" || chosenAgent === ""}
          >
            Start session
          </button>
        </span>
      </form>
    </div>
  );
}
