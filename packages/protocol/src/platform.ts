// The platform boundary for this package's tests. Nothing else here may know the operating system.

/**
 * Asks a process to stop, the way the operating system does at logout or shutdown: SIGTERM on macOS
 * and Linux. Node cannot send Windows' polite requests to another process, so there it is killed
 * outright. Returns whether it was asked rather than killed.
 */
export function askToTerminate(pid: number): boolean {
  if (process.platform === "win32") {
    process.kill(pid);
    return false;
  }
  process.kill(pid, "SIGTERM");
  return true;
}
