// A terminal in a session's copy, drawn with xterm.js. The daemon owns the terminal; this only
// shows it and passes on what is typed and the size it has (decision 0052).

import { useEffect, useRef } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import type { Client } from "./client.ts";

/**
 * A colour token from the stylesheet as plain sRGB, which xterm.js can read: the browser resolves
 * the token, mixes included, and a one-pixel drawing turns it into numbers.
 */
function token(name: string): string {
  const probe = document.createElement("canvas");
  probe.width = 1;
  probe.height = 1;
  const context = probe.getContext("2d");
  const value = getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
  if (context === null || value === "") {
    return "";
  }
  context.fillStyle = value;
  context.fillRect(0, 0, 1, 1);
  const [red = 0, green = 0, blue = 0] = context.getImageData(0, 0, 1, 1).data;
  return `rgb(${String(red)}, ${String(green)}, ${String(blue)})`;
}

/** The terminal's colours, from the stylesheet's tokens for the theme in use (decision 0057). */
function theme(): {
  background: string;
  foreground: string;
  cursor: string;
  selectionBackground: string;
} {
  return {
    background: token("--paper"),
    foreground: token("--ink"),
    cursor: token("--ink"),
    selectionBackground: token("--selected"),
  };
}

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
      theme: theme(),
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
    // Follows the system between light and dark while it is open.
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const recolour = (): void => {
      xterm.options.theme = theme();
    };
    scheme.addEventListener("change", recolour);
    return () => {
      scheme.removeEventListener("change", recolour);
      detach();
      typed.dispose();
      observer.disconnect();
      xterm.dispose();
    };
  }, [client, terminal]);
  return <div className="terminal" ref={host} />;
}
