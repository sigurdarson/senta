// "Pin exact versions. Use stable releases only." (AGENTS.md), as pure functions over version specs.

const EXACT_STABLE = /^\d+\.\d+\.\d+$/;

/** A version spec from a package.json: an exact stable version, or a link to another workspace. */
export function checkNpmSpec(name: string, spec: string): string | undefined {
  if (spec.startsWith("workspace:")) {
    return undefined;
  }
  if (spec.includes("-") && EXACT_STABLE.test(spec.split("-")[0] ?? "")) {
    return `${name} ${spec} is a pre-release. Use a stable release.`;
  }
  return EXACT_STABLE.test(spec)
    ? undefined
    : `${name} "${spec}" is not an exact version. Pin it, for example "1.2.3".`;
}

/** A `name@version` field such as packageManager. */
export function checkPinnedTool(
  field: string,
  value: string,
): string | undefined {
  const at = value.lastIndexOf("@");
  if (at <= 0) {
    return `${field} "${value}" must be name@version.`;
  }
  return checkNpmSpec(`${field} ${value.slice(0, at)}`, value.slice(at + 1));
}

/** A Cargo requirement as cargo metadata reports it. Path dependencies have no version to pin. */
export function checkCargoReq(
  name: string,
  req: string,
  isPath: boolean,
): string | undefined {
  if (isPath) {
    return undefined;
  }
  if (req.includes("-")) {
    return `${name} ${req} is a pre-release. Use a stable release.`;
  }
  return /^=\d+\.\d+\.\d+$/.test(req)
    ? undefined
    : `${name} "${req}" is not pinned. Write it as "=1.2.3".`;
}
