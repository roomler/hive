// The words of the run card and of an agent card, from the tree of ep-7 as the mock answered it
// and from trees made in the test: each figure is the API's, written as the Cockpit writes it in
// its row of the same agent, with the time of an agent split into its parts and the figures of a
// subtree beside them.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { RunTree } from "../../src/api/generated.ts";
import { agentsOf, type Seen } from "../../src/tabs/cockpit/model/page.ts";
import type { Loaded } from "../../src/tabs/cockpit/load.ts";
import { INDENTED_DEPTH_MOST } from "../../src/tabs/graph/layout/sizes.ts";
import { agentCardOf, type Names, runCardOf, wordsOf } from "../../src/tabs/graph/model/card.ts";
import { stripOf } from "../../src/tabs/graph/model/strip.ts";
import { treeOf } from "../../src/tabs/graph/model/tree.ts";
import { agentId, answerOf, ep7, fortyCards, type Shape } from "./trees.ts";

const NAMES: Names = { nodes: [], accounts: [] };

/** The cards of every agent of a tree, at the time `at`. */
function cardsOf(tree: RunTree, at: string) {
  const cards = treeOf(tree, []);
  return tree.agents.map((view) => agentCardOf(tree, view, cards.cards.get(view.agent.id)!, NAMES, at, false));
}

test("the words of a card match the words of the Cockpit's row of the same agent", () => {
  const tree = ep7();
  const at = tree.run.run.started_at;
  const loaded = { accounts: { items: [] }, nodes: { items: [] } } as unknown as Loaded;
  const seen: Seen = { now: Date.parse(at), zone: "UTC", projects: "all" };
  const rows = agentsOf(tree, loaded, seen, 0);
  const cards = cardsOf(tree, at);
  assert.equal(cards.length, 16);
  cards.forEach((card, index) => {
    const row = rows[index]!;
    assert.deepEqual(
      [card.number, card.name, card.role, card.harness, card.tier, card.account, card.node, card.generation, card.cache, card.context, card.state, card.duration, card.requests, card.cost],
      [`#${row.number}`, row.name, row.role, row.harness, row.tier, row.account, row.node, row.generation, row.cache, row.context, row.state, row.duration, row.requests, row.cost],
      card.name,
    );
  });
});

test("an agent card says its time and its parts: model, tools and waiting", () => {
  const tree = ep7();
  const finish = cardsOf(tree, tree.run.run.started_at).find((card) => card.name === "finish")!;
  assert.deepEqual([finish.duration, finish.model, finish.tools, finish.waiting], ["2h41m", "model 1h14m", "tools 1h26m", "waiting <1m"]);
  assert.equal(finish.generation, "g10");
  assert.equal(finish.hosting, "own session");
});

test("the run card says its run time beside its agent time, and what started it", () => {
  const card = runCardOf(ep7().run, "UTC");
  assert.equal(card.name, "ep-7");
  assert.equal(card.duration, "12h25m");
  assert.equal(card.agentTime, "24h09m of agent time");
  assert.equal(card.agents, "16 agents");
  assert.equal(card.trigger, "person");
  assert.equal(card.project, "media");
  assert.equal(card.tasks, "7/8");
  assert.deepEqual([card.shape, card.ticket], ["", ""], "ep-7 has no shape and no ticket");
  const made = runCardOf(answerOf(fortyCards()).run, "UTC");
  assert.equal(made.agents, "40 agents");
  assert.match(made.cost, /^\$\d+\.\d\d( \+\d+ unpriced)?$/);
});

test("the run card says the shape of its run and its ticket, and an agent card its tasks", () => {
  const tree = ep7();
  tree.run.run.shape = { kind: "swarm", swarm: "harbour-lights" };
  tree.run.run.ticket = "214";
  tree.run.run.trigger = "ticket";
  const card = runCardOf(tree.run, "UTC");
  assert.deepEqual([card.shape, card.ticket, card.trigger], ["swarm harbour-lights", "#214", "ticket"]);
  tree.run.run.shape = { kind: "one_agent" };
  assert.equal(runCardOf(tree.run, "UTC").shape, "one agent");
  const cards = cardsOf(tree, tree.run.run.started_at);
  assert.equal(cards.find((one) => one.name === "coordinator")!.tasks, "0/1");
  assert.equal(cards.find((one) => one.name === "finish")!.tasks, "1/1");
  assert.equal(cards.find((one) => one.name === "render-1")!.tasks, "", "an agent with no tasks says none");
});

