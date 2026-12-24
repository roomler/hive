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
  const runs = await loadRuns(answering(made({ ended: "2026-03-02T09:30:00Z" })).api, ["p1"], 1, undefined, false);
  const html = await renderer.render(PICKER, { runs, zone: "UTC", whole: false, chosen: ["p1"] });
  assert.match(html, /<a href="\/ui\/graph\/r1\?project=p1"[^>]*>nightly-docs<\/a>/);
  assert.doesNotMatch(html, /More ended runs/);
});

test("more ended runs are offered where the API says that more ended", async () => {
  const runs = await loadRuns(answering(made({ next: "t2" })).api, null, 1, undefined, false);
  const html = await renderer.render(PICKER, { runs, zone: "UTC", whole: false, chosen: null });
  assert.match(html, /<a href="\/ui\/graph\/r1"[^>]*>nightly-docs<\/a>/);
  assert.match(html, /More ended runs/);
  assert.match(html, /More runs are live than this list holds/);
});

test("the empty runs that both lists left out are counted, with a button that shows them", async () => {
  const drawn = async (leftOut: number, whole = false): Promise<string> => {
    const runs = await loadRuns(answering(made({ leftOut })).api, null, 1, undefined, whole);
    return renderer.render(PICKER, { runs, zone: "UTC", whole: false, chosen: null });
  };
  const html = await drawn(140);
  assert.match(html, /280 runs in which nothing was asked are left out\./);
  assert.match(html, /<button type="button"[^>]*>Show them too<\/button>/);
  assert.doesNotMatch(await drawn(0), /nothing was asked/);
  assert.doesNotMatch(await drawn(140, true), /nothing was asked/, "the whole lists leave out none");
  assert.doesNotMatch(html, /shown too/);
  const all = await loadRuns(answering(made({ leftOut: 140 })).api, null, 1, undefined, true);
  assert.match(await renderer.render(PICKER, { runs: all, zone: "UTC", whole: true, chosen: null }), /<p class="more" role="status"[^>]*>The runs in which nothing was asked are shown too\.<\/p>/);
  // One alone, beside the button for more ended runs, and over lists with nothing but empty runs.
  const runs = await loadRuns(answering(made({ leftOut: 1, next: "t2" })).api, null, 1, undefined, false);
  const one = { ...runs, live: { ...runs.live, items: [], left_out: 0 }, ended: { ...runs.ended, items: [] }, empty: 1 };
  const alone = await renderer.render(PICKER, { runs: one, zone: "UTC", whole: false, chosen: null });
  assert.match(alone, /1 run in which nothing was asked is left out\./);
  assert.match(alone, /More ended runs/);
  assert.match(alone, /No run is live\./);
  assert.match(alone, /No ended run to show\./);
  const quiet = { ...runs, live: { ...runs.live, items: [], left_out: 1 }, ended: { ...runs.ended, items: [], left_out: 0 }, empty: 1, more: false };
  const lives = await renderer.render(PICKER, { runs: quiet, zone: "UTC", whole: false, chosen: null });
  assert.match(lives, /No live run to show\./);
  assert.match(lives, /No run has ended\./);
  assert.match(lives, /1 run in which nothing was asked is left out\./);
});

test("more ended runs are not offered once the list asks the most that the API gives", async () => {
  const runs = await loadRuns(answering(made({ next: "t2" })).api, null, 20, undefined, false);
  assert.equal(runs.more, false);
  const html = await renderer.render(PICKER, { runs, zone: "UTC", whole: false, chosen: null });
  assert.doesNotMatch(html, /More ended runs/);
});

test("a quiet run says when it went quiet and when it closes, in the zone of the installation", async () => {
  const quiet = { since: "2026-03-02T09:30:00Z", closes: "2026-03-02T10:30:00Z" };
  const runs = await loadRuns(answering(made({ quiet })).api, null, 1, undefined, false);
  const html = await renderer.render(PICKER, { runs, chosen: null, whole: false, zone: "Europe/Berlin" });
  assert.match(html, /quiet since 10:30, closes 11:30/);
});
