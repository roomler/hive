// The list of runs to pick from, drawn on the server from answers made in the test: each run a link
// to its address in the graph with the chosen projects, its state in words, and the button for more
// ended runs only where the API says that more ended.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { Renderer } from "../kit/render.ts";
import { answering, made } from "./answers.ts";
import { loadRuns } from "../../src/tabs/graph/load.ts";

const PICKER = "/src/tabs/graph/parts/Picker.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("each run is a link to its address in the graph, with the chosen projects", async () => {
  const runs = await loadRuns(answering(made({ ended: "2026-03-02T09:30:00Z" })).api, ["p1"], 1);
  const html = await renderer.render(PICKER, { runs, chosen: ["p1"] });
  assert.match(html, /<a href="\/ui\/graph\/r1\?project=p1"[^>]*>nightly-docs<\/a>/);
  assert.doesNotMatch(html, /More ended runs/);
});

test("more ended runs are offered where the API says that more ended", async () => {
  const runs = await loadRuns(answering(made({ next: "t2" })).api, null, 1);
  const html = await renderer.render(PICKER, { runs, chosen: null });
  assert.match(html, /<a href="\/ui\/graph\/r1"[^>]*>nightly-docs<\/a>/);
  assert.match(html, /More ended runs/);
  assert.match(html, /More runs are live than this list holds/);
});

test("more ended runs are not offered once the list asks the most that the API gives", async () => {
  const runs = await loadRuns(answering(made({ next: "t2" })).api, null, 20);
  assert.equal(runs.more, false);
  const html = await renderer.render(PICKER, { runs, chosen: null });
  assert.doesNotMatch(html, /More ended runs/);
});
