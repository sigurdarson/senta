# Security

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub: open the repository's Security tab and choose "Report a vulnerability". Include what you found, how to reproduce it, and what an attacker could do with it.

You will get an acknowledgement within a week. We will keep you informed while we work on a fix and credit you when it is disclosed, unless you prefer otherwise.

## Supported versions

The project has not had a release yet. Fixes are made on the main branch only.

## Scope

The tool runs other people's code and development servers on the user's machine, handles environment values that may contain secrets, and exposes a daemon that clients connect to. Problems in any of these areas are in scope, including:

- A client, web page, or other process reaching the daemon without being authorized.
- Environment values or other secrets appearing in logs, transcripts, snapshots, or anything that syncs.
- One variation reading or changing another variation's files, session, or data.
- Processes or files the tool created that survive after it says they are stopped.
