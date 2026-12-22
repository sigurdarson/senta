// How long opening a session takes, as a person sees it: from the click on its row in the sidebar
// until its conversation and its changes are both drawn (decision 0065). Run in the page by the
// smoke test, so it must not use anything from outside itself.

export async function openFirstSession(): Promise<number> {
  const deadline = performance.now() + 10_000;
  const drawn = async <T>(find: () => T | null): Promise<T> => {
    for (;;) {
      const found = find();
      if (found !== null) {
        return found;
      }
      if (performance.now() > deadline) {
        throw new Error("the session was not drawn in time");
      }
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  };
  const row = await drawn(() =>
    document.querySelector<HTMLElement>(".side-row:not(.project)"),
  );
  const clicked = performance.now();
  row.click();
  await drawn(() => document.querySelector(".messages .turn-card"));
  await drawn(() => document.querySelector(".right .file-card"));
  return Math.round(performance.now() - clicked);
}
