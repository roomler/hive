// Find in a run, over the words of the cards of ep-7 as the mock answered it: every word of the text
// matches a part of a word of a card whatever its case, the cards of a folded subtree are found
// too and the cards above them are named for unfolding, and the next match comes round.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { RunTree } from "../../src/api/generated.ts";
import { agentCardOf, wordsOf } from "../../src/tabs/graph/model/card.ts";
import { find, going, next } from "../../src/tabs/graph/model/find.ts";
import { stripOf } from "../../src/tabs/graph/model/strip.ts";
import { above, type CardTree, shown, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { ep7 } from "./trees.ts";

/** The words of every agent card of `tree`, by its id, and the tree of cards. */
function wordsOfTree(tree: RunTree): { cards: CardTree; words: Map<string, string[]> } {
  const cards = treeOf(tree, []);
  const words = new Map<string, string[]>();
  for (const view of tree.agents) {
    const card = agentCardOf(tree, view, cards.cards.get(view.agent.id)!, { nodes: [], accounts: [] }, tree.run.run.started_at, false);
    words.set(view.agent.id, wordsOf(card, stripOf(tree.sessions, view.agent.id, tree.run.run.started_at)));
  }
  return { cards, words };
}

/** The id of the agent of `tree` named `name`. */
const idOf = (tree: RunTree, name: string) => tree.agents.find((one) => one.agent.name === name)!.agent.id;

test("finish g10 finds the worker of the tenth generation in ep-7", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  const found = find("finish g10", words, cards.order);
  assert.deepEqual(found.cards, [idOf(tree, "finish")]);
  assert.equal(found.said, "1 of 16 cards");
});

test("a word matches a part of a word of a card whatever its case, and every word of the text must match", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  const renders = find("  RENDER ", words, cards.order);
  assert.deepEqual(
    renders.cards,
    cards.order.filter((id) => tree.agents.find((one) => one.agent.id === id)?.agent.name.startsWith("render")),
  );
  assert.equal(renders.cards.length, 4);
  assert.deepEqual(find("render g10", words, cards.order).cards, []);
  assert.equal(find("render g10", words, cards.order).said, "0 of 16 cards");
  const made = new Map([["x", ["Review-Pilot", "WAITING 12m"]], ["y", ["pilot"]]]);
  assert.deepEqual(find("waiting PILOT", made, ["x", "y"]).cards, ["x"]);
  assert.deepEqual(find("ilo", made, ["x", "y"]).cards, ["x", "y"]);
});

test("no text matches nothing and says nothing", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  assert.deepEqual(find("", words, cards.order), { cards: [], said: "" });
  assert.deepEqual(find(" \t ", words, cards.order), { cards: [], said: "" });
});

test("find reads the cards of a folded subtree, and names the cards above a match to unfold", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  // The deepest card, with every card above it folded.
  const card = cards.order.reduce((deepest, id) => (cards.cards.get(id)!.depth > cards.cards.get(deepest)!.depth ? id : deepest));
  const folded = new Set(above(cards, card));
  assert.ok(folded.size > 0, "the deepest card of ep-7 stands under an agent");
  assert.ok(!shown(cards, folded).includes(card));
  const name = tree.agents.find((one) => one.agent.id === card)!.agent.name;
  assert.ok(find(name, words, cards.order).cards.includes(card));
  const opened = new Set(folded);
  for (const id of above(cards, card)) opened.delete(id);
  assert.ok(shown(cards, opened).includes(card), "unfolding the cards above a match shows it");
});

test("find reads the words of the strip, as the card shows them", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  assert.ok(find("rotations", words, cards.order).cards.includes(idOf(tree, "finish")));
  assert.deepEqual(find("finish 9 rotations", words, cards.order).cards, [idOf(tree, "finish")]);
});

test("next goes along the matches in the order of the tree and comes round", () => {
  const order = ["a", "x", "b", "y", "c", "z"];
  const found = { cards: ["a", "b", "c"], said: "3 of 6 cards" };
  assert.equal(next(found, null, order), "a");
  assert.equal(next(found, "a", order), "b");
  assert.equal(next(found, "c", order), "a");
  assert.equal(next(found, "run", order), "a", "a card outside the order, as the run card, goes to the first");
  assert.equal(next({ cards: [], said: "0 of 6 cards" }, "a", order), null);
});

test("next from a card that is not a match goes to the next match after it in the order of the tree", () => {
  const order = ["a", "x", "b", "y", "c", "z"];
  const found = { cards: ["a", "b", "c"], said: "3 of 6 cards" };
  assert.equal(next(found, "x", order), "b");
  assert.equal(next(found, "y", order), "c");
  assert.equal(next(found, "z", order), "a", "after the last match it comes round");
});

test("going to a match in a folded subtree names it and the cards above it to unfold", () => {
  const tree = ep7();
  const { cards, words } = wordsOfTree(tree);
  const card = cards.order.reduce((deepest, id) => (cards.cards.get(id)!.depth > cards.cards.get(deepest)!.depth ? id : deepest));
  const name = tree.agents.find((one) => one.agent.id === card)!.agent.name;
  const found = find(name, words, cards.order);
  const before = found.cards[found.cards.indexOf(card) - 1] ?? null;
  const to = going(found, before, cards)!;
  assert.equal(to.card, card);
  assert.deepEqual(to.unfold, above(cards, card));
  assert.ok(to.unfold.length > 0);
  assert.equal(going({ cards: [], said: "0 of 16 cards" }, null, cards), null);
});
