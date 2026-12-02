// Compares what the smoke test measured with the app's budgets. Raising a budget needs approval.

export interface Measurement {
  startupMs: number;
  memoryMb: number;
}

export interface Budget {
  startupMs: number;
  memoryMb: number;
}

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
  return problems;
}
