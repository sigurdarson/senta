// @ts-check
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import tseslint from "typescript-eslint";

export default defineConfig(
  // Generated from crates/protocol: its exact content is checked by a Rust test, and it is still type-checked.
  // Fixtures stand in for users' projects, not our code: the fixture check builds each with its own settings.
  globalIgnores([
    "**/target/",
    "**/dist/",
    "packages/protocol/src/generated.ts",
    "fixtures/",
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
    },
  },
);
