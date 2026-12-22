// How long opening a session takes, as a person sees it: from the click on its row in the sidebar
// until its conversation and its changes are both in the page and laid out (decision 0065). Run in
// the page by the smoke test, so it must not use anything from outside itself.

/** Milliseconds from the click until each part is in the page. A session is open once both are. */
export interface Opening {
  conversation: number;
  changes: number;
}

export function isOpening(value: unknown): value is Opening {
  return (
    typeof value === "object" &&
    value !== null &&
    "conversation" in value &&
    "changes" in value &&
    typeof value.conversation === "number" &&
    typeof value.changes === "number"
  );
}

export async function openFirstSession(): Promise<Opening> {
  // Told of changes to the page as they are made. Waiting for frames instead would time Chromium's
  // throttling: the smoke test's window is hidden, which can mean one frame a second.
  const placed = (selector: string): Promise<HTMLElement> =>
    new Promise((resolve, reject) => {
      const look = (): boolean => {
        const found = document.querySelector<HTMLElement>(selector);
        // Asking for its size makes the browser lay the page out now, so that is timed too.
        if (found === null || found.getBoundingClientRect().height === 0) {
          return false;
        }
        observer.disconnect();
        clearTimeout(timeout);
        resolve(found);
        return true;
      };
      const observer = new MutationObserver(look);
      const timeout = setTimeout(() => {
        observer.disconnect();
        reject(new Error(`${selector} was not drawn in time`));
      }, 10_000);
      if (!look()) {
        observer.observe(document, { childList: true, subtree: true });
      }
    });
  const row = await placed(".side-row:not(.project)");
  const clicked = performance.now();
  row.click();
  const since = (): number => Math.round(performance.now() - clicked);
  const [conversation, changes] = await Promise.all([
    placed(".messages .turn-card").then(since),
    placed(".right .file-card").then(since),
  ]);
  return { conversation, changes };
}
