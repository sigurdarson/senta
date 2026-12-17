// The problems the window shows as notices: one per distinct reason, so a failure that repeats does
// not pile up, and none the person has dismissed.

import type { View } from "./view.ts";

export interface Notice {
  readonly reason: string;
  /** Every request that failed for this reason, oldest first. */
  readonly requests: readonly number[];
}

/** The notices to show, the most recently repeated last. */
export function notices(
  problems: View["problems"],
  dismissed: ReadonlySet<number>,
): Notice[] {
  const byReason = new Map<string, number[]>();
  for (const problem of problems) {
    if (dismissed.has(problem.request)) {
      continue;
    }
    const requests = byReason.get(problem.reason) ?? [];
    byReason.delete(problem.reason);
    byReason.set(problem.reason, [...requests, problem.request]);
  }
  return [...byReason].map(([reason, requests]) => ({ reason, requests }));
}
