// The place within the tab that the address names: the list of runs, a run, or a run with a card
// open, and what a name more reads as.

import assert from "node:assert/strict";
import { test } from "node:test";

import { namesOf, placeOf } from "../../src/tabs/graph/place.ts";

const RUN = "0190b0a0-0000-7000-8000-00000000000a";

test("no name is the list of runs", () => {
  assert.deepEqual(placeOf([]), { run: null, card: null });
  assert.deepEqual(namesOf({ run: null, card: "a1" }), []);
});

test("one name is a run, and two a run with a card open", () => {
  assert.deepEqual(placeOf([RUN]), { run: RUN, card: null });
  assert.deepEqual(placeOf([RUN, "a1"]), { run: RUN, card: "a1" });
  assert.deepEqual(namesOf({ run: "r1", card: "a1" }), ["r1", "a1"]);
  assert.deepEqual(namesOf({ run: "r1", card: null }), ["r1"]);
});

test("a name more reads as the run with no card open", () => {
  assert.deepEqual(placeOf([RUN, "a1", "more"]), { run: RUN, card: null });
});

test("a first name that has not the form of an id is no run, and is not kept", () => {
  for (const names of [["Your session has ended"], ["r1", "a1"], [`${RUN} `], [RUN.toUpperCase()]]) {
    assert.deepEqual(placeOf(names), { run: null, card: null, unknown: true }, names.join("/"));
  }
});
