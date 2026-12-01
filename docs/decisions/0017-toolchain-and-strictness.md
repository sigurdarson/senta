# 0017 Toolchain and strictness settings

Status: accepted, 2026-12-01

## Context

AGENTS.md requires strict type checking everywhere, no escape hatches, no unsafe code in the daemon, warnings that fail the build, exact version pins, and stable releases only. Every dependency needs a written reason. This record gives those reasons for the Phase 0 toolchain.

## Decision

Toolchains are pinned exactly in the repository, so every machine and CI runner uses the same versions without manual setup:

- **Rust** is pinned through the toolchain file, which rustup reads and installs automatically.
- **Node.js** is pinned through `devEngines.runtime`. pnpm downloads that exact version and runs all scripts with it, whatever Node is installed on the machine.
- **pnpm** is pinned through `packageManager`. pnpm switches to that version on its own. It is used for workspaces and for its strict `node_modules` layout, which stops a package from importing anything it does not declare. Its default one-day minimum release age and its build-script approval stay on.

Development dependencies:

- **TypeScript** is the type checker.
- **ESLint**, **@eslint/js**, and **typescript-eslint** do type-aware linting. typescript-eslint's strict type-checked rules are what actually block the type system's escape hatches: `any`, unsafe use of `any`, non-null assertions, and TypeScript suppression comments. We go further:
  - Type assertions are banned outright.
  - Switches must be exhaustive.
  - Inline comments cannot turn off lint rules at all. A wrong rule is changed in the shared configuration, where it is reviewed.
- **Prettier** formats the TypeScript, JSON, YAML, and Markdown. It needs no lint plugin, because the lint configurations above contain no formatting rules.
- **@types/node** provides type definitions for code that runs on Node.

TypeScript settings:

- The compiler runs in strict mode, with the additional checks for index access, optional properties, overrides, unused code, and unreachable code turned on.
- Only syntax that Node can strip is allowed, so TypeScript runs on Node directly, without a build step, wherever that is enough.

Rust settings:

- Unsafe code is forbidden.
- All warnings are errors.
- The full Clippy default set and the pedantic set are errors.
- Unwrap, expect, panic, todo, unimplemented, and debug macros are errors outside tests.

## Alternatives rejected

- **TypeScript 7, the native compiler.** It is the current stable release and much faster. But the stable typescript-eslint supports only TypeScript below 6.1, and supports the native compiler only through a 7.1 pre-release. Running two compilers would let the type checker and the linter disagree. We use TypeScript 6.0.
- **Biome instead of ESLint and Prettier.** Fewer packages, but it checks types less thoroughly. It cannot enforce the no-escape-hatch rule to the same degree.
- **A TypeScript lint configuration file.** ESLint can load one only through an extra package or an experimental flag. The configuration stays in JavaScript and is type-checked by the compiler instead.
- **npm or bun.** npm's flat `node_modules` allows undeclared imports. bun's workspace and lockfile behavior is less proven for a project that pins and audits strictly.
- **Node version managers (nvm, fnm, volta).** Each machine would need one more tool installed and configured. pnpm already handles the runtime.

## Revisit when

- typescript-eslint supports a stable native TypeScript compiler. Moving then should cut type-check time substantially, and the improvement should be measured.
- A strict typescript-eslint rule proves wrong for this codebase. Its configurations are not stable under semver, which is one more reason versions are pinned exactly and updated on purpose.
