// Where the focus goes when the element that holds it leaves the page: to a named place near it, and
// never to the top of the page.

import { nextTick } from "vue";

/** The place for the focus of `element`: the header of its row in a table, or the heading of its
 * panel. */
function place(element: Element): HTMLElement | null {
  return element.closest("tr")?.querySelector<HTMLElement>('th[scope="row"]') ?? element.closest("section")?.querySelector<HTMLElement>("h2") ?? null;
}

/** Called before `element` leaves the page, and after the change that takes it away: where the focus is
 * in it, it goes to the first of `near` that stands once the page is drawn, or else to its place, unless
 * something took it by then. A row that leaves with it is no place, and the heading of its panel is. */
export function leaves(element: HTMLElement | null, ...near: (HTMLElement | null | undefined)[]): void {
  if (element === null || !element.contains(document.activeElement)) return;
  const places = [...near, place(element), element.closest("section")?.querySelector<HTMLElement>("h2") ?? null];
  void nextTick(() => {
    const to = places.find((one) => one?.isConnected);
    if (to == null || (document.activeElement !== null && document.activeElement !== document.body)) return;
    to.tabIndex = -1;
    to.focus();
  });
}

/** Called before `dialog` leaves the page: the focus goes back to what opened it, or to the heading of the
 * panel where that went meanwhile. */
export function back(opener: Element | null, dialog: HTMLElement | null): void {
  const heading = dialog?.closest("section")?.querySelector<HTMLElement>("h2") ?? null;
  void nextTick(() => {
    if (opener instanceof HTMLElement && opener.isConnected && opener !== document.body) return opener.focus();
    if (heading?.isConnected !== true) return;
    heading.tabIndex = -1;
    heading.focus();
  });
}
