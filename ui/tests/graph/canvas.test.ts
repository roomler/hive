// The canvas as the server renders it from a run made in the test: the cards form a tree for a
// reader with one card in the order of the Tab key, each card stands at its box, the lines stand
// in one SVG that no reader hears, and only a card with children has a button to fold. What a key
// does is held in `keys.test.ts`; the scroll and the focus are the browser's, held by the flows.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { all } from "../../src/shell/live/marks.ts";
import { loadRun } from "../../src/tabs/graph/load.ts";
import { Renderer } from "../kit/render.ts";
import { answering, made } from "./answers.ts";

const VIEW = "/src/tabs/graph/parts/RunView.vue";
const CANVAS = "/src/tabs/graph/canvas/Canvas.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** The attributes of each card of a page, in its order, its classes among them. */
function cards(html: string): Record<string, string>[] {
  return [...html.matchAll(/<div class="([^"]*)" ([^>]*)>/g)]
    .filter((match) => match[1]!.split(" ").includes("card"))
    .map((match) => ({
      class: match[1]!,
      ...Object.fromEntries([...match[2]!.matchAll(/([\w-]+)="([^"]*)"/g)].map((pair) => [pair[1]!, pair[2]!])),
    }));
}

test("the cards form a tree for a reader, with one card in the order of the Tab key", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", null, [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.match(html, /<div class="canvas" role="tree" aria-label="Agents of the run"/);
  const drawn = cards(html);
  assert.deepEqual(
    drawn.map((card) => [card["data-card"], card.role, card["aria-level"], card["aria-setsize"], card["aria-posinset"], card.tabindex]),
    [
      ["r1", "treeitem", "1", "1", "1", "0"],
      ["a1", "treeitem", "2", "1", "1", "-1"],
      ["a2", "treeitem", "3", "1", "1", "-1"],
    ],
  );
  assert.deepEqual(
    drawn.map((card) => card["aria-label"]),
    ["Run nightly-docs, running", "#1 worker-a1, running", "#2 worker-a2, running"],
  );
});

test("each card stands at its box, and the open card is selected", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", "a2", [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: "a2" });
  const drawn = cards(html);
  assert.deepEqual(
    drawn.map((card) => card.style),
    ["left:16px;top:16px;width:992px;height:152px;", "left:40px;top:184px;width:264px;height:216px;", "left:64px;top:416px;width:264px;height:216px;"],
  );
  assert.deepEqual(
    drawn.map((card) => card["aria-selected"]),
    ["false", "false", "true"],
  );
  assert.match(html, /<div class="open card"[^>]*data-card="a2"/);
});

test("the lines stand in one SVG that no reader hears, and only a card with children folds", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", null, [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.equal([...html.matchAll(/<svg /g)].length, 1);
  assert.match(html, /<svg class="lines" width="1024" height="648" aria-hidden="true"/);
  assert.equal([...html.matchAll(/<polyline /g)].length, 2, "one line under the run and one under a1");
  assert.equal([...html.matchAll(/>Fold<\/button>/g)].length, 1, "a1 alone has a child");
  assert.deepEqual(
    cards(html).map((card) => card["aria-expanded"] ?? "none"),
    ["true", "true", "none"],
  );
  // The first line of a card leaves room for its button to fold, where it has one: the run card folds
  // never.
  assert.deepEqual(
    cards(html).map((card) => card.class!.split(" ").includes("foldable")),
    [false, true, false],
  );
});

test("the zooms are buttons, and the zoom of the drawing is said", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", null, [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.match(html, /<div class="zooms" role="group" aria-label="Zoom"/);
  assert.match(html, /<button type="button"[^>]*>Zoom out<\/button><span class="zoom" aria-live="polite"[^>]*>100 %<\/span><button type="button"[^>]*>Zoom in<\/button>/);
  // The run of 648 pixels stands whole in the canvas of 640 that the view lays out in before the
  // canvas says its size only at 0.8, so Fit is offered; at the zoom that fits, it is not.
  assert.match(html, /<button type="button" data-v-[^>]*>Fit<\/button>/, "Fit is offered: the run stands whole at 0.8 and less");
  const drawing = { width: 1024, height: 416, boxes: [], lines: [] };
  const canvas = await renderer.render(CANVAS, { drawing, cards: new Map(), zoom: 1, zooms: [0.5, 0.67, 0.8, 1], fitted: 1, focus: null, open: null, matched: new Set() });
  assert.match(canvas, /<button type="button" disabled[^>]*>Fit<\/button>/, "a drawing that fits at its zoom already");
});
