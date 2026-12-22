// Compares what the smoke test measured with the app's budgets. Raising a budget needs approval.

export interface Measurement {
  startupMs: number;
  memoryMb: number;
  /** From clicking a session until its conversation and changes are drawn. */
  openMs: number;
}

export type Budget = Measurement;

export function overBudget(measured: Measurement, budget: Budget): string[] {
  const problems: string[] = [];
  if (measured.startupMs > budget.startupMs) {
    problems.push(
      `startup took ${String(measured.startupMs)} ms, over the budget of ${String(budget.startupMs)} ms`,
    );
  }
  if (measured.memoryMb > budget.memoryMb) {
    problems.push(
      `the app used ${String(measured.memoryMb)} MB, over the budget of ${String(budget.memoryMb)} MB`,
    );
  }
  if (measured.openMs > budget.openMs) {
    problems.push(
      `opening a session took ${String(measured.openMs)} ms, over the budget of ${String(budget.openMs)} ms`,
    );
  }
  return problems;
}

/** The middle value. With an odd number of runs, one slow outlier cannot move it. */
export function median(values: readonly number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  if (sorted.length === 0) {
    return Number.NaN;
  }
  return sorted.length % 2 === 1
    ? (sorted[middle] ?? Number.NaN)
    : ((sorted[middle - 1] ?? Number.NaN) + (sorted[middle] ?? Number.NaN)) / 2;
}
