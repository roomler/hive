// The project filter: a parent stands for its subtree, a choice holds each project once and none
// below another, an id that the tree does not hold is left out, which is said, and an opening by a code
// with no project in its address takes the choice that the page had last. The list of the filter
// is held to its stored output, closed and with a parent chosen.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import type { ProjectView } from "../../src/api/generated.ts";
import { expand, known, kept, notice, readKept, settle, toggle, words } from "../../src/shell/filter/filter.ts";
import { Renderer } from "../kit/render.ts";

function view(id: string, path: string, parent: string | null = null): ProjectView {
  return { path, project: { id, name: path.split("/").at(-1)!, parent, sealed: false } };
}

/** An invented tree, in the order of the tree. */
const TREE: ProjectView[] = [
  view("p-books", "books"),
  view("p-shop", "shop"),
  view("p-back", "shop/backend", "p-shop"),
  view("p-export", "shop/backend/export", "p-back"),
  view("p-web", "shop/web", "p-shop"),
  view("p-media", "media"),
];

/** Two ids that the tree does not hold, in the form of an id. */
const GONE = "0190b0a0-0000-7000-8000-00000000000a";
const LOST = "0190b0a0-0000-7000-8000-00000000000b";

test("a parent stands for its whole subtree, and a leaf for itself alone", () => {
  assert.deepEqual([...expand(["p-shop"], TREE)].sort(), ["p-back", "p-export", "p-shop", "p-web"]);
  assert.deepEqual([...expand(["p-back", "p-books"], TREE)].sort(), ["p-back", "p-books", "p-export"]);
  assert.deepEqual([...expand(["p-web"], TREE)], ["p-web"]);
  assert.deepEqual([...expand([], TREE)], []);
});

test("a tree whose parents loop is walked once", () => {
  const loop = [view("a", "a", "b"), view("b", "b", "a")];
  assert.deepEqual([...expand(["a"], loop)].sort(), ["a", "b"]);
});

test("toggle adds and takes away, and a choice holds no project below another", () => {
  assert.deepEqual(toggle(null, "p-books", TREE), ["p-books"]);
  assert.deepEqual(toggle(["p-books"], "p-media", TREE), ["p-books", "p-media"]);
  assert.equal(toggle(["p-books"], "p-books", TREE), null, "the last one taken away is every project");
  assert.deepEqual(toggle(["p-shop"], "p-web", TREE), ["p-shop"], "a project that a parent holds changes nothing");
  assert.deepEqual(toggle(["p-web", "p-export", "p-books"], "p-shop", TREE), ["p-books", "p-shop"], "a parent takes the place of what it holds");
  assert.equal(toggle(["p-shop"], "p-shop", TREE), null, "a parent taken away takes its subtree with it");
});

test("the ids that the tree does not hold are told apart from those that it holds", () => {
  assert.deepEqual(known(["p-books", "p-gone", "p-shop", "x"], TREE), { kept: ["p-books", "p-shop"], gone: ["p-gone", "x"] });
  assert.deepEqual(known([], TREE), { kept: [], gone: [] });
});

test("the head names every project, or the paths of the chosen ones", () => {
  assert.equal(words(null, TREE), "projects: all");
  assert.equal(words(["p-back", "p-books"], TREE), "projects: shop/backend, books");
  assert.equal(words(["p-gone"], TREE), "projects: an unknown project");
  assert.equal(words([GONE], TREE), `projects: ${GONE}`, "an id that the tree does not hold yet is named as it is");
});

test("an address with ids that the tree does not hold settles on the others, and says which it left out", () => {
  const settled = settle([GONE, "p-books", "p-books", "p-shop", "p-web"], null, false, TREE);
  assert.deepEqual(settled, { chosen: ["p-books", "p-shop"], gone: [GONE], restored: false });
  assert.equal(notice(settled, TREE), `The address named a project that this installation does not hold, left out of the choice: ${GONE}`);
  const none = settle([GONE, LOST], null, false, TREE);
  assert.deepEqual(none, { chosen: null, gone: [GONE, LOST], restored: false });
  assert.equal(notice(none, TREE), `The address named projects that this installation does not hold, left out of the choice: ${GONE}, ${LOST}`);
  assert.equal(notice(settle(["p-books"], null, false, TREE), TREE), "");
});

test("the page repeats no word of an address that has not the form of an id", () => {
  const said = (...ids: string[]): string => notice(settle(ids, null, false, TREE), TREE);
  const sentence = "Your session has ended. Call 555 0100";
  assert.equal(said(sentence), "The address named a project that this installation does not hold, left out of the choice");
  assert.equal(said(sentence, "p-gone"), "The address named projects that this installation does not hold, left out of the choice");
  assert.equal(said(sentence, GONE, "p-gone"), `The address named projects that this installation does not hold, left out of the choice: ${GONE}, and 2 not in the form of an id`);
  for (const near of [`${GONE} `, `${GONE}\n${sentence}`, `x${GONE}`, GONE.toUpperCase(), GONE.replaceAll("-", ""), GONE.replace("0", "g")]) {
    assert.doesNotMatch(said(near), /[0-9]/, JSON.stringify(near));
  }
});

test("an opening by a code with no project in its address takes the choice that the page had last", () => {
  const settled = settle(null, ["p-back", "p-gone"], true, TREE);
  assert.deepEqual(settled, { chosen: ["p-back"], gone: [], restored: true });
  assert.equal(notice(settled, TREE), "Opened with the projects that this page chose last, projects: shop/backend");
  assert.deepEqual(settle(["p-books"], ["p-back"], true, TREE).chosen, ["p-books"], "an address that names projects wins");
  assert.deepEqual(settle(null, ["p-back"], false, TREE).chosen, null, "a reload with no project is every project");
  assert.deepEqual(settle(null, ["p-gone"], true, TREE), { chosen: null, gone: [], restored: false });
  assert.deepEqual(settle(null, null, true, TREE), { chosen: null, gone: [], restored: false });
});

test("the choice that the page keeps reads back, and what does not read is no choice", () => {
  assert.equal(kept(null), null);
  assert.deepEqual(readKept(kept(["p-back", "p-books"])), ["p-back", "p-books"]);
  for (const text of [null, "", "not json", "null", "[]", '["p-back", 3]', '[""]', '{"0":"p-back"}']) {
    assert.equal(readKept(text), null, `${text} reads as no choice`);
  }
});

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("the filter, closed, names every project and hides its list", async (t) => {
  const html = await renderer.render("/src/shell/filter/Filter.vue", { tree: TREE, chosen: null });
  assert.match(html, /aria-expanded="false"/);
  assert.match(html, /<fieldset[^>]* hidden/);
  t.assert.snapshot(html);
});

test("the filter with a parent chosen ticks its subtree and says that the parent holds it", async (t) => {
  const html = await renderer.render("/src/shell/filter/Filter.vue", { tree: TREE, chosen: ["p-back", "p-books"] });
  t.assert.snapshot(html);
});

test("the filter of an installation with no project says so", async (t) => {
  t.assert.snapshot(await renderer.render("/src/shell/filter/Filter.vue", { tree: [], chosen: null }));
});
