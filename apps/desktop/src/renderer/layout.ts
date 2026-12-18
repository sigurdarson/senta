// How wide the side columns may be (decision 0062): dragged or stepped in whole 8-pixel steps, within
// limits that keep each column usable and leave the conversation room.

export const SIDEBAR = { initial: 272, min: 208, max: 480 } as const;
export const PANEL = { initial: 384, min: 320, max: 960 } as const;
/** The narrowest the centre column may become. */
export const CENTRE_MIN = 400;
/** The step every width moves by, on the 8-point scale. */
export const STEP = 8;

/**
 * A side column's width once moved to `wanted`: snapped to the scale, within its own limits, and
 * never so wide that the centre would be narrower than its minimum, given how wide the window is
 * and how much the other column takes.
 */
export function columnWidth(
  wanted: number,
  limits: { readonly min: number; readonly max: number },
  window: number,
  other: number,
): number {
  const room = window - other - CENTRE_MIN;
  const max = Math.max(limits.min, Math.min(limits.max, room));
  const snapped = Math.round(wanted / STEP) * STEP;
  return Math.min(max, Math.max(limits.min, snapped));
}

export interface Widths {
  sidebar: number;
  panel: number;
}

/**
 * Both side columns fitted to a window of the given width: the panel gives way first, then the
 * sidebar, and a hidden sidebar keeps its width for when it comes back.
 */
export function fitColumns(
  widths: Widths,
  window: number,
  sidebarShown: boolean,
): Widths {
  const panel = columnWidth(
    widths.panel,
    PANEL,
    window,
    sidebarShown ? widths.sidebar : 0,
  );
  return {
    sidebar: sidebarShown
      ? columnWidth(widths.sidebar, SIDEBAR, window, panel)
      : widths.sidebar,
    panel,
  };
}
