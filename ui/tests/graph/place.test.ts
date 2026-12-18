// The place within the tab that the address names: the list of runs, a run, or a run with a card
// open, and what a name more reads as.

import assert from "node:assert/strict";
import { test } from "node:test";

import { namesOf, placeOf } from "../../src/tabs/graph/place.ts";

test("no name is the list of runs", () => {
  assert.deepEqual(placeOf([]), { run: null, card: null });
  assert.deepEqual(namesOf({ run: null, card: "a1" }), []);
});

test("one name is a run, and two a run with a card open", () => {
  assert.deepEqual(placeOf(["r1"]), { run: "r1", card: null });
  assert.deepEqual(placeOf(["r1", "a1"]), { run: "r1", card: "a1" });
  assert.deepEqual(namesOf({ run: "r1", card: "a1" }), ["r1", "a1"]);
  assert.deepEqual(namesOf({ run: "r1", card: null }), ["r1"]);
});

test("a name more reads as the run with no card open", () => {
  assert.deepEqual(placeOf(["r1", "a1", "more"]), { run: "r1", card: null });
});
