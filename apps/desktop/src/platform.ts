// The desktop app's platform boundary. Nothing else in the app may assume an operating system.

/** The name of the operating system, for messages and reports only. Never branch on it elsewhere. */
export function platformName(): string {
  return process.platform;
}

/** The file name of an executable built by cargo, which adds ".exe" on Windows. */
export function executableName(name: string): string {
  return process.platform === "win32" ? `${name}.exe` : name;
}

/** Values that differ by supported platform. */
export interface PerPlatform<T> {
  linux: T;
  darwin: T;
  win32: T;
}

/** The value for the platform this process runs on, or undefined on an unsupported platform. */
export function forThisPlatform<T>(values: PerPlatform<T>): T | undefined {
  const platform = process.platform;
  if (platform === "linux" || platform === "darwin" || platform === "win32") {
    return values[platform];
  }
  return undefined;
}
