// Entry point for the git hooks and, later, CI. Each command prints its problems and exits non-zero if there are any.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import {
  checkBranchName,
  checkMergeable,
  checkCommitMessage,
  checkPushedRefs,
  checkTitle,
} from "./conventions.ts";

function git(...args: string[]): string {
  return execFileSync("git", args, { encoding: "utf8" }).trim();
}

function gitOptional(...args: string[]): string | undefined {
  try {
    return git(...args);
  } catch {
    return undefined;
  }
}

function currentBranch(): string | undefined {
  // Empty when HEAD is detached, for example during a rebase. There is no branch to check then.
  const name = gitOptional("symbolic-ref", "--quiet", "--short", "HEAD");
  return name === "" ? undefined : name;
}

const USAGE =
  "Use one of the commands branch, commit-msg, mergeable, pre-push, or title.";

function run(command: string | undefined, arg: string | undefined): string[] {
  switch (command) {
    case "branch": {
      // CI passes the name, because it checks out a detached commit.
      const name = arg ?? currentBranch();
      return name === undefined ? [] : checkBranchName(name);
    }
    case "commit-msg": {
      if (arg === undefined) {
        return ["commit-msg needs the path of the message file."];
      }
      const commentChar = gitOptional("config", "core.commentChar") ?? "#";
      return checkCommitMessage(
        readFileSync(arg, "utf8"),
        commentChar === "auto" ? "#" : commentChar,
      );
    }
    case "pre-push":
      return checkPushedRefs(readFileSync(0, "utf8"));
    case "mergeable":
      return arg === undefined
        ? ["mergeable needs the branch name to check."]
        : checkMergeable(arg);
    case "title":
      return arg === undefined
        ? ["title needs the title to check."]
        : checkTitle(arg);
    case undefined:
      return [USAGE];
    default:
      return [`Unknown command "${command}". ${USAGE}`];
  }
}

const problems = run(process.argv[2], process.argv[3]);
for (const problem of problems) {
  console.error(`✖ ${problem}`);
}
if (problems.length > 0) {
  console.error("See the Git section of AGENTS.md.");
  process.exitCode = 1;
}
