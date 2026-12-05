// Runs sandboxed before the page loads. Exposes the bridge and nothing else.

import { contextBridge, ipcRenderer } from "electron";
import {
  BRIDGE_KEY,
  CHANNELS,
  type Bridge,
  type ConnectionStatus,
  type PageError,
} from "./bridge.ts";
import type { DaemonReady } from "@senta/protocol";

const bridge: Bridge = {
  daemon: async (): Promise<DaemonReady> => {
    const ready: unknown = await ipcRenderer.invoke(CHANNELS.daemon);
    if (
      typeof ready === "object" &&
      ready !== null &&
      "port" in ready &&
      "token" in ready &&
      typeof ready.port === "number" &&
      typeof ready.token === "string"
    ) {
      return { port: ready.port, token: ready.token };
    }
    throw new Error("the main process sent an invalid daemon connection");
  },
  reportStatus: (status: ConnectionStatus) => {
    ipcRenderer.send(CHANNELS.status, status);
  },
  reportError: (error: PageError) => {
    ipcRenderer.send(CHANNELS.error, error);
  },
  openPreview: (url: string) => {
    ipcRenderer.send(CHANNELS.preview, url);
  },
  openPullRequest: (url: string) => {
    ipcRenderer.send(CHANNELS.pullRequest, url);
  },
  chooseFolder: async (): Promise<string | undefined> => {
    const chosen: unknown = await ipcRenderer.invoke(CHANNELS.folder);
    return typeof chosen === "string" ? chosen : undefined;
  },
};

contextBridge.exposeInMainWorld(BRIDGE_KEY, bridge);
