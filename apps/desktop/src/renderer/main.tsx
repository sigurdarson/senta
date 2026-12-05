// The page. It connects to the daemon exactly as a browser client will, and shows what it runs.

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import type { Bridge, ConnectionStatus } from "../bridge.ts";
import { App } from "./App.tsx";
import { Client } from "./client.ts";

// The preload script exposes the bridge under this name. See bridge.ts.
declare global {
  interface Window {
    readonly senta: Bridge;
  }
}

// Uncaught errors on the page go to the local error reports.
window.addEventListener("error", (event) => {
  const error: unknown = event.error;
  window.senta.reportError({
    message: event.message,
    ...(error instanceof Error && error.stack !== undefined
      ? { stack: error.stack }
      : {}),
  });
});
window.addEventListener("unhandledrejection", (event) => {
  const reason: unknown = event.reason;
  window.senta.reportError(
    reason instanceof Error
      ? {
          message: reason.message,
          ...(reason.stack === undefined ? {} : { stack: reason.stack }),
        }
      : { message: String(reason) },
  );
});

// With the title bar hidden, the sidebar makes room for the window's buttons (see platform.ts).
if (new URLSearchParams(location.search).get("frame") === "inset") {
  document.documentElement.dataset["frame"] = "inset";
}

const api = window.senta;
const client = new Client();
const root = document.getElementById("root");
if (root === null) {
  throw new Error("the page has no root element");
}
createRoot(root).render(
  <StrictMode>
    <App client={client} api={api} />
  </StrictMode>,
);
void client
  .connect(api)
  .catch((error: unknown): ConnectionStatus => ({
    state: "failed",
    reason: String(error),
  }))
  .then((status) => {
    api.reportStatus(status);
  });
