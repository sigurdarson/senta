// A handle on a column's edge that resizes it (decision 0062): dragged, or moved a step with the arrow
// keys when focused, and put back to its first width with a double click.

import { useRef } from "react";
import { STEP } from "./layout.ts";

export function Resizer({
  label,
  edge,
  width,
  limits,
  onResize,
}: {
  label: string;
  /** Which side of the window the column is on: dragging away from that side widens it. */
  edge: "left" | "right";
  /** The column's width, which is also how far the handle is from that side of the window. */
  width: number;
  limits: {
    readonly initial: number;
    readonly min: number;
    readonly max: number;
  };
  onResize: (wanted: number) => void;
}) {
  const start = useRef<{ x: number; width: number } | undefined>(undefined);
  const towards = edge === "left" ? 1 : -1;
  return (
    <div
      className="resizer"
      data-edge={edge}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={limits.min}
      aria-valuemax={limits.max}
      tabIndex={0}
      title="Drag to resize. Double-click to reset."
      style={edge === "left" ? { left: width } : { right: width }}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        start.current = { x: event.clientX, width };
      }}
      onPointerMove={(event) => {
        if (start.current !== undefined) {
          onResize(
            start.current.width + towards * (event.clientX - start.current.x),
          );
        }
      }}
      onLostPointerCapture={() => {
        start.current = undefined;
      }}
      onDoubleClick={() => {
        onResize(limits.initial);
      }}
      onKeyDown={(event) => {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          const right = event.key === "ArrowRight" ? 1 : -1;
          onResize(width + towards * right * STEP);
        }
      }}
    />
  );
}
