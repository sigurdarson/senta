// The left column, after Ember (decision 0055): starting a session, then each workspace, which is a
// project, with its worktrees, which are its sessions' copies, curving off a branch line under it.
// A workspace folds away. Each worktree is named for what its session is about, and shows its state.

import { useState } from "react";
import type { Session } from "@senta/protocol";
import { BranchIcon, ChevronIcon, PlusIcon } from "./icons.tsx";
import {
  baseName,
  sessionLabel,
  sessionState,
  tileColour,
  type SessionState,
} from "./sessions.ts";
import type { Connection } from "./view.ts";

/** Which state a folded workspace shows: the one that most needs looking at. */
const URGENCY: readonly SessionState[] = [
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
  onNew,
}: {
  sessions: readonly Session[];
  selected: string | undefined;
  connection: Connection;
  onSelect: (session: string) => void;
  /** Starts a new session, in `project` if given. */
  onNew: (project?: string) => void;
}) {
  // Folding is how this window looks, not state worth keeping (decision 0001).
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const workspaces = new Map<string, Session[]>();
  for (const session of sessions) {
    const list = workspaces.get(session.project) ?? [];
    list.push(session);
    workspaces.set(session.project, list);
  }
  return (
    <aside className="sidebar">
      <div className="side-top">
        <div className="side-title">
          <span className="wordmark">senta</span>
        </div>
        <div className="side-actions">
          <button
            className="nav"
            onClick={() => {
              onNew();
            }}
          >
            <PlusIcon />
            New session
          </button>
        </div>
      </div>
      <div className="side-list">
        <p className="heading">Workspaces</p>
        {workspaces.size === 0 && (
          <p className="empty side-empty">
            No sessions yet. Start one to put an agent to work on a copy of a
            project.
          </p>
        )}
        {[...workspaces].map(([project, list]) => {
          const open = !folded.has(project);
          const states = list.map(sessionState);
          const urgent = URGENCY.find((state) => states.includes(state));
          return (
            <section key={project} className="workspace" aria-label={project}>
              <div className="workspace-head" title={project}>
                <button
                  className="workspace-toggle"
                  aria-expanded={open}
                  onClick={() => {
                    setFolded((was) => {
                      const next = new Set(was);
                      if (next.has(project)) {
                        next.delete(project);
                      } else {
                        next.add(project);
                      }
                      return next;
                    });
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
                <span className="workspace-tools">
                  <button
                    className="icon-button small"
                    aria-label={`New session in ${baseName(project)}`}
                    title="New session here"
                    onClick={() => {
                      onNew(project);
                    }}
                  >
                    <PlusIcon size={13} />
                  </button>
                  <button
                    className="icon-button small"
                    aria-label={open ? "Fold" : "Unfold"}
                    onClick={() => {
                      setFolded((was) => {
                        const next = new Set(was);
                        if (open) {
                          next.add(project);
                        } else {
                          next.delete(project);
                        }
                        return next;
                      });
                    }}
                  >
                    <ChevronIcon open={open} size={13} />
                  </button>
                </span>
              </div>
              {open && (
                <ul className="worktrees">
                  {list.map((session) => (
                    <li key={session.id}>
                      <button
                        className={
                          session.id === selected
                            ? "worktree chosen"
                            : "worktree"
                        }
                        aria-pressed={session.id === selected}
                        title={`${session.agent} · ${session.id}`}
                        onClick={() => {
                          onSelect(session.id);
                        }}
                      >
                        <BranchIcon size={13} />
                        <span className="label">{sessionLabel(session)}</span>
                        <span
                          className={`dot ${sessionState(session)}`}
                          title={sessionState(session)}
                        />
                      </button>
                    </li>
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
