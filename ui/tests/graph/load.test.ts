// What the graph asks the API: the routes, their queries, their narrowing, and the cursor of a
// load, on answers made in the test (`./answers.ts`), so that each query is seen as the client
// writes it.

import assert from "node:assert/strict";
import { test } from "node:test";

import { endedLimit, loadRun, loadRuns, type RunLoaded } from "../../src/tabs/graph/load.ts";
import type { CardKind } from "../../src/tabs/graph/kinds.ts";
import type { Mark } from "../../src/shell/live/marks.ts";
import { all } from "../../src/shell/live/marks.ts";
import { answering, made } from "./answers.ts";

const FINDINGS = "/v1/findings?run=r1&limit=1000";

const runMark = (run: string): Mark => ({ all: false, lists: false, runs: new Set([run]) });
const listsMark = (): Mark => ({ all: false, lists: true, runs: new Set() });

test("the list of runs asks the live runs and a page of fifty ended runs, narrowed", async () => {
  const { api, asked } = answering(made());
  await loadRuns(api, ["p1"], 1, undefined, false);
  assert.deepEqual(asked, ["/v1/runs?project=p1&ended=false&empty=false", "/v1/runs?project=p1&ended=true&limit=50&empty=false"]);
  asked.length = 0;
  await loadRuns(api, null, 3, undefined, false);
  assert.deepEqual(asked, ["/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=150&empty=false"]);
});

test("more ended runs ask more pages at once, and never more than the API gives", () => {
  assert.equal(endedLimit(0), 50);
  assert.equal(endedLimit(2), 100);
  assert.equal(endedLimit(20), 1_000);
  assert.equal(endedLimit(21), 1_000);
});

test("a run asks its tree and its findings unnarrowed and the nodes and the accounts narrowed", async () => {
  const { api, asked } = answering(made());
  const loaded = await loadRun(api, "r1", null, [], ["p1"], null, all(), () => 7);
  assert.deepEqual(asked, ["/v1/runs/r1/tree", "/v1/nodes?project=p1", "/v1/accounts?project=p1", FINDINGS]);
  assert.equal(loaded.taken, 7);
  assert.equal(loaded.at, "2026-03-02T10:00:30Z");
  assert.equal(loaded.inside, null);
});

test("the open card asks its uses, its compactions and skills on one page, and its starts and what they were given on another, each up to a thousand", async () => {
  const { api, asked } = answering(made());
  const loaded = await loadRun(api, "r1", "a2", [], null, null, all(), () => 0);
  assert.deepEqual(asked.slice(4), ["/v1/agents/a2/uses", "/v1/events?agent=a2&kind=session.compacted,skill.loaded&limit=1000", "/v1/events?agent=a2&kind=session.started,session.given&limit=1000"]);
  assert.equal(loaded.inside?.agent, "a2");
  asked.length = 0;
  const other = await loadRun(api, "r1", "plan:1", [], null, null, all(), () => 0);
  assert.deepEqual(asked, ["/v1/runs/r1/tree", "/v1/nodes", "/v1/accounts", FINDINGS], "a card that is no agent of the tree asks nothing inside");
  assert.equal(other.inside, null);
});

test("a run outside the chosen projects is not drawn and the load says so", async () => {
  const { api } = answering(made({ narrowed: ["p2"] }));
  assert.equal((await loadRun(api, "r1", null, [], ["p2"], null, all(), () => 0)).outside, true);
  const within = answering(made({ narrowed: ["p2", "p1"] }));
  assert.equal((await loadRun(within.api, "r1", null, [], ["p2"], null, all(), () => 0)).outside, false);
  const every = answering(made());
  assert.equal((await loadRun(every.api, "r1", null, [], null, null, all(), () => 0)).outside, false);
});

test("the cursor of a load is the cursor of its oldest answer", async () => {
  const { api, asked, counter } = answering(made());
  const first = await loadRun(api, "r1", null, [], null, null, all(), () => 0);
  assert.equal(first.cursor, "c1", "the tree came first");
  // Opening a card asks only what is inside it, and the tree stays the oldest answer.
  asked.length = 0;
  const opened = await loadRun(api, "r1", "a1", [], null, first, listsMark(), () => 5);
  assert.deepEqual(asked, ["/v1/agents/a1/uses", "/v1/events?agent=a1&kind=session.compacted,skill.loaded&limit=1000", "/v1/events?agent=a1&kind=session.started,session.given&limit=1000"]);
  assert.equal(opened.cursor, "c1");
  assert.equal(opened.taken, 0, "the time of the figures is the tree's");
  assert.deepEqual(opened.held.map((one) => one.part), ["tree", "names", "findings", "inside"]);
  // A mark of the run asks everything again, and the new tree is the oldest answer.
  asked.length = 0;
  const again = await loadRun(api, "r1", "a1", [], null, opened, runMark("r1"), () => 9);
  assert.equal(asked.length, 7);
  assert.equal(again.cursor, `c${counter.next - 7}`);
  assert.equal(again.taken, 9);
  // Closing the card drops its answer.
  const closed = await loadRun(api, "r1", null, [], null, again, listsMark(), () => 9);
  assert.equal(closed.inside, null);
  assert.deepEqual(closed.held.map((one) => one.part), ["tree", "names", "findings"]);
});

test("a mark of the lists alone, or of another run, asks nothing of the run", async () => {
  const { api, asked } = answering(made());
  const first = await loadRun(api, "r1", null, [], null, null, all(), () => 0);
  asked.length = 0;
  const kept = await loadRun(api, "r1", null, [], null, first, listsMark(), () => 3);
  await loadRun(api, "r1", null, [], null, first, runMark("r2"), () => 3);
  assert.deepEqual(asked, []);
  assert.equal(kept.tree, first.tree);
  assert.equal(kept.findings, first.findings);
});

test("a load for other projects asks everything anew", async () => {
  const { api, asked } = answering(made());
  const first: RunLoaded = await loadRun(api, "r1", null, [], null, null, all(), () => 0);
  asked.length = 0;
  await loadRun(api, "r1", null, [], ["p1"], first, listsMark(), () => 0);
  assert.deepEqual(asked, ["/v1/runs/r1/tree", "/v1/nodes?project=p1", "/v1/accounts?project=p1", FINDINGS]);
});

test("a kind of card that fails to load leaves the agents drawn and says which kind failed", async () => {
  const { api } = answering(made());
  const card = { id: "gate:1", kind: "gate", parent: null, at: "2026-03-02T10:00:00Z", ended: false, words: ["gate"], data: null };
  const kinds: CardKind[] = [
    { name: "gate", load: async () => [card], component: {} },
    { name: "plan", load: async () => Promise.reject(new Error("the plans did not load")), component: {} },
  ];
  const loaded = await loadRun(api, "r1", null, kinds, null, null, all(), () => 0);
  assert.deepEqual(loaded.others, [card]);
  assert.deepEqual(loaded.failed, ["plan"]);
  assert.equal(loaded.tree.item.agents.length, 2);
});

test("a load that is cancelled throws, and no kind is counted as failed", async () => {
  const { api } = answering(made());
  const controller = new AbortController();
  const kinds: CardKind[] = [
    {
      name: "gate",
      load: async () => {
        controller.abort();
        throw new Error("cancelled");
      },
      component: {},
    },
  ];
  await assert.rejects(loadRun(api, "r1", null, kinds, null, null, all(), () => 0, controller.signal));
});
