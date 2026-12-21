// The view of the canvas: the zooms, the width to lay out in, the fit, and the anchor kept where it
// stood on the screen across a new drawing, a fold, a zoom and a change of the width.

import assert from "node:assert/strict";
import { test } from "node:test";

import { anchorOf, fit, keep, layoutWidth, offered, scrolled, step, type View, wheelZoom, type Zoom, ZOOMS } from "../../src/tabs/graph/canvas/view.ts";
import { type Drawing, layout } from "../../src/tabs/graph/layout/layout.ts";
import { CARD_WIDTH_LEAST, MARGIN } from "../../src/tabs/graph/layout/sizes.ts";
import { type CardTree, shown, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { agentId, answerOf, drawnShape, fortyCards, type Shape } from "./trees.ts";

const forty = treeOf(answerOf(fortyCards()), []);
const all = (tree: CardTree) => shown(tree, new Set());
/** The top of a card on the screen in a view. */
const onScreen = (drawing: Drawing, view: View, id: string) => drawing.boxes.find((box) => box.id === id)!.y * view.zoom - view.top;

test("a zoom lays out at the width of the canvas divided by the zoom, never wider than the canvas", () => {
  assert.equal(layoutWidth(1440, 1), 1440);
  assert.equal(layoutWidth(1440, 0.5), 2880);
  assert.equal(layoutWidth(1000, 0.67), 1492);
  for (const width of [320, 777, 1024, 1440, 2560])
    for (const zoom of offered(width)) {
      const drawing = layout(forty, all(forty), layoutWidth(width, zoom));
      const right = Math.max(...drawing.boxes.map((box) => box.x + box.width));
      assert.ok(right * zoom <= width, `${width} at ${zoom}`);
    }
});

test("fit is the largest zoom offered at which the whole drawing stands in the canvas, else the least", () => {
  const at = (zoom: Zoom) => layout(forty, all(forty), layoutWidth(1440, zoom));
  const zooms = offered(1440);
  const fitted = fit(at, 2000, zooms);
  assert.equal(fitted, 0.67);
  assert.ok(at(fitted).height * fitted <= 2000);
  const larger = zooms.filter((zoom) => zoom > fitted);
  for (const zoom of larger) assert.ok(at(zoom).height * zoom > 2000, `${zoom} does not fit`);
  assert.equal(fit(at, 10, zooms), 0.5, "where no zoom fits, the least");
  assert.equal(fit(at, 100_000, zooms), 1.5, "where every zoom fits, the largest");
});

test("the steps of the zoom stop at both ends, and at 320 pixels no zoom above 1 is offered", () => {
  assert.deepEqual(offered(1440), [...ZOOMS]);
  assert.deepEqual(offered(320), [0.5, 0.67, 0.8, 1]);
  for (const zoom of offered(320)) assert.ok(layoutWidth(320, zoom) >= CARD_WIDTH_LEAST + 2 * MARGIN, `${zoom} holds a card`);
  assert.equal(step(1, true, offered(1440)), 1.25);
  assert.equal(step(1, false, offered(1440)), 0.8);
  assert.equal(step(1.5, true, offered(1440)), 1.5);
  assert.equal(step(0.5, false, offered(1440)), 0.5);
  assert.equal(step(1, true, offered(320)), 1);
  assert.equal(step(1.5, false, offered(320)), 1, "a zoom that the width lacks steps to the nearest below");
});

test("the wheel zooms the canvas only with Ctrl: away from the person in, toward them out, and stops at the ends", () => {
  for (const deltaY of [-120, -1, 0, 1, 120]) assert.equal(wheelZoom(false, deltaY, 1, offered(1440)), null, `no Ctrl, ${deltaY}: the wheel scrolls`);
  assert.equal(wheelZoom(true, -120, 1, offered(1440)), 1.25);
  assert.equal(wheelZoom(true, -0.5, 1, offered(1440)), 1.25, "a spread of a touchpad gives a small turn away");
  assert.equal(wheelZoom(true, 120, 1, offered(1440)), 0.8);
  assert.equal(wheelZoom(true, 0, 1, offered(1440)), 1, "a turn sideways keeps the zoom, and the browser's own zoom off");
  assert.equal(wheelZoom(true, -120, 1.5, offered(1440)), 1.5);
  assert.equal(wheelZoom(true, 120, 0.5, offered(1440)), 0.5);
  assert.equal(wheelZoom(true, -120, 1, offered(320)), 1, "no zoom above 1 at 320 pixels");
});

test("the anchor is the open card where it is drawn, else the first card whose top is in view", () => {
  const drawing = layout(forty, all(forty), 1440);
  const third = drawing.boxes.find((box) => box.y > 400)!;
  assert.equal(anchorOf(drawing, { zoom: 1, top: 0 }, 600, null), "r1", "the run card at the top");
  assert.equal(anchorOf(drawing, { zoom: 1, top: third.y }, 600, null), third.id);
  assert.equal(anchorOf(drawing, { zoom: 1, top: 0 }, 600, third.id), third.id, "the open card, out of view");
  assert.equal(anchorOf(drawing, { zoom: 1, top: third.y }, 600, "not-drawn"), third.id, "an open card not drawn is no anchor");
  assert.equal(anchorOf(drawing, { zoom: 1, top: drawing.height + 10 }, 600, null), null, "no card in view");
});

/** A live run of `shape` and the same run a moment later with one agent more under `parent`. */
function grown(shape: Shape, parent: number): [CardTree, CardTree] {
  const later: Shape = { agents: [...shape.agents, { parent, generations: 1, ended: false }], ended: false };
  return [treeOf(answerOf(shape), []), treeOf(answerOf(later), [])];
}

test("a live update keeps the top of the anchor where it was on the screen", () => {
  for (let seed = 1; seed <= 200; seed += 1) {
    const shape = drawnShape(seed, 30, 5);
    const [before, after] = grown(shape, seed % 3);
    const was = layout(before, all(before), 1024);
    const is = layout(after, all(after), 1024);
    const view: View = { zoom: 1, top: Math.min(was.height / 2, 900) };
    const anchor = anchorOf(was, view, 500, null);
    if (anchor === null) continue;
    const next = keep(view, was, is, anchor, 1);
    assert.equal(onScreen(is, next, anchor), onScreen(was, view, anchor), `seed ${seed}`);
  }
});

test("a fold above the anchor keeps the anchor where it was", () => {
  const drawn = all(forty);
  const was = layout(forty, drawn, 1440);
  const below = was.boxes.find((box) => box.id === agentId(30))!;
  const view: View = { zoom: 1, top: below.y - 100 };
  const anchor = anchorOf(was, view, 600, null)!;
  const folded = shown(forty, new Set([agentId(3)]));
  assert.ok(folded.includes(anchor), "the anchor stays drawn");
  const is = layout(forty, folded, 1440);
  const next = keep(view, was, is, anchor, 1);
  assert.equal(onScreen(is, next, anchor), onScreen(was, view, anchor));
});

test("a zoom and a change of the width keep the anchor where it was", () => {
  const was = layout(forty, all(forty), 1440);
  const view: View = { zoom: 1, top: 700 };
  const anchor = anchorOf(was, view, 600, null)!;
  let held = 0;
  for (const zoom of [0.5, 0.8, 1.5] as const) {
    const is = layout(forty, all(forty), layoutWidth(1440, zoom));
    const next = keep(view, was, is, anchor, zoom);
    assert.equal(next.zoom, zoom);
    // The scroll that keeps the anchor in place, which is none or more where the drawing above the
    // anchor is as tall as its place on the screen.
    const wanted = is.boxes.find((box) => box.id === anchor)!.y * zoom - onScreen(was, view, anchor);
    if (wanted >= 0) {
      assert.ok(Math.abs(onScreen(is, next, anchor) - onScreen(was, view, anchor)) < 1e-9, `${zoom}`);
      held += 1;
    } else assert.equal(next.top, 0, `${zoom}: a scroll is never less than none`);
  }
  assert.ok(held >= 2, "the anchor is held in place at most of the zooms, not only stopped at the top");
  const narrow = layout(forty, all(forty), 800);
  const next = keep(view, was, narrow, anchor, 1);
  assert.equal(onScreen(narrow, next, anchor), onScreen(was, view, anchor));
});

test("a drawing that lacks the anchor keeps the scroll, and a scroll is never less than none", () => {
  const was = layout(forty, all(forty), 1440);
  const folded = shown(forty, new Set([agentId(1)]));
  const is = layout(forty, folded, 1440);
  const hidden = forty.order.find((id) => !folded.includes(id))!;
  assert.deepEqual(keep({ zoom: 1, top: 333 }, was, is, hidden, 1), { zoom: 1, top: 333 });
  assert.deepEqual(keep({ zoom: 1, top: 333 }, was, is, null, 0.8), { zoom: 0.8, top: 333 });
  const last = was.boxes[was.boxes.length - 1]!;
  const view: View = { zoom: 1, top: last.y };
  assert.equal(keep(view, was, layout(forty, all(forty), 400), last.id, 1).top >= 0, true);
  assert.equal(keep({ zoom: 1, top: 0 }, was, layout(forty, all(forty), 1440), "r1", 0.5).top, 0);
});

test("a canvas that rounds its scroll moves the anchor by less than a pixel over any number of zooms", () => {
  let was = layout(forty, all(forty), 1440);
  let view: View = { zoom: 1, top: 1501 };
  const anchor = anchorOf(was, view, 600, null)!;
  const where = onScreen(was, view, anchor);
  for (let turn = 0; turn < 12; turn += 1)
    for (const zoom of [1.25, 1.5, 1.25, 1] as const) {
      const is = layout(forty, all(forty), layoutWidth(1440, zoom));
      const next = keep(view, was, is, anchor, zoom);
      const shows = Math.floor(next.top);
      assert.ok(Math.abs(onScreen(is, { zoom, top: shows }, anchor) - where) < 1, `turn ${turn} at ${zoom}`);
      // The event of the scroll says the rounded scroll once more.
      view = { zoom, top: scrolled(scrolled(next.top, shows), shows) };
      was = is;
    }
  assert.equal(scrolled(700.5, 640), 640, "a scroll of the person, or the end of the canvas, is what the canvas says");
});
