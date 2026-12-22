// The left column, after the person's reference layout (decision 0060): hiding the column and starting
// a session at the top, then each project with its sessions under it, and each session's sub-agents
// nested on a tree line under it. A project folds away. Every row shows its state with a dot.

import type { CSSProperties } from "react";
import { useState } from "react";
import type { Session, Subagent } from "@senta/protocol";
import { ComposeIcon, PlusIcon, SidebarIcon } from "./icons.tsx";
import {
  baseName,
  sessionLabel,
  sessionState,
  subagentLabel,
  subagentRows,
  tileColour,
  type SessionState,
} from "./sessions.ts";
import type { Connection } from "./view.ts";

/** What the centre shows: a session, or one of its sub-agents. */
export interface Selection {
  readonly session: string;
  readonly subagent?: string | undefined;
}

/** Which state a folded project shows: the one that most needs looking at. */
const URGENCY: readonly SessionState[] = [
  "blocked",
  "failed",
  "working",
  "ready",
  "stopped",
];

export function Sidebar({
  sessions,
  selected,
  connection,
  onSelect,
  onApproach,
  onNew,
  onHide,
}: {
  sessions: readonly Session[];
  selected: Selection | undefined;
  connection: Connection;
  onSelect: (selection: Selection) => void;
  /** The pointer or the focus reached a session that is not open, which is likely opened next. */
  onApproach: (session: Session) => void;
  /** Starts a new session, in `project` if given. */
  onNew: (project?: string) => void;
  onHide: () => void;
}) {
  // Folding is how this window looks, not state worth keeping (decision 0001).
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const projects = new Map<string, Session[]>();
  for (const session of sessions) {
    projects.set(session.project, [
      ...(projects.get(session.project) ?? []),
      session,
    ]);
  }
  const toggle = (project: string): void => {
    setFolded((was) => {
      const next = new Set(was);
      if (next.has(project)) {
        next.delete(project);
      } else {
        next.add(project);
      }
      return next;
    });
  };
  return (
    <aside className="sidebar">
      <div className="side-top">
        <span className="wordmark">senta</span>
        <button
          className="icon-button"
          aria-label="Hide the sidebar"
          title="Hide the sidebar"
          onClick={onHide}
        >
          <SidebarIcon />
        </button>
        <span className="spacer" />
        <button
          className="icon-button"
          aria-label="New session"
          title="New session"
          onClick={() => {
            onNew();
          }}
        >
          <ComposeIcon />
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
        {[...projects].map(([project, list]) => {
          const open = !folded.has(project);
          const states = list.map(sessionState);
          const urgent = URGENCY.find((state) => states.includes(state));
          return (
            <section key={project} aria-label={baseName(project)}>
              <div className="project-head" title={project}>
                <button
                  className="side-row project"
                  aria-expanded={open}
                  onClick={() => {
                    toggle(project);
                  }}
                >
                  <span
                    className="tile"
                    style={{ background: tileColour(project) }}
                  >
                    {baseName(project).slice(0, 1).toUpperCase()}
                  </span>
                  <span className="label">{baseName(project)}</span>
                  {!open && (
                    <>
                      <span className="count">{list.length}</span>
                      {urgent !== undefined && (
                        <span className={`dot ${urgent}`} />
                      )}
                    </>
                  )}
                </button>
                <button
                  className="icon-button small project-new"
                  aria-label={`New session in ${baseName(project)}`}
                  title="New session here"
                  onClick={() => {
                    onNew(project);
                  }}
                >
                  <PlusIcon size={12} />
                </button>
              </div>
              {open && (
                <ul className="side-tree">
                  {list.map((session) => (
                    <SessionRows
                      key={session.id}
                      session={session}
                      selected={selected}
                      onSelect={onSelect}
                      onApproach={onApproach}
                    />
                  ))}
                </ul>
              )}
            </section>
          );
        })}
      </div>
      <div className="side-foot">
        <span
          className={`dot ${connection.state === "connected" ? "ready" : "failed"}`}
        />
        <span>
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

/** A session's row, then its sub-agents': all of them while it is open, else those at work. */
function SessionRows({
  session,
  selected,
  onSelect,
  onApproach,
}: {
  session: Session;
  selected: Selection | undefined;
  onSelect: (selection: Selection) => void;
  onApproach: (session: Session) => void;
}) {
  const open = selected?.session === session.id;
  const chosen = open && selected.subagent === undefined;
  const rows = subagentRows(session, open);
  // An open session has what it shows, and may show other changes than the ones asked for here.
  const approach = (): void => {
    if (!open) {
      onApproach(session);
    }
  };
  return (
    <li onPointerEnter={approach} onFocus={approach}>
      <button
        className={chosen ? "side-row session chosen" : "side-row session"}
        aria-current={chosen}
        title={`${session.agent} · ${session.id}`}
        onClick={() => {
          onSelect({ session: session.id });
        }}
      >
        <span className="label">{sessionLabel(session)}</span>
        <span
          className={`dot ${sessionState(session)}`}
          title={
            sessionState(session) === "blocked"
              ? "waiting for you"
              : sessionState(session)
          }
        />
      </button>
      {rows.length > 0 && (
        <ul className="side-tree nested">
          {rows.map(({ subagent, depth }) => (
            <li key={subagent.id} style={indent(depth)}>
              <SubagentRow
                subagent={subagent}
                chosen={open && selected.subagent === subagent.id}
                onSelect={() => {
                  onSelect({ session: session.id, subagent: subagent.id });
                }}
              />
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** A nested row is indented a whole step for each sub-agent above it. */
function indent(depth: number): CSSProperties {
  return { marginLeft: `calc(var(--space-2) * ${String(depth)})` };
}

function SubagentRow({
  subagent,
  chosen,
  onSelect,
}: {
  subagent: Subagent;
  chosen: boolean;
  onSelect: () => void;
}) {
  // An idle sub-agent shows no dot: only work in progress, or waiting on the person, needs one.
  const dot =
    subagent.state === "working"
      ? "working"
      : subagent.state === "blocked"
        ? "blocked"
        : undefined;
  return (
    <button
      className={chosen ? "side-row subagent chosen" : "side-row subagent"}
      aria-current={chosen}
      title={subagent.description ?? subagentLabel(subagent)}
      onClick={onSelect}
    >
      <span className="label">{subagentLabel(subagent)}</span>
      {dot !== undefined && <span className={`dot ${dot}`} title={dot} />}
    </button>
  );
}
