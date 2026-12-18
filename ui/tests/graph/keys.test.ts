// The keys of the tree of cards, and the folds kept for each run: what a key does with the card in
// focus, and that a run folds at its first drawing only, after which only the person folds.

import assert from "node:assert/strict";
import { test } from "node:test";

import { act, type Item } from "../../src/tabs/graph/canvas/keys.ts";
import { Folds } from "../../src/tabs/graph/model/folds.ts";
import { foldedAtFirst, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { agentId, answerOf, fortyCards } from "./trees.ts";

// The run r1; under it a1, which has a2 and a3 under it; a3 is folded over what is under it; then a4.
const items: Item[] = [
  { id: "r1", parent: null, children: true, folded: null },
  { id: "a1", parent: "r1", children: true, folded: false },
  { id: "a2", parent: "a1", children: false, folded: null },
  { id: "a3", parent: "a1", children: false, folded: true },
  { id: "a4", parent: "r1", children: false, folded: null },
];

test("up and down go along the order of the tree, and stop at its ends", () => {
  assert.deepEqual(act("down", "a1", items), { focus: "a2" });
  assert.deepEqual(act("up", "a2", items), { focus: "a1" });
  assert.equal(act("up", "r1", items), null);
  assert.equal(act("down", "a4", items), null);
});

test("home and end go to the first and the last card, and a key with no card in focus goes to the first", () => {
  assert.deepEqual(act("home", "a3", items), { focus: "r1" });
  assert.deepEqual(act("end", "a1", items), { focus: "a4" });
  assert.deepEqual(act("down", null, items), { focus: "r1" });
  assert.deepEqual(act("down", "gone", items), { focus: "r1" });
  assert.equal(act("down", null, []), null);
});

test("right unfolds a folded card, else goes to its first child, and does nothing on a leaf", () => {
  assert.deepEqual(act("right", "a3", items), { fold: "a3" });
  assert.deepEqual(act("right", "a1", items), { focus: "a2" });
  assert.deepEqual(act("right", "r1", items), { focus: "a1" });
  assert.equal(act("right", "a2", items), null);
});

test("left folds an open card that can fold, else goes to its parent; the run card never folds", () => {
  assert.deepEqual(act("left", "a1", items), { fold: "a1" });
  assert.deepEqual(act("left", "a2", items), { focus: "a1" });
  assert.deepEqual(act("left", "a3", items), { focus: "a1" }, "a folded card goes up");
  assert.equal(act("left", "r1", items), null);
});

test("enter opens the card in focus, and escape closes the open card", () => {
  assert.deepEqual(act("enter", "a2", items), { open: "a2" });
  assert.deepEqual(act("escape", "a2", items), { open: null });
});

test("a run folds at its first drawing alone, and keeps the person's folds after", () => {
  const folds = new Folds();
  const tree = treeOf(answerOf(fortyCards()), []);
  const first = foldedAtFirst(tree);
  assert.ok(first.size > 0, "the live run of forty cards folds a finished subtree");
  assert.deepEqual([...folds.of(tree)], [...first]);
  const [one] = [...first];
  assert.deepEqual([...folds.toggle("r1", one!)], [], "the person opens it");
  assert.deepEqual([...folds.of(tree)], [], "a new answer of the same run does not fold it again");
  assert.deepEqual([...folds.toggle("r1", agentId(1))], [agentId(1)]);
  assert.deepEqual([...folds.of(treeOf(answerOf(fortyCards(), "r2"), []))], [...first], "another run folds at its own first drawing");
  assert.deepEqual([...folds.of(tree)], [agentId(1)]);
});

test("going to a match unfolds the cards named and keeps the other folds of the run", () => {
  const folds = new Folds();
  const tree = treeOf(answerOf(fortyCards()), []);
  folds.of(tree);
  folds.toggle("r1", agentId(1));
  folds.toggle("r1", agentId(2));
  folds.toggle("r1", agentId(3));
  const kept = folds.unfold("r1", [agentId(1), agentId(3), agentId(4)]);
  assert.ok(kept.has(agentId(2)));
  assert.ok(!kept.has(agentId(1)) && !kept.has(agentId(3)) && !kept.has(agentId(4)));
  assert.deepEqual([...folds.of(tree)], [...kept]);
});
