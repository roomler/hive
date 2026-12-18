// One run as one load gave it, drawn on the server from answers made in the test: a run outside the
// chosen projects is not drawn and is offered with every project, a kind of card that did not load
// is named, and the open card says what it loaded.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { all } from "../../src/shell/live/marks.ts";
import type { CardKind } from "../../src/tabs/graph/kinds.ts";
import { loadRun } from "../../src/tabs/graph/load.ts";
import { Renderer } from "../kit/render.ts";
import { answering, made } from "./answers.ts";

const VIEW = "/src/tabs/graph/parts/RunView.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("a run outside the chosen projects is offered with every project, and not drawn", async () => {
  const loaded = await loadRun(answering(made({ narrowed: ["p2"] })).api, "r1", null, [], ["p2"], null, all(), () => 0);
  const html = await renderer.render(VIEW, { loaded, card: null });
  assert.match(html, /The run nightly-docs lies outside the chosen projects, and is not drawn\./);
  assert.match(html, /<a href="\/ui\/graph\/r1">Show it with every project<\/a>/);
  assert.doesNotMatch(html, /worker-a1/);
});

test("a kind of card that did not load is named, and the agents are drawn", async () => {
  const kinds: CardKind[] = [{ name: "plan", load: async () => Promise.reject(new Error("no plans")), component: {} }];
  const loaded = await loadRun(answering(made()).api, "r1", null, kinds, null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { loaded, card: null });
  assert.match(html, /The cards of plan did not load\./);
  assert.match(html, /worker-a1/);
  assert.doesNotMatch(html, /Show it with every project/);
});

test("the open card says what it loaded", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", "a2", [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { loaded, card: "a2" });
  assert.match(html, /<h3>worker-a2<\/h3>[\s\S]*It called no tool\.[\s\S]*What this agent was given is not recorded/);
  assert.match(html, /aria-pressed="true"[^>]*>2 worker-a2</);
});
