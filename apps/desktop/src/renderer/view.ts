// What the page shows, made from the daemon's messages alone. The page holds no state of its own
// (decision 0001): everything here can be rebuilt by connecting again.

import type { DaemonMessage, Session } from "@senta/protocol";

export type Connection =
  | { readonly state: "connecting" }
  | { readonly state: "connected"; readonly daemonVersion: string }
  | { readonly state: "failed"; readonly reason: string };

export interface View {
  readonly connection: Connection;
  readonly agents: readonly string[];
  readonly sessions: readonly Session[];
  /** Requests the daemon could not carry out, newest last, with the request's number. */
  readonly problems: readonly {
    readonly request: number;
    readonly reason: string;
  }[];
}

/** How many problems are kept for showing; older ones are dropped. */
const PROBLEMS_KEPT = 5;

export const initial: View = {
  connection: { state: "connecting" },
  agents: [],
  sessions: [],
  problems: [],
};

function update(
  view: View,
  id: string,
  change: (session: Session) => Session,
): View {
  return {
    ...view,
    sessions: view.sessions.map((session) =>
      session.id === id ? change(session) : session,
    ),
  };
}

function put(view: View, session: Session): View {
  const known = view.sessions.some((s) => s.id === session.id);
  return known
    ? update(view, session.id, () => session)
    : { ...view, sessions: [...view.sessions, session] };
}

/** The view after one more message from the daemon. */
export function apply(view: View, message: DaemonMessage): View {
  switch (message.type) {
    case "welcome":
      return {
        ...view,
        connection: {
          state: "connected",
          daemonVersion: message.daemonVersion,
        },
      };
    case "rejected":
      return {
        ...view,
        connection: {
          state: "failed",
          reason: `the daemon refused the connection: ${message.reason.type}`,
        },
      };
    case "state":
      return { ...view, agents: message.agents, sessions: message.sessions };
    case "sessionStarted":
    case "sessionChanged":
      return put(view, message.session);
    case "sessionEnded":
      return {
        ...view,
        sessions: view.sessions.filter((s) => s.id !== message.session),
      };
    case "snapshot":
      return update(view, message.session, (session) => ({
        ...session,
        snapshots: [...session.snapshots, message.snapshot],
      }));
    case "transcript":
      // A prompt starts a turn, whoever sent it.
      return message.entry.type === "prompt"
        ? update(view, message.session, (session) => ({
            ...session,
            busy: true,
          }))
        : view;
    case "turnEnded":
      return update(view, message.session, (session) => ({
        ...session,
        busy: false,
      }));
    case "failed":
      return {
        ...view,
        problems: [
          ...view.problems,
          { request: message.request, reason: message.reason },
        ].slice(-PROBLEMS_KEPT),
      };
    case "restored":
    case "history":
      return view;
  }
}
