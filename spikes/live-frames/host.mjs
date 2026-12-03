// The host page. In iframe mode it holds the three frames and animates one CSS transform.
const params = new URLSearchParams(location.search);
const mode = params.get("mode");
const ports = (params.get("ports") ?? "").split(",").filter(Boolean);
const duration = Number(params.get("ms"));
const FRAME = { width: 1280, height: 800, gap: 40 };
const canvas = document.getElementById("canvas");

function transformAt(ms) {
  const t = ms / 1000;
  const scale = 0.6 + 0.3 * Math.sin(t * 1.3);
  return { x: 60 + 500 * Math.sin(t * 0.7) - 400 * (scale - 0.3), y: 80 + 60 * Math.cos(t * 0.9), scale };
}

if (mode === "iframes") {
  ports.forEach((port, index) => {
    const frame = document.createElement("iframe");
    frame.src = `http://127.0.0.1:${port}/`;
    frame.style.left = `${index * (FRAME.width + FRAME.gap)}px`;
    canvas.append(frame);
  });
}

// Started and stopped by the main process. Moves the canvas along the shared path every drawn frame.
let moving = false;
window.startMotion = () => {
  moving = true;
  let start;
  const tick = (now) => {
    if (!moving) return;
    start ??= now;
    if (mode === "iframes") {
      const { x, y, scale } = transformAt(now - start);
      canvas.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  return true;
};
window.stopMotion = () => { moving = false; return true; };
