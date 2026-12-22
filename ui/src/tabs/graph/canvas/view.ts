// What part of the drawing the canvas shows, and how large: a pure function of the drawings, the
// size of the canvas and what the person did, which a test moves by hand.
//
// - **Zoom** is one of `ZOOMS`, set by the buttons of the canvas and by Ctrl and the wheel on the
//   canvas alone, which is also what a pinch of a touchpad gives: no key of the keyboard zooms, the
//   browser keeps its own zoom, and the page has no shortcut of a single key (B17). A zoom lays the
//   tree out again at the width of the canvas divided by the zoom, so that no zoom makes the
//   drawing wider than the canvas while a card fits: zooming out shows more cards in a row,
//   zooming in fewer.
// - **Fit** is the largest zoom offered at which the whole drawing stands in the canvas, or the
//   least zoom offered where none does.
// - **Pan** is the scroll of the canvas, down and up, by the wheel, the bar and the keys of the
//   tree, which bring the card in focus into view.
// - **The anchor** is the card under the person's eye: the open card where one is open and drawn,
//   else the first card whose top stands in the canvas. Across every new drawing, a live update,
//   a fold, a zoom or a change of the width of the canvas, the canvas scrolls so that the anchor's
//   top stays where it was on the screen. So nothing that the person reads jumps.

import type { Drawing } from "../layout/layout.ts";
import { CARD_WIDTH, MARGIN } from "../layout/sizes.ts";

/** The zooms of the canvas, the least first. */
export const ZOOMS = [0.5, 0.67, 0.8, 1, 1.25, 1.5] as const;

/** A zoom of the canvas. */
export type Zoom = (typeof ZOOMS)[number];

/** What the canvas shows. */
export interface View {
  zoom: Zoom;
  /** The scroll of the canvas from the top of the drawing, in pixels of the screen. */
  top: number;
}

/** The width to lay the tree out in, for a canvas of `width` pixels at `zoom`: a whole number of
 * pixels, so that the drawing scaled by the zoom is never wider than the canvas. */
export function layoutWidth(width: number, zoom: Zoom): number {
  return Math.floor(width / zoom);
}

/** The zooms that a canvas of `width` pixels offers: every zoom of 1 and less, and a zoom above 1
 * only where the width to lay out in at it still holds a card at its full width and the margins.
 * So at 320 pixels no zoom above 1 is offered, and nothing leaves the page. */
export function offered(width: number): Zoom[] {
  return ZOOMS.filter((zoom) => zoom <= 1 || layoutWidth(width, zoom) >= CARD_WIDTH + 2 * MARGIN);
}

/** The zoom at which the drawing stands whole in a canvas of `height` pixels: the largest of
 * `offered` at which the tree laid out for it, by `drawingAt`, is no taller than the canvas, else
 * the least of `offered`. */
export function fit(drawingAt: (zoom: Zoom) => Drawing, height: number, offered: readonly Zoom[]): Zoom {
  const fitting = offered.filter((zoom) => drawingAt(zoom).height * zoom <= height);
  return fitting.length > 0 ? fitting[fitting.length - 1]! : (offered[0] ?? 1);
}

/** The next zoom up, or down, from `zoom` among `offered`, or `zoom` at their end. A zoom that
 * `offered` lacks steps to the nearest one that it holds on that side. */
export function step(zoom: Zoom, up: boolean, offered: readonly Zoom[]): Zoom {
  const next = up ? offered.find((one) => one > zoom) : [...offered].reverse().find((one) => one < zoom);
  return next ?? zoom;
}

/** What a turn of the wheel on the canvas does to the zoom: `null` where Ctrl is not held, so that
 * the wheel scrolls the canvas; else the zoom that the canvas takes, which also keeps the browser's
 * own zoom off the canvas: a step up where the wheel turns away from the person (`deltaY` below
 * none), which a spread of a touchpad gives too, a step down where it turns toward them, and the
 * same zoom where it turns neither way or the step is at its end. */
export function wheelZoom(ctrl: boolean, deltaY: number, zoom: Zoom, offered: readonly Zoom[]): Zoom | null {
  if (!ctrl) return null;
  if (deltaY === 0) return zoom;
  return step(zoom, deltaY < 0, offered);
}

/** The card under the person's eye in a view of a drawing: the open card where it is drawn, else
 * the first card in the order of the tree whose top stands in a canvas of `height` pixels, else
 * `null`. */
export function anchorOf(drawing: Drawing, view: View, height: number, open: string | null): string | null {
  if (open !== null && drawing.boxes.some((box) => box.id === open)) return open;
  const seen = drawing.boxes.find((box) => {
    const top = box.y * view.zoom - view.top;
    return top >= 0 && top < height;
  });
  return seen?.id ?? null;
}

/** The view of a new drawing at `zoom` that keeps the top of the anchor where it stood on the
 * screen in the view of the old one. Where either drawing lacks the anchor, the view keeps its
 * scroll. A scroll is never less than none. */
export function keep(view: View, before: Drawing, after: Drawing, anchor: string | null, zoom: Zoom): View {
  const was = anchor === null ? undefined : before.boxes.find((box) => box.id === anchor);
  const is = anchor === null ? undefined : after.boxes.find((box) => box.id === anchor);
  if (was === undefined || is === undefined) return { zoom, top: view.top };
  const onScreen = was.y * view.zoom - view.top;
  return { zoom, top: Math.max(0, is.y * zoom - onScreen) };
}

/** The scroll to keep the next anchor by, where the canvas was asked to scroll to `asked` and says
 * `says`: what was asked, where the two are less than a pixel apart, since an engine may round a
 * scroll to a whole pixel, and a rounded scroll read back would move the anchor a little further
 * with each new drawing; else what the canvas says, where the person scrolled it or it ends before. */
export function scrolled(asked: number, says: number): number {
  return Math.abs(says - asked) < 1 ? asked : says;
}
