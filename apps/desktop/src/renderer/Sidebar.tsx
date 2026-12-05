// The left column: starting a session, and every project with its sessions under it, each with its
// state at a glance (decision 0055).

import type { Session } from "@senta/protocol";
import {
  baseName,
  sessionLabel,
  sessionState,
  tileColour,
} from "./sessions.ts";
import type { Connection } from "./view.ts";

export function Sidebar({
  sessions,
  selected,
  connection,
  onSelect,
  onNew,
}: {
  sessions: readonly Session[];
  selected: string | undefined;
  connection: Connection;
  onSelect: (session: string) => void;
  onNew: () => void;
}) {
  const projects = new Map<string, Session[]>();
  for (const session of sessions) {
    const list = projects.get(session.project) ?? [];
    list.push(session);
    projects.set(session.project, list);
  }
  return (
    <aside className="sidebar">
      <div className="side-top">
        <button className="nav" onClick={onNew}>
          <span className="nav-icon">＋</span> New session
        </button>
      </div>
      <div className="side-list">
        <p className="heading">Projects</p>
        {projects.size === 0 && (
          <p className="empty side-empty">
            No sessions yet. Start one to put an agent to work on a copy of a
            project.
          </p>
        )}
        {[...projects].map(([project, list]) => (
          <section key={project} className="project" aria-label={project}>
            <p className="project-head" title={project}>
              <span
                className="tile"
                style={{ background: tileColour(project) }}
              >
                {baseName(project).slice(0, 1).toUpperCase()}
              </span>
              {baseName(project)}
            </p>
            <ul className="tree">
              {list.map((session) => (
                <li key={session.id}>
                  <button
                    className={
                      session.id === selected
                        ? "row-button chosen"
                        : "row-button"
                    }
                    aria-pressed={session.id === selected}
                    onClick={() => {
                      onSelect(session.id);
                    }}
                  >
                    <span className="label">{sessionLabel(session)}</span>
                    <span
                      className={`dot ${sessionState(session)}`}
                      title={sessionState(session)}
                    />
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
      <div className="side-foot">
        <span
          className={`dot ${connection.state === "connected" ? "ready" : "failed"}`}
        />
        <span className="foot-text">
          {connection.state === "connected"
            ? `Daemon ${connection.daemonVersion}`
            : connection.state === "connecting"
              ? "Connecting…"
              : "Not connected"}
        </span>
      </div>
    </aside>
  );
}
