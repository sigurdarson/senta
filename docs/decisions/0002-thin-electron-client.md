# 0002 The interface is a thin Electron client

Status: accepted, 2026-12-01

## Context

The product displays other people's running web applications as frames that are moved, scaled, and compared side by side. Rendering must be identical on macOS, Windows, and Linux, or a person cannot trust what they compare.

## Decision

The interface is an Electron shell with a TypeScript and React interface. It is a client of the daemon and holds no durable state of its own.

## Alternatives rejected

- A shell on the system webview (for example Tauri). Smaller, but each platform renders with a different engine, so the same variation could look different on two machines.
- Native interfaces per platform. Three implementations of the same product, and embedded web content would still need a browser engine.
- A browser tab only. Kept as a secondary client for guests (see 0005), but it cannot manage local windows, menus, or deep integration with the machine.

## Revisit when

A system-webview approach can guarantee one consistent engine on all platforms, or Electron's memory cost breaks the performance budget in a way that cannot be fixed inside it.
