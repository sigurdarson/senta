// The git conventions from AGENTS.md, as pure functions so hooks and CI apply the same rules.

export const BRANCH_TYPES: readonly string[] = [
  "feat",
  "fix",
  "chore",
  "docs",
  "refactor",
  "test",
  "ci",
  "spike",
];

export const PROTECTED_BRANCHES: readonly string[] = ["main"];

const MAX_SUBJECT_LENGTH = 72;

const BRANCH_PATTERN = new RegExp(
  `^(?:${BRANCH_TYPES.join("|")})/[a-z0-9]+(?:-[a-z0-9]+)*$`,
);

// Subjects git writes itself, or that are squashed away before merge.
const GENERATED_SUBJECT = /^(?:Merge |Revert "|fixup! |squash! |amend! )/;

const TYPE_PREFIX = /^[a-z]+(?:\([^)]*\))?!?:/;

export function checkBranchName(name: string): string[] {
  if (PROTECTED_BRANCHES.includes(name)) {
    return [
      `"${name}" only changes through pull requests. Work on a branch named <type>/<purpose>.`,
    ];
  }
  if (BRANCH_PATTERN.test(name)) {
    return [];
  }
  return [
    `Branch "${name}" must be named <type>/<purpose>, lowercase words joined by hyphens. Types: ${BRANCH_TYPES.join(", ")}.`,
  ];
}

export function checkTitle(title: string): string[] {
  const problems: string[] = [];
  if (title.trim() === "") {
    return ["The title is empty."];
  }
  if (title !== title.trim()) {
    problems.push("The title has leading or trailing spaces.");
  }
  if (title.length > MAX_SUBJECT_LENGTH) {
    problems.push(
      `The title is ${String(title.length)} characters. The limit is ${String(MAX_SUBJECT_LENGTH)}.`,
    );
  }
  if (TYPE_PREFIX.test(title)) {
    problems.push(
      'The title starts with a type prefix such as "feat:". The branch name carries the type.',
    );
  } else if (!/^\p{Lu}/u.test(title)) {
    problems.push("The title must start with a capital letter.");
  }
  if (title.endsWith(".")) {
    problems.push("The title must not end with a period.");
  }
  return problems;
}

// Lines starting with the comment character are dropped, as git does with its default cleanup.
export function checkCommitMessage(
  message: string,
  commentChar = "#",
): string[] {
  const lines = message
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter((line) => !line.startsWith(commentChar));
  while (lines.length > 0 && lines[0]?.trim() === "") {
    lines.shift();
  }
  const subject = lines[0] ?? "";
  if (GENERATED_SUBJECT.test(subject)) {
    return [];
  }
  const problems = checkTitle(subject);
  if (lines.length > 1 && lines[1]?.trim() !== "") {
    problems.push("Leave a blank line between the subject and the body.");
  }
  return problems;
}

export interface PushedRef {
  localRef: string;
  localObject: string;
  remoteRef: string;
}

const BRANCH_REF_PREFIX = "refs/heads/";

// Parses what git passes to the pre-push hook on standard input and checks each pushed branch name.
export function checkPushedRefs(stdin: string): string[] {
  const problems: string[] = [];
  for (const ref of parsePushedRefs(stdin)) {
    const deleting = /^0+$/.test(ref.localObject);
    if (deleting || !ref.remoteRef.startsWith(BRANCH_REF_PREFIX)) {
      continue;
    }
    problems.push(
      ...checkBranchName(ref.remoteRef.slice(BRANCH_REF_PREFIX.length)),
    );
  }
  return problems;
}

function parsePushedRefs(stdin: string): PushedRef[] {
  const refs: PushedRef[] = [];
  for (const line of stdin.split(/\r?\n/)) {
    const [localRef, localObject, remoteRef] = line.trim().split(" ");
    if (
      localRef !== undefined &&
      localObject !== undefined &&
      remoteRef !== undefined
    ) {
      refs.push({ localRef, localObject, remoteRef });
    }
  }
  return refs;
}

const SPIKE_PREFIX = "spike/";

/** Spike code is thrown away (docs/decisions/0028), so a spike branch must never merge. */
export function checkMergeable(branch: string): string[] {
  return branch.startsWith(SPIKE_PREFIX)
    ? [
        `"${branch}" is a spike. Spike branches are never merged. Record the finding in docs/decisions from a docs/ branch.`,
      ]
    : [];
}
