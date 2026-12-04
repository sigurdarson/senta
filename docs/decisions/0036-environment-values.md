# 0036 Environment values in a copy

Status: accepted, 2026-12-04

## Context

Projects keep values such as API keys and passwords in local environment files that are not in the repository, so a fresh copy lacks them and its development server may not start. AGENTS.md says a user's environment values never reach logs, transcripts, snapshots, or anything that syncs. In a copy, agents edit and commit files, so a secret that git does not ignore can end up in a commit.

## Decision

- **Local environment files are copied as files, byte for byte.** Their contents are never read into the tool, so no value can appear in a log, an error message, or a record. What was copied is reported by file name only.
- **A file is copied only if git ignores it in the copy.** If any file would not be ignored, nothing is copied, and the person is told which file to add to the ignore rules. Its contents are never shown. Nothing working in the copy, person or agent, can then commit those values by accident.
- **Copied files are readable by their owner only** on macOS and Linux. On Windows, they sit in the user's own app-data folder, which is already private to that user.
- **Files the repository tracks are left alone,** because they are already in the copy.
- **A committed example becomes the local file** when the project has no local file of its own, so a project like the fixtures starts with its placeholder values.

## Not covered yet

- **Output from development servers.** It can print environment values, and must be redacted before it is shown or stored as part of a transcript in Phase 3.
- **Sharing values with teammates.** That is Phase 8's "safe sharing of environment values".

## Alternatives rejected

- **Reading values and passing them to processes as environment variables.** The tool would then hold the values in memory and in its records, where they could leak. Projects also already read their own files.
- **Copying every environment file regardless of ignore rules.** Simpler, but a single missing ignore rule would put secrets one commit away from a public repository.
- **A symbolic link to the original file.** Edits in a copy would change the original, and links behave differently on Windows, against the platform boundary.

## Revisit when

A project needs environment values from somewhere other than files, such as a secrets manager, or teammates need to share them.
