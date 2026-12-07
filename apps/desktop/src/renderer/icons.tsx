// Stroke icons on a 24-pixel grid, drawn in the current text colour.

import type { ReactNode } from "react";

function Icon({
  size = 15,
  children,
}: {
  size?: number | undefined;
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

export function BranchIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <circle cx="6" cy="5" r="2" />
      <circle cx="6" cy="19" r="2" />
      <circle cx="18" cy="7" r="2" />
      <path d="M6 7v10" />
      <path d="M18 9c0 5-12 3-12 8" />
    </Icon>
  );
}

export function PlusIcon({ size }: { size?: number | undefined }) {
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
  size?: number | undefined;
}) {
  return (
    <Icon size={size}>
      <path d={open ? "M6 9l6 6 6-6" : "M9 6l6 6-6 6"} />
    </Icon>
  );
}

export function ThinkingIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 8v4l2.5 2" />
    </Icon>
  );
}

export function ToolIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <path d="M4 17l6-6-6-6" />
      <path d="M12 19h8" />
    </Icon>
  );
}

export function CheckIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <path d="M5 12.5l4.5 4.5L19 7.5" />
    </Icon>
  );
}

export function CrossIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <path d="M6 6l12 12M18 6L6 18" />
    </Icon>
  );
}

export function ArrowUpIcon({ size }: { size?: number | undefined }) {
  return (
    <Icon size={size}>
      <path d="M12 19V5M6 11l6-6 6 6" />
    </Icon>
  );
}

export function StopIcon({ size }: { size?: number | undefined }) {
  return (
    <svg
      className="icon"
      width={size ?? 15}
      height={size ?? 15}
      viewBox="0 0 24 24"
      aria-hidden="true"
    >
      <rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor" />
    </svg>
  );
}
