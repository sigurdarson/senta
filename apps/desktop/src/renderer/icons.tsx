// Stroke icons on a 24-pixel grid, drawn in the current text colour, at one of two sizes on the
// 8-point scale (decision 0056): 16, or 12 inside small rows.

/** The sizes an icon may have. */
export type IconSize = 12 | 16;

import type { ReactNode } from "react";

function Icon({
  size = 16,
  children,
}: {
  size?: IconSize | undefined;
  children: ReactNode;
}) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export function PlusIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M12 5v14M5 12h14" />
    </Icon>
  );
}

export function ChevronIcon({
  open,
  size,
}: {
  open: boolean;
  size?: IconSize | undefined;
}) {
  return (
    <Icon size={size}>
      <path d={open ? "M6 9l6 6 6-6" : "M9 6l6 6-6 6"} />
    </Icon>
  );
}

export function ThinkingIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 8v4l2.5 2" />
    </Icon>
  );
}

export function ToolIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M4 17l6-6-6-6" />
      <path d="M12 19h8" />
    </Icon>
  );
}

export function CheckIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M5 12.5l4.5 4.5L19 7.5" />
    </Icon>
  );
}

export function CrossIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M6 6l12 12M18 6L6 18" />
    </Icon>
  );
}

export function ArrowUpIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M12 19V5M6 11l6-6 6 6" />
    </Icon>
  );
}

export function StopIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <svg
      className="icon"
      width={size ?? 16}
      height={size ?? 16}
      viewBox="0 0 24 24"
      aria-hidden="true"
    >
      <rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor" />
    </svg>
  );
}

export function SidebarIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <rect x="3" y="4" width="18" height="16" rx="3" />
      <path d="M9 4v16" />
    </Icon>
  );
}

export function ComposeIcon({ size }: { size?: IconSize | undefined }) {
  return (
    <Icon size={size}>
      <path d="M12 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6" />
      <path d="M17.5 3.5a2.1 2.1 0 0 1 3 3L12 15l-4 1 1-4z" />
    </Icon>
  );
}
