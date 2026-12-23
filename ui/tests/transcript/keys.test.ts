// The keys that go to the start and to the end of a conversation, and those that are left to the browser.

import assert from "node:assert/strict";
import { test } from "node:test";

import { goesTo } from "../../src/transcript/list/keys.ts";

const press = (key: string, more: object = {}) => ({ key, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, defaultPrevented: false, ...more });

test("Home and End go to the start and to the end, and on a Mac Command with an arrow as well", () => {
  assert.equal(goesTo(press("Home"), false), "start");
  assert.equal(goesTo(press("End"), false), "end");
  assert.equal(goesTo(press("ArrowUp", { metaKey: true }), false), "start");
  assert.equal(goesTo(press("ArrowDown", { metaKey: true }), false), "end");
});

test("every other press is left to the browser, and one in a field, in a dialog or that was taken before", () => {
  for (const key of ["ArrowUp", "ArrowDown", "PageUp", "PageDown", " ", "Enter", "a", "constructor"]) assert.equal(goesTo(press(key), false), null, key);
  for (const key of ["Home", "End"]) {
    assert.equal(goesTo(press(key), true), null);
    for (const more of [{ shiftKey: true }, { altKey: true }, { ctrlKey: true }, { metaKey: true }, { defaultPrevented: true }]) assert.equal(goesTo(press(key, more), false), null, JSON.stringify(more));
  }
});
