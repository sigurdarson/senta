// A terminal in a session's copy, drawn with xterm.js. The daemon owns the terminal; this only
// shows it and passes on what is typed and the size it has (decision 0052).

import { useEffect, useRef } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import type { Client } from "./client.ts";

export function TerminalView({
  client,
  terminal,
}: {
  client: Client;
  terminal: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = host.current;
    if (element === null) {
      return;
    }
    const xterm = new Terminal({
      cursorBlink: true,
      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fontSize: 13,
      theme: { background: "#121212", foreground: "#e6e6e6" },
    });
    const fit = new FitAddon();
    xterm.loadAddon(fit);
    xterm.open(element);
    const resize = (): void => {
      fit.fit();
      client.send(() => ({
        type: "resizeTerminal",
        terminal,
        cols: xterm.cols,
        rows: xterm.rows,
      }));
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    const typed = xterm.onData((data) => {
      client.send(() => ({ type: "terminalInput", terminal, data }));
    });
    const detach = client.attachTerminal(terminal, (data) => {
      xterm.write(data);
    });
    xterm.focus();
    return () => {
      detach();
      typed.dispose();
      observer.disconnect();
      xterm.dispose();
    };
  }, [client, terminal]);
  return <div className="terminal" ref={host} />;
}
