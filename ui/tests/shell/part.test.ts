// A part of the page that loads later: that every one goes the one way, and why one did not come. What stands in its
// place, and what a press of it does, is held in the browser (`ends/part.ends.ts`).

import assert from "node:assert/strict";
import { test } from "node:test";

import { documentNow } from "../../src/api/page.ts";
import { lackOf } from "../../src/shell/part.ts";
import { past, pastIn } from "./later.ts";

const ENTRY = "/assets/index-a1B2.js";
const page = (entry: string): string => `<!doctype html><script type="module" crossorigin src="${entry}"></script><div id="app"></div>`;

test("every part of the page that loads later goes the one way", () => {
  // The folder of B38 is held by its own test, in `tests/actions/`.
  assert.deepEqual(pastIn((path) => !path.startsWith("tabs/cockpit/actions/")), []);
});

test("the search finds each way past it, and takes the one way for none", () => {
  assert.deepEqual(past("a/A.vue", 'const A = later(() => import("./B.vue"));\ntype T = typeof import("./c.ts");\n// import("./d.ts")'), []);
  assert.deepEqual(past("a/tab.ts", 'export const tab = { load: () => import("./A.vue") };'), []);
  for (const text of ['defineAsyncComponent(load)', 'const a = import("./b.ts");', 'const load = () => import("./B.vue");', 'later(async () => await import("./B.vue"))', 'import.meta.glob("./*/a.ts")', 'import.meta.glob<{ a: 1 }>("./*/a.ts", { import: "a" })']) {
    assert.equal(past("a/a.ts", text).length, 1, text);
  }
  assert.deepEqual(past("a/a.ts", 'import.meta.glob<{ a: 1 }>("./*/a.ts", { eager: true })'), []);
  // What loads a tab is that in the file of a tab alone.
  assert.equal(past("a/a.ts", 'const a = { load: () => import("./A.vue") };').length, 1);
});

test("a part did not come since nobody answers, since the daemon has another build, or for nothing that stays", () => {
  assert.equal(lackOf(ENTRY, null), "away");
  assert.equal(lackOf(ENTRY, page("/assets/index-c3D4.js")), "other");
  assert.equal(lackOf(ENTRY, page(ENTRY)), "broken");
});

test("the document is what the daemon hands out now, and none while it is away or reads its store", async () => {
  const asked: [string, RequestInit][] = [];
  const answer = (given: Response) => async (target: string, init: RequestInit) => (asked.push([target, init]), given);
  assert.equal(await documentNow(answer(new Response(page(ENTRY)))), page(ENTRY));
  assert.deepEqual(asked.map(([target, { cache, credentials }]) => [target, cache, credentials]), [["/", "no-store", "omit"]], "the browser answers it from nothing that it keeps");
  assert.equal(await documentNow(answer(new Response("<title>Hive starts</title>", { status: 503 }))), null);
  assert.equal(await documentNow(() => Promise.reject(new TypeError("Failed to fetch"))), null);
});
