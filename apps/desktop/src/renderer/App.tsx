// The window: projects and sessions on the left, the chosen session's conversation in the middle,
// and its changes, preview and terminals on the right (decisions 0055 and 0064).

import {
  useEffect,
  useState,
  useSyncExternalStore,
  type SubmitEvent,
} from "react";
import type { Bridge } from "../bridge.ts";
import type { Client } from "./client.ts";
import { CrossIcon, SidebarIcon } from "./icons.tsx";
import {
  PANEL,
  SIDEBAR,
  columnWidth,
  fitColumns,
  type Widths,
} from "./layout.ts";
import { notices, type Notice } from "./notices.ts";
import { Resizer } from "./Resizer.tsx";
import { RightPanel, type Opened } from "./RightPanel.tsx";
import { SessionDetail } from "./SessionDetail.tsx";
import { Sidebar, type Selection } from "./Sidebar.tsx";
import type { Connection } from "./view.ts";

export function App({ client, api }: { client: Client; api: Bridge }) {
  const view = useSyncExternalStore(client.subscribe, client.getSnapshot);
  // What is shown is the page's own concern, not state worth keeping (decision 0001).
  const [selected, setSelected] = useState<Selection | undefined>(undefined);
  const [sidebar, setSidebar] = useState(true);
  // How wide the side columns are: the person's to set, kept while the app runs (decision 0062).
  const [widths, setWidths] = useState<Widths>({
    sidebar: SIDEBAR.initial,
    panel: PANEL.initial,
  });
  const sidebarWidth = sidebar ? widths.sidebar : 0;
  const resizeSidebar = (wanted: number): void => {
    setWidths((was) => ({
      ...was,
      sidebar: columnWidth(wanted, SIDEBAR, window.innerWidth, was.panel),
    }));
  };
  const resizePanel = (wanted: number): void => {
    setWidths((was) => ({
      ...was,
      panel: columnWidth(
        wanted,
        PANEL,
        window.innerWidth,
        sidebar ? was.sidebar : 0,
      ),
    }));
  };
  // A smaller window takes room from the side columns before the conversation.
  useEffect(() => {
    const fit = (): void => {
      setWidths((was) => fitColumns(was, window.innerWidth, sidebar));
    };
    window.addEventListener("resize", fit);
    return () => {
      window.removeEventListener("resize", fit);
    };
  }, [sidebar]);
  // The changes last asked for from the chat, for the right panel to show; `at` tells asks apart.
  const [opened, setOpened] = useState<Opened | undefined>(undefined);
  // Starting a session: false, or the project to start it in, or "" for any.
  const [starting, setStarting] = useState<string | false>(false);
  const [dismissed, setDismissed] = useState<ReadonlySet<number>>(new Set());
  const shownNotices = notices(view.problems, dismissed);
  const current = view.sessions.find(
    (session) => session.id === selected?.session,
  );
  const subagent = current?.subagents.find(
    (one) => one.id === selected?.subagent,
  );
  const startNew = (project?: string): void => {
    setStarting(project ?? "");
  };
  return (
    <div
      className={sidebar ? "window" : "window without-sidebar"}
      style={{
        gridTemplateColumns: `${String(sidebarWidth)}px minmax(0, 1fr) ${String(widths.panel)}px`,
      }}
    >
      <Sidebar
        sessions={view.sessions}
        selected={selected}
        connection={view.connection}
        onSelect={setSelected}
        onApproach={(session) => {
          client.requests.prepare(session);
        }}
        onNew={startNew}
        onHide={() => {
          setSidebar(false);
        }}
      />
      {sidebar && (
        <Resizer
          label="Resize the sidebar"
          edge="left"
          width={widths.sidebar}
          limits={SIDEBAR}
          onResize={resizeSidebar}
        />
      )}
      {current !== undefined && (
        <Resizer
          label="Resize the right panel"
          edge="right"
          width={widths.panel}
          limits={PANEL}
          onResize={resizePanel}
        />
      )}
      {!sidebar && (
        <button
          className="icon-button show-sidebar"
          aria-label="Show the sidebar"
          title="Show the sidebar"
          onClick={() => {
            setSidebar(true);
            setWidths((was) => fitColumns(was, window.innerWidth, true));
          }}
        >
          <SidebarIcon />
        </button>
      )}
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
            subagent={subagent}
            onSelect={setSelected}
            transcript={view.transcripts[current.id]}
            outcome={view.outcomes[current.id]}
            terminals={view.terminals.filter(
              (terminal) => terminal.session === current.id,
            )}
            onOpenChanges={(from, to) => {
              setOpened((was) => ({
                session: current.id,
                from,
                to,
                at: (was?.at ?? 0) + 1,
              }));
            }}
          />
          <RightPanel
            key={`${current.id}-panel`}
            client={client}
            api={api}
            session={current}
            changes={view.changes[current.id]}
            problems={view.problems}
            opened={opened?.session === current.id ? opened : undefined}
            terminals={view.terminals.filter(
              (terminal) => terminal.session === current.id,
            )}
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
      {shownNotices.length > 0 && (
        <section className="notices" aria-label="Problems">
          {shownNotices.map((notice) => (
            <NoticeCard
              key={notice.requests[0]}
              notice={notice}
              onDismiss={() => {
                setDismissed((was) => new Set([...was, ...notice.requests]));
              }}
            />
          ))}
        </section>
      )}
    </div>
  );
}

/** A problem, two lines at most until opened, and how often it happened. */
function NoticeCard({
  notice,
  onDismiss,
}: {
  notice: Notice;
  onDismiss: () => void;
}) {
  const [open, setOpen] = useState(false);
  const times = notice.requests.length;
  return (
    <div className="notice" role="alert">
      <button
        className={open ? "notice-text open" : "notice-text"}
        aria-expanded={open}
        title={open ? undefined : "Show all of it"}
        onClick={() => {
          setOpen((was) => !was);
        }}
      >
        {notice.reason}
      </button>
      {times > 1 && <span className="count">{times}×</span>}
      <button
        className="icon-button small"
        aria-label="Dismiss"
        onClick={onDismiss}
      >
        <CrossIcon size={12} />
      </button>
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
