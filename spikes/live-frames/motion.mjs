// The pan-and-zoom path both modes follow, as a function of time. Shared so both are compared fairly.
export const FRAME = { width: 1280, height: 800, gap: 40 };
export const DURATION_MS = Number(process?.env?.SPIKE_SECONDS ?? 10) * 1000;

/** Scale oscillates between 0.3 and 0.9, and the canvas pans left and right, over a few seconds. */
export function transformAt(ms) {
  const t = ms / 1000;
  const scale = 0.6 + 0.3 * Math.sin(t * 1.3);
  const x = 60 + 500 * Math.sin(t * 0.7) - 400 * (scale - 0.3);
  const y = 80 + 60 * Math.cos(t * 0.9);
  return { x, y, scale };
}

export function frameBounds(index, { x, y, scale }) {
  return {
    x: Math.round(x + scale * index * (FRAME.width + FRAME.gap)),
    y: Math.round(y),
    width: Math.round(FRAME.width * scale),
    height: Math.round(FRAME.height * scale),
  };
}
