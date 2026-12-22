// What this page has asked the daemon about each session, so the same thing is never asked for twice
// and can be asked for early, before the person opens the session (decision 0066).

import type { ClientMessage, Session } from "@senta/protocol";

type Send = (make: (request: number) => ClientMessage) => number;

interface Range {
  readonly request: number;
  readonly from: string;
  readonly to: string;
}

export class Requests {
  readonly #send: Send;
  /** The request for each session's earlier turns. Entries that arrive live do not stand in for it. */
  readonly #history = new Map<string, number>();
  /** The last changes asked for in each session: the view keeps only one range for each. */
  readonly #changes = new Map<string, Range>();

  constructor(send: Send) {
    this.#send = send;
  }

  /** Asks for a session's earlier turns, once. */
  history(session: string): void {
    if (!this.#history.has(session)) {
      this.#history.set(
        session,
        this.#send((request) => ({ type: "history", request, session })),
      );
    }
  }

  /**
   * Asks for the changes between two snapshots, unless they were the last asked for: snapshots never
   * change, so neither does the answer. Returns the request that a refusal would carry.
   */
  changes(session: string, from: string, to: string): number {
    const last = this.#changes.get(session);
    if (last?.from === from && last.to === to) {
      return last.request;
    }
    const request = this.#send((request) => ({
      type: "changes",
      request,
      session,
      from,
      to,
    }));
    this.#changes.set(session, { request, from, to });
    return request;
  }

  /**
   * Whether an answer was overtaken: other changes were asked for since. The daemon works on several
   * at once, so an older answer can come last, and must not replace the newer one.
   */
  overtaken(session: string, request: number): boolean {
    return this.#changes.get(session)?.request !== request;
  }

  /** Asks for what opening a session shows first: its conversation, and all that it changed. */
  prepare(session: Session): void {
    this.history(session.id);
    const from = session.snapshots[0]?.id;
    const to = session.snapshots.at(-1)?.id;
    if (from !== undefined && to !== undefined) {
      this.changes(session.id, from, to);
    }
  }

  /** Forgets a request the daemon refused, so it can be asked for again. */
  refused(request: number): void {
    for (const [session, asked] of this.#history) {
      if (asked === request) {
        this.#history.delete(session);
      }
    }
    for (const [session, asked] of this.#changes) {
      if (asked.request === request) {
        this.#changes.delete(session);
      }
    }
  }
}