test("a card with children says what its subtree adds up to, and a leaf says nothing below", () => {
  const tree = ep7();
  const cards = cardsOf(tree, tree.run.run.started_at);
  const coordinator = cards[0]!;
  assert.deepEqual(coordinator.below, { agents: "15 agents below", cost: runCardOf(tree.run, "UTC").cost, state: "running" });
  assert.equal(cards[1]!.below, null);
});

test("an agent deeper than the indent goes says its level, and an orphan says so", () => {
  const deep: Shape = { agents: Array.from({ length: INDENTED_DEPTH_MOST + 2 }, (_, index) => ({ parent: index === 0 ? null : index - 1, generations: 1, ended: false })), ended: false };
  const cards = cardsOf(answerOf(deep), "2026-03-02T12:00:00Z");
  assert.equal(cards[INDENTED_DEPTH_MOST - 1]!.level, null);
  assert.equal(cards[INDENTED_DEPTH_MOST]!.level, `level ${INDENTED_DEPTH_MOST + 1}`);
  const answer = answerOf(deep);
  answer.agents = answer.agents.filter((view) => view.agent.id !== agentId(2));
  const orphan = cardsOf(answer, "2026-03-02T12:00:00Z").find((card) => card.id === agentId(3))!;
  assert.equal(orphan.orphan, "started by an agent that is not in this answer");
  assert.equal(cardsOf(answer, "2026-03-02T12:00:00Z")[0]!.orphan, null);
});

test("the words that find searches are the card's own, in the order of the card", () => {
  const tree = ep7();
  const finish = cardsOf(tree, tree.run.run.started_at).find((card) => card.name === "finish")!;
  const words = wordsOf(finish, null);
  assert.equal(words[0], finish.number);
  assert.equal(words[1], "finish");
  assert.ok(words.includes("g10"));
  assert.ok(!words.includes(""));
  // The strip is a line of the card, so its words are words of the card.
  const strip = stripOf(tree.sessions, tree.agents.find((one) => one.agent.name === "finish")!.agent.id, tree.run.run.started_at)!;
  const striped = wordsOf(finish, strip);
  assert.ok(striped.includes("g10 of 10, 9 rotations"));
  assert.ok(striped.indexOf("g10 of 10, 9 rotations") < striped.indexOf(finish.state), "the strip stands above the state on the card");
});

test("an agent in its parent's session says so, and says no generation, cache or context of its own", () => {
  const tree = ep7();
  const view = tree.agents.find((agent) => agent.agent.name === "render-1")!;
  // The session it runs in holds a warm cache, which is its parent's and not its own.
  const session = tree.sessions.find((one) => one.session.id === view.current)!;
  session.cache = { warm: true, lifetime: 3_600_000, cold_at: "2030-01-07T12:00:00.000Z", cold_start: { money: 4_100_000, unpriced: 0 } };
  const at = tree.run.run.started_at;
  assert.notEqual(cardsOf(tree, at).find((one) => one.id === view.agent.id)!.cache, null, "in its own session, the cache is said");
  view.agent.hosting = "in_session";
  const card = cardsOf(tree, at).find((one) => one.id === view.agent.id)!;
  assert.deepEqual([card.hosting, card.harness, card.generation, card.cache, card.context], ["in-session", "in-session", "", null, null]);
});

test("the run card of a quiet run says when it went quiet and when it closes, in the zone it is given", () => {
  const tree = ep7();
  tree.run.quiet_since = "2026-03-02T09:30:00Z";
  tree.run.closes_at = "2026-03-02T10:30:00Z";
  const card = runCardOf(tree.run, "UTC");
  assert.deepEqual([card.state, card.tone], ["quiet since 09:30, closes 10:30", "quiet"]);
});
