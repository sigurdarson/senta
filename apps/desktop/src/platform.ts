// The desktop app's platform boundary. Nothing else in the app may assume an operating system.

/** The file name of an executable built by cargo, which adds ".exe" on Windows. */
export function executableName(name: string): string {
  return process.platform === "win32" ? `${name}.exe` : name;
}
