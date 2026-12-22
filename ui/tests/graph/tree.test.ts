// The tree of cards of one run: the order of the API kept, the card numbers, an agent whose parent
// is not in the answer under the run, the cards of other kinds among their siblings by their time,
// what a subtree adds up to, and which subtrees fold when a run is first drawn. On the answer of
// ep-7 that the mock gave (`tests/cockpit/fixtures/`), and on trees made or drawn from seeds
// (`./trees.ts`).

import assert from "node:assert/strict";
import { test } from "node:test";

import { above, foldedAtFirst, shown, treeOf, UNFOLDED_MOST } from "../../src/tabs/graph/model/tree.ts";
import { agentId, answerOf, drawnShape, ep7, fortyCards, type Shape } from "./trees.ts";

test("the cards keep the order of the API and number the agents from 1", () => {
  const answer = ep7();
  const tree = treeOf(answer, []);
  assert.deepEqual(tree.order, answer.agents.map((view) => view.agent.id));
  assert.deepEqual(tree.order.map((id) => tree.cards.get(id)!.number), answer.agents.map((_, index) => index + 1));
  for (const id of tree.order) {
    const card = tree.cards.get(id)!;
    if (card.parent !== null) assert.equal(card.depth, tree.cards.get(card.parent)!.depth + 1);
  }
});

test("an agent whose parent is not in the answer stands under the run and says so", () => {
  const answer = answerOf({ agents: [{ parent: null, generations: 1, ended: false }, { parent: 0, generations: 1, ended: false }], ended: false });
  answer.agents[1]!.agent.parent = "a-missing";
  const tree = treeOf(answer, []);
  assert.deepEqual(tree.roots, [agentId(0), agentId(1)]);
  assert.equal(tree.cards.get(agentId(1))!.orphan, true);
  assert.equal(tree.cards.get(agentId(0))!.orphan, false);
});

test("a card of another kind stands among its siblings by its time", () => {
  const answer = answerOf({ agents: [{ parent: null, generations: 1, ended: false }, { parent: 0, generations: 1, ended: true }, { parent: 0, generations: 1, ended: true }], ended: false });
  // The second agent started at 09:01 and the third at 09:02.
  const gate = { id: "gate:1", parent: agentId(0), at: "2026-03-02T09:01:30Z", ended: false };
  const plan = { id: "plan:1", parent: null, at: "2026-03-02T08:00:00Z", ended: true };
  const late = { id: "wait:1", parent: agentId(0), at: "2026-03-02T11:00:00Z", ended: true };
  const tree = treeOf(answer, [late, gate, plan]);
  assert.deepEqual(tree.roots, ["plan:1", agentId(0)]);
  assert.deepEqual(tree.cards.get(agentId(0))!.children, [agentId(1), "gate:1", agentId(2), "wait:1"]);
  assert.equal(tree.cards.get("gate:1")!.number, null);
  assert.equal(tree.cards.get("gate:1")!.kind, "other");
  assert.equal(tree.cards.get(agentId(0))!.subtree.agents, 3, "a card of another kind is no agent");
});

test("a subtree counts its agents with its card, and adds its cost and its unpriced requests", () => {
  const tree = treeOf(answerOf(fortyCards()), []);
  const lead = tree.cards.get(agentId(3))!;
  // The finished lead (cost 4, unpriced 0) with six workers of indexes 5 to 10 below it.
  assert.equal(lead.subtree.agents, 7);
  const workers = [5, 6, 7, 8, 9, 10];
  assert.equal(lead.subtree.cost.money, 4 + workers.reduce((sum, index) => sum + index + 1, 0));
  assert.equal(lead.subtree.cost.unpriced, 0 + workers.reduce((sum, index) => sum + (index % 3), 0));
  const root = tree.cards.get(agentId(0))!;
  assert.equal(root.subtree.agents, 40, "the one card under the run counts every agent of the run");
});

test("a subtree takes the state of its most urgent agent", () => {
  const shape: Shape = {
    agents: [
      { parent: null, generations: 1, ended: true },
      { parent: 0, generations: 1, ended: false, waits: true },
      { parent: 0, generations: 1, ended: false },
      { parent: null, generations: 1, ended: true },
      { parent: 3, generations: 1, ended: false },
      { parent: null, generations: 1, ended: true },
    ],
    ended: false,
  };
  const tree = treeOf(answerOf(shape), []);
  assert.equal(tree.cards.get(agentId(0))!.subtree.state, "needs");
  assert.deepEqual([0, 1, 2, 3].map((index) => tree.cards.get(agentId(index))!.subtree.waits), [1, 1, 0, 0]);
  assert.equal(tree.cards.get(agentId(3))!.subtree.state, "running");
  assert.equal(tree.cards.get(agentId(5))!.subtree.state, "ended");
});

test("a finished subtree with children folds at first in a live run", () => {
  const tree = treeOf(answerOf(fortyCards()), []);
  assert.deepEqual([...foldedAtFirst(tree)], [agentId(3)]);
});

test("a finished subtree folds at first in an ended run of more than forty cards, and not in a smaller one", () => {
  const big: Shape = { agents: [{ parent: null, generations: 1, ended: true }, ...Array.from({ length: UNFOLDED_MOST }, () => ({ parent: 0, generations: 1, ended: true }))], ended: true };
  big.agents.push({ parent: 1, generations: 1, ended: true });
  assert.deepEqual([...foldedAtFirst(treeOf(answerOf(big), []))], [agentId(1)], "the cards under the run never fold by themselves");
  const small: Shape = { agents: big.agents.slice(0, UNFOLDED_MOST - 1), ended: true };
  assert.deepEqual([...foldedAtFirst(treeOf(answerOf(small), []))], []);
});

test("a leaf never folds, and a subtree with an agent that runs never folds", () => {
  const tree = treeOf(answerOf(fortyCards()), []);
  const folded = foldedAtFirst(tree);
  for (const id of tree.order) {
    const card = tree.cards.get(id)!;
    if (card.children.length === 0 || card.subtree.state !== "ended") assert.equal(folded.has(id), false, id);
  }
});

test("the cards shown leave out the subtree of a folded card and keep the card", () => {
  const tree = treeOf(answerOf(fortyCards()), []);
  const ids = shown(tree, new Set([agentId(3)]));
  assert.equal(ids.length, 34);
  assert.ok(ids.includes(agentId(3)));
  assert.ok(!ids.includes(agentId(10)));
  assert.deepEqual(shown(tree, new Set()), tree.order);
});

test("the cards above a card run from the root down", () => {
  const tree = treeOf(answerOf(fortyCards()), []);
  assert.deepEqual(above(tree, agentId(4)), [agentId(0), agentId(1)]);
  assert.deepEqual(above(tree, agentId(0)), []);
});

test("every tree drawn from a seed holds each card once, under its parent, in the order of the API", () => {
  for (let seed = 1; seed <= 200; seed += 1) {
    const answer = answerOf(drawnShape(seed, 1 + (seed % 60), 1 + (seed % 11)));
    const tree = treeOf(answer, []);
    assert.deepEqual(tree.order, answer.agents.map((view) => view.agent.id), `seed ${seed}`);
    assert.equal(new Set(tree.order).size, tree.order.length, `seed ${seed}`);
    for (const id of tree.order) {
      const card = tree.cards.get(id)!;
      const siblings = card.parent === null ? tree.roots : tree.cards.get(card.parent)!.children;
      assert.ok(siblings.includes(id), `seed ${seed}: ${id}`);
    }
  }
});
