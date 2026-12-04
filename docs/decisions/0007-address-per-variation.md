# 0007 Each variation gets its own address

Status: accepted, 2026-12-01. The proxy is replaced for now by hostnames alone; see 0037.

## Context

Several variations of the same application run at once. Browsers share cookies, storage, and service workers by origin, so variations served from the same host can corrupt each other's sessions and render each other's cached state.

## Decision

Each variation is reachable at a distinct local hostname, served through the daemon's local proxy, so sessions, cookies, and rendering are isolated.

## Alternatives rejected

- Distinct ports on localhost. Cookies are scoped by host, not port, so isolation is incomplete, and port numbers leak into the interface.
- Separate browser profiles per variation. Heavier, and does not help guests in a browser client.

## Revisit when

Local hostname resolution proves unreliable on a supported platform in a way the proxy cannot work around.
