# 0027 Local error reports

Status: accepted, 2026-12-02

## Context

Phase 0 asks for crash and error reporting. The project is local-first and open source, and AGENTS.md forbids writing a user's secrets anywhere. AGENTS.md also says the daemon owns all state and the interface holds none, while Electron's native crash dumps can only be written by Electron's own crash handler.

## Decision

- **Reports stay on the machine.** Nothing is uploaded, and no reporting service is involved.
- **Each process writes its own reports into one local folder.** The app chooses the folder in its data directory and passes it to the daemon. Electron's crash handler writes native crash dumps there. The app writes a report for uncaught errors in its main process and its page, and for any of its processes that dies, including the daemon. The daemon writes its own report when it panics. Reports are diagnostics, not product state, so this is a deliberate exception to the rule that the interface holds no durable state. Error reports still work when the daemon is down, which is often exactly when they matter.
- **Reports never contain secrets.** The daemon token is redacted from every report, and environment values are never included.
- **Reports are bounded.** Only the newest reports are kept, and older ones are removed at startup.
- **A smoke test fails if any error is reported during the run.** It runs with a temporary data folder that a small launcher removes after Electron has fully exited, because Chromium writes to its data folder while shutting down. Smoke tests no longer write into a user's real app data.

## Alternatives rejected

- **A hosted crash reporting service.** It would send data off the machine, against the local-first principle and the secrets rule.
- **The daemon writing every report.** The interface would send its errors to the daemon, which would then own all reports except native crash dumps. That is purer, but errors are lost exactly when the daemon is down or unreachable, and it needs a protocol message now.

## Revisit when

Users want to share a report with the project. That would be an explicit, reviewed action by the user, never automatic. Revisit also when sync arrives in Phase 8, to make sure reports never sync.
