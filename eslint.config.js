// @ts-check
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import tseslint from "typescript-eslint";

const PLATFORM_MESSAGE =
  "Operating system and path format specifics belong in a platform.ts module (the platform boundary in AGENTS.md).";

const platformProperties = [
  ["process", "platform"],
  ["os", "platform"],
  ["os", "type"],
  ["os", "EOL"],
  ["path", "sep"],
  ["path", "delimiter"],
  ["path", "win32"],
  ["path", "posix"],
].map(([object, property]) => ({
  object,
  property,
  message: PLATFORM_MESSAGE,
}));

const platformImports = ["node:os", "os", "node:path", "path"].map((name) => ({
  name,
  importNames: name.endsWith("os")
    ? ["platform", "type", "release", "version", "machine", "EOL"]
    : ["sep", "delimiter", "win32", "posix"],
  message: PLATFORM_MESSAGE,
}));

export default defineConfig(
  // Generated from crates/protocol: its exact content is checked by a Rust test, and it is still type-checked.
  // Fixtures stand in for users' projects, not our code: the fixture check builds each with its own settings.
  // Spikes are throwaway code on branches that never merge (docs/decisions/0028).
  globalIgnores([
    "**/target/",
    "**/dist/",
    "packages/protocol/src/generated.ts",
    "fixtures/",
    "spikes/",
  ]),
  {
    linterOptions: {
      // Inline comments cannot switch rules off. A rule that is wrong is changed here, in review.
      noInlineConfig: true,
      reportUnusedInlineConfigs: "error",
    },
  },
  {
    files: ["**/*.{js,mjs,cjs,ts,mts,cts,tsx}"],
    extends: [
      js.configs.recommended,
      tseslint.configs.strictTypeChecked,
      tseslint.configs.stylisticTypeChecked,
    ],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
    rules: {
      "@typescript-eslint/ban-ts-comment": [
        "error",
        {
          "ts-check": false,
          "ts-expect-error": true,
          "ts-ignore": true,
          "ts-nocheck": true,
        },
      ],
      "@typescript-eslint/consistent-type-assertions": [
        "error",
        { assertionStyle: "never" },
      ],
      "@typescript-eslint/switch-exhaustiveness-check": "error",
      // The platform boundary (AGENTS.md): only platform.ts modules may know the operating system,
      // the path format, or the shell.
      "no-restricted-properties": ["error", ...platformProperties],
      "no-restricted-imports": ["error", { paths: platformImports }],
      "no-restricted-syntax": [
        "error",
        {
          selector: "Property[key.name='shell'][value.value=true]",
          message:
            "Spawning through a shell assumes which shell exists. Pass the command and its arguments directly.",
        },
      ],
    },
  },
  {
    files: ["apps/*/src/platform.ts", "packages/*/src/platform.ts"],
    rules: {
      "no-restricted-properties": "off",
      "no-restricted-imports": "off",
    },
  },
);
