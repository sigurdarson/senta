// Captures a page at 1280x800. With a click target, also captures it again just after clicking.
// The target is a list separated by "|": "text:Archived" clicks the first button whose text contains
// "Archived"; anything else is a CSS selector. The first that matches is clicked.
// Usage: electron shot.mjs <url> <out.png> [click-target]
import { writeFileSync } from "node:fs";
import { app, BrowserWindow } from "electron";

const [url, out, click] = process.argv.slice(2).filter((a) => !a.startsWith("--") && a !== "shot.mjs" && !a.endsWith("shot.mjs"));
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 1280, height: 800, show: false, webPreferences: { offscreen: true } });
  try {
    await win.loadURL(url);
    await new Promise((r) => setTimeout(r, 1200));
    writeFileSync(out, (await win.webContents.capturePage()).toPNG());
    if (click) {
      const clicked = await win.webContents.executeJavaScript(
        `(() => {
          for (const target of ${JSON.stringify(click)}.split("|")) {
            const el = target.startsWith("text:")
              ? [...document.querySelectorAll("button")].find((b) => b.textContent.includes(target.slice(5)))
              : document.querySelector(target);
            if (el) { el.click(); return true; }
          }
          return false;
        })()`);
      await new Promise((r) => setTimeout(r, 600));
      writeFileSync(out.replace(/\.png$/, "-clicked.png"), (await win.webContents.capturePage()).toPNG());
      if (!clicked) console.error(`nothing matched ${click}`);
    }
  } catch (error) {
    console.error(error);
    app.exit(1);
  }
  app.exit(0);
});
