// The wait for the layout of the canvas, which a flow needs before it reads where a card stands or how
// wide it is.
//
// The page learns the width of its canvas from the browser, which says it with the first frame after
// the cards are drawn (`Canvas.vue`). Until then the cards are laid out for the width that
// `RunView.vue` starts with, 1024 pixels, whatever the window has. The browser says the width before
// it paints that frame, so a person never sees that layout, but a flow reads the document between two
// frames too, and a card is there to be read from the moment it is drawn.

import type { Tab } from "../../kit/ends/driver.ts";

/** Waits until the drawing is laid out at the width that the canvas has, divided by its zoom. */
export async function laidOut(tab: Tab): Promise<void> {
  await tab.waitFor(() => {
    const canvas = document.querySelector(".canvas");
    const layer = canvas?.querySelector<HTMLElement>(".layer");
    if (canvas == null || layer == null) return false;
    const zoom = Number(/^scale\((.+)\)$/.exec(layer.style.transform)?.[1]);
    return parseFloat(layer.style.width) === Math.floor(canvas.clientWidth / zoom);
  }, null);
}
