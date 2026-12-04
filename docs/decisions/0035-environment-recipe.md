# 0035 The environment recipe

Status: accepted, 2026-12-04

## Context

Decision 0006 says one description of how to prepare and run a project lives in the user's repository and respects existing conventions. Decision 0025 limits support to Vite with React and Next.js, on pnpm. Finding 0029 showed that package managers on Windows are command-script shims, which only a shell can run. It also showed that development servers start reliably when Node runs them directly. Finding 0031 showed that a project may need more than one service.

## Decision

- **Most of the recipe is discovered.** The package manager comes from the project's declared package manager, or else its lockfile. The framework comes from its dependencies. For a recognised project, the tool needs no file at all.
- **A `senta.json` file in the project can replace what discovery found.** Its install step can be a command, or null for no install. It can name any number of services, each with a command, a folder, and the page that answers once the service is ready. Commands are lists of words, never a line for a shell. The file carries a version number, and fields the tool does not know are refused, so a misspelt field is reported rather than ignored. A project with only this file, and no recognised framework, is supported too.
- **JSON, not TOML.** It needs no new dependency, and it is familiar to the web developers this tool is for. A published schema for editor completion can follow.
- **Development servers run with Node directly,** not through a package manager's script. They then start the same way on every platform. Each listens on the port the tool chooses, which replaces a placeholder in the command.
- **Next.js runs with its telemetry turned off.** Many variations run at once, and each would otherwise send usage data. Turning it off also makes the helper Next.js starts while shutting down exit within half a second, instead of more than six seconds (0034).
- **Programs are found on the search path without a shell.** On Windows, the tool reads a command-script shim to find the program it runs, and runs that program instead. It uses Node for a JavaScript target. This sits in the platform module.
- **Unsupported projects get a plain answer.** A package manager other than pnpm is named in the error, with a pointer to the recipe file. So is a project the tool does not recognise.
- **The product's name is settled as senta,** which is why the file is named after it.

## Alternatives rejected

- **TOML.** It allows comments and reads well by hand, but it needs a parser dependency for a short file.
- **A key inside package.json.** It adds no new file, but it ties the recipe to Node projects and to one package manager's file.
- **Running the project's own scripts.** Respecting a project's development script is tempting, but scripts go through a shell and a package manager shim, and may pick their own port. The recipe file covers projects whose script does more than start the server.
- **Merging the recipe file's services into the discovered ones.** It is flexible, but it is harder to predict. Replacing them whole makes the file say exactly what runs.

## Revisit when

A third framework or another package manager is supported, a published schema is added, or projects regularly need something the recipe file cannot express, such as databases or containers.
