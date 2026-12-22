// What an agent waits for the person to allow (decision 0069): shown above the composer until it is
// answered, one at a time, with the agent's own answers to choose from.

import { useEffect, useState } from "react";
import type { Ask, Session, Subagent } from "@senta/protocol";
import type { Client } from "./client.ts";
import { subagentLabel } from "./sessions.ts";

/** How long a new question ignores clicks, so a second click on the last one cannot answer it. */
const SETTLE_MS = 400;

export function Asks({
  client,
  session,
  subagent,
}: {
  client: Client;
  session: Session;
  /** With one, only what that sub-agent asks; otherwise everything the session waits for. */
  subagent: Subagent | undefined;
}) {
  const asks = session.asks.filter(
    (ask) => subagent === undefined || ask.subagent === subagent.id,
  );
  const first = asks[0];
  if (first === undefined) {
    return null;
  }
  return (
    <Question
      key={first.id}
      ask={first}
      who={whoAsks(first, session)}
      more={asks.length - 1}
      onAnswer={(option) => {
        client.send((request) => ({
          type: "answer",
          request,
          session: session.id,
          ask: first.id,
          option,
        }));
      }}
    />
  );
}

function whoAsks(ask: Ask, session: Session): string {
  const subagent = session.subagents.find((one) => one.id === ask.subagent);
  return subagent === undefined ? session.agent : subagentLabel(subagent);
}

function Question({
  ask,
  who,
  more,
  onAnswer,
}: {
  ask: Ask;
  who: string;
  more: number;
  onAnswer: (option: string | null) => void;
}) {
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => {
      setSettled(true);
    }, SETTLE_MS);
    return () => {
      clearTimeout(timer);
    };
  }, []);
  return (
    <section className="ask" aria-label="Waiting for your answer">
      <p className="ask-head">
        <span className="dot blocked" />
        <span>{who} asks for your permission</span>
        {more > 0 && (
          <span className="ask-note">and {more} more after this</span>
        )}
      </p>
      <pre className="ask-what">
        {ask.title ?? "Use a tool it did not name"}
      </pre>
      {ask.detail !== null && <div className="ask-detail">{ask.detail}</div>}
      {ask.outside.length > 0 && (
        <p className="ask-note">
          Outside this session&apos;s copy: {ask.outside.join(", ")}
        </p>
      )}
      <div className="ask-answers">
        {ask.options.map((option) => (
          <button
            key={option.id}
            className={
              option.allows && !option.lasting ? "compact solid" : "compact"
            }
            disabled={!settled}
            onClick={() => {
              onAnswer(option.id);
            }}
          >
            {option.name}
          </button>
        ))}
        {ask.options.every((option) => option.allows) && (
          <button
            className="compact"
            disabled={!settled}
            onClick={() => {
              onAnswer(null);
            }}
          >
            Don&apos;t allow
          </button>
        )}
      </div>
    </section>
  );
}
