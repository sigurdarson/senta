// What the page shows, made from the daemon's messages alone. The page holds no state of its own
// (decision 0001): everything here can be rebuilt by connecting again.

import type {
  DaemonMessage,
  FileChange,
  TerminalInfo,
  Session,
  TranscriptEntry,
  TurnOutcome,
} from "@senta/protocol";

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
  /**
   * Each session's transcript as far as it is known, by place. A place is empty until its entry
   * arrives, live or with the history.
   */
  readonly transcripts: Readonly<
    Record<string, readonly (TranscriptEntry | undefined)[]>
  >;
  /** How each session's latest turn ended. */
  readonly outcomes: Readonly<Record<string, TurnOutcome>>;
  /** Every open terminal, and its session. */
  readonly terminals: readonly TerminalInfo[];
  /** The changes this page last asked for, per session, and between which snapshots. */
  readonly changes: Readonly<
    Record<
      string,
      {
        readonly from: string;
        readonly to: string;
        readonly files: readonly FileChange[];
      }
    >
  >;
}

/** How many problems are kept for showing; older ones are dropped. */
const PROBLEMS_KEPT = 5;

export const initial: View = {
  connection: { state: "connecting" },
  agents: [],
  sessions: [],
  problems: [],
  transcripts: {},
  outcomes: {},
  changes: {},
  terminals: [],
};

/** The view with entries placed in a session's transcript, keeping any already there. */
function place(
  view: View,
  session: string,
  entries: readonly (readonly [number, TranscriptEntry])[],
): View {
  const known = [...(view.transcripts[session] ?? [])];
  for (const [index, entry] of entries) {
    known[index] ??= entry;
  }
  return { ...view, transcripts: { ...view.transcripts, [session]: known } };
}

function without<T>(
  record: Readonly<Record<string, T>>,
  key: string,
): Record<string, T> {
  return Object.fromEntries(
    Object.entries(record).filter(([name]) => name !== key),
  );
}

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
      return {
        ...view,
        agents: message.agents,
        sessions: message.sessions,
        terminals: message.terminals,
      };
    case "terminalOpened":
      return view.terminals.some((t) => t.id === message.terminal.id)
        ? view
        : { ...view, terminals: [...view.terminals, message.terminal] };
    case "terminalClosed":
      return {
        ...view,
        terminals: view.terminals.filter((t) => t.id !== message.terminal),
      };
    // Output goes straight to the terminal that shows it, not into the view.
    case "terminalOutput":
    case "terminalAttached":
      return view;
    case "sessionStarted":
    case "sessionChanged":
      return put(view, message.session);
    case "sessionEnded":
      return {
        ...view,
        sessions: view.sessions.filter((s) => s.id !== message.session),
        transcripts: without(view.transcripts, message.session),
        outcomes: without(view.outcomes, message.session),
        changes: without(view.changes, message.session),
      };
    case "snapshot":
      return update(view, message.session, (session) => ({
        ...session,
        snapshots: [...session.snapshots, message.snapshot],
      }));
    case "transcript": {
      const placed = place(view, message.session, [
        [message.index, message.entry],
      ]);
      // A prompt starts a turn, whoever sent it.
      return message.entry.type === "prompt"
        ? update(placed, message.session, (session) => ({
            ...session,
            busy: true,
          }))
        : placed;
    }
    case "history":
      return place(
        view,
        message.session,
        message.entries.map((entry, index) => [index, entry] as const),
      );
    case "turnEnded":
      return update(
        {
          ...view,
          outcomes: { ...view.outcomes, [message.session]: message.outcome },
        },
        message.session,
        (session) => ({ ...session, busy: false }),
      );
    case "failed":
      return {
        ...view,
        problems: [
          ...view.problems,
          { request: message.request, reason: message.reason },
        ].slice(-PROBLEMS_KEPT),
      };
    case "changes":
      return {
        ...view,
        changes: {
          ...view.changes,
          [message.session]: {
            from: message.from,
            to: message.to,
            files: message.files,
          },
        },
      };
    case "restored":
      return view;
  }
}
