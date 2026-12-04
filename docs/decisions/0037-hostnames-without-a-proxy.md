# 0037 Variation hostnames without a proxy

Status: accepted, 2026-12-04. Changes how decision 0007 is carried out; its goal stands.

## Context

Decision 0007 gives each variation its own local hostname, so sessions, cookies, and rendering are isolated. It assumed a proxy in the daemon would route those hostnames to each variation's development server. Browsers built on Chromium, which include the desktop shell, send any name under `localhost` to this machine without asking a name server, and they keep cookies and storage apart by hostname. Both fixtures' development servers accepted requests addressed to a variation's hostname. Run end to end, the Vite fixture was ready on its variation's address in 0.4 seconds and the Next.js fixture in 2.2 seconds, and both stopped with nothing left behind.

## Decision

- **Each variation is reached at its own hostname under localhost, on the port its service listens on.** The daemon gives each service a free port on the loopback address, so only this machine can reach it.
- **There is no proxy for now.** The goal of 0007, isolated sessions, cookies, and storage per variation, is met by the hostname alone. That needs no new dependency and nothing extra running.
- **Readiness is checked by the variation's own hostname.** A service counts as ready once it answers its ready page with success when asked by that name. This also proves the service accepts the name. A caller can stop waiting early, for example when the service has exited.

## Alternatives rejected

- **A proxy now.** It would give each variation one stable address that survives restarts, and a place to change pages as they pass through. It would also add an HTTP library and its helpers, two of them still before version 1, plus routing and connection-upgrade code to maintain, for a goal the hostname already meets.
- **Plain ports on the loopback address.** Simplest, but cookies are kept apart by host, not port, so variations would share sessions. 0007 rejected this.

## Revisit when

Something needs a proxy:

- Stable addresses that survive a restart.
- Changing pages as they pass through, such as hands-on adjustment in Phase 6 may need.
- Guests in browsers that do not send localhost names to the local machine.
- A development server that refuses a variation's hostname.
