// The measure: which block an agent is matched to, what is matched to none, the sums, the proposal,
// and the command from Hive's answers to the text. Every run is invented.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { EXIT, PAUSE_MS, PLAN, main } from "./main.mjs";
import { ENOUGH, FEWEST, GAP_MS, LEAST_HOURS, NotPlan, atWork, blocksIn, matchesOf, measure, planOf, proposal, says } from "./measure.mjs";
import { KEY, TOKEN, standIn } from "./standin.mjs";

const HOUR = 3_600_000;
const MINUTE = 60_000;
const START = Date.UTC(2030, 0, 5, 9);

/** The times of the requests of an agent that worked for so many hours from a start, one each ten minutes. */
const worked = (/** @type {number} */ hours, start = START) => Array.from({ length: hours * 6 }, (_, n) => start + (n + 1) * 10 * MINUTE);

/** A page in the form of the plan's, with three blocks and the rates. */
const PAGE = `
| # | Block | Size | Agent-hours | Cost (range) | Class |
|---|---|---|---|---|---|
| [B08](https://forge.example/shop/issues/8) | Invented store | 4 | 8 | $80 ($60 to $90) | B |
| [B09](https://forge.example/shop/issues/9) | Invented tree | 2 | 4 | $40 ($30 to $50) | B |
| [B10](https://forge.example/shop/issues/10) | Invented cost | 1.5 | 3 | $30 ($20 to $40) | A |

| Tier | Per agent-hour | Where the figure comes from |
|---|---|---|
| \`max\` | $14 | invented |
| \`fast\`, \`bulk\` | $1.50 | invented |
`;
const plan = planOf(PAGE);

/** An agent that a test names, two hours at work at 20 dollars where it says no more, each request with its time. */
const worker = (/** @type {string} */ id, { hours = 2, ...more } = {}) => ({
  id,
  parent: null,
  name: "general-purpose",
  role: null,
  started: "2030-01-05T09:00:00.000Z",
  going: false,
  times: worked(hours),
  strays: [],
  model: MINUTE,
  tools: MINUTE,
  micros: 20_000_000n,
  unpriced: 0,
  requests: hours * 6,
  ids: [],
  folders: [],
  titles: [],
  used: [{ tier: null, model: "fake-model", micros: 20_000_000n, unpriced: 0, requests: 10 }],
  ...more,
});
const run = (/** @type {any[]} */ workers, more = {}) => ({ name: "invented-run", ticket: null, workers, ...more });
const matchOf = (/** @type {any} */ one, /** @type {string} */ id, given = {}) => matchesOf(one, plan, given).matches.get(id);
/** A run of a day before, so that the runs of a test are not on the first day. */
const EARLIER = run([worker("earlier", { started: "2030-01-01T09:00:00.000Z", hours: 0, micros: 0n, requests: 0, used: [] })]);

test("the_plan_s_page_gives_sizes_tickets_and_constants_and_another_page_is_refused", () => {
  assert.deepEqual(plan, { blocks: { B08: { units: 4, klass: "B" }, B09: { units: 2, klass: "B" }, B10: { units: 1.5, klass: "A" } }, tickets: { 8: "B08", 9: "B09", 10: "B10" }, unitHours: 2, rates: { max: 14, fast: 1.5, bulk: 1.5 } });
  assert.throws(() => planOf("# Another page\n"), NotPlan);
  // The page of the checkout reads, with every block of it and each of the five tiers.
  const real = planOf(fs.readFileSync(PLAN, "utf8"));
  assert.ok(Object.keys(real.blocks).length >= 71);
  assert.deepEqual(Object.keys(real.rates).sort(), ["bulk", "deep", "fast", "max", "standard"]);
});

test("a_block_is_read_from_a_text_only_as_a_word_of_its_own_and_only_where_the_plan_has_it", () => {
  for (const text of ["b08-event-store", "wt-b08", "B08 again", "wt_b08"]) assert.deepEqual(blocksIn(text, plan.blocks), ["B08"], text);
  for (const text of ["ab08", "b081", "b08f3c", "b99", "general-purpose"]) assert.deepEqual(blocksIn(text, plan.blocks), [], text);
  assert.deepEqual(blocksIn("B09 beside b08 and B09", plan.blocks), ["B09", "B08"]);
});

test("an_agent_is_matched_by_the_first_source_that_names_a_block", () => {
  const all = { ids: ["h-1"], name: "b08-builder", folders: ["wt-b09"], titles: ["B10"] };
  assert.deepEqual(matchOf(run([worker("a", all)]), "a", { "h-1": "B10" }), { kind: "block", block: "B10", by: "given" });
  assert.deepEqual(matchOf(run([worker("a", all)]), "a"), { kind: "block", block: "B08", by: "agent" });
  assert.deepEqual(matchOf(run([worker("a")], { name: "b09-tree", ticket: "8" }), "a"), { kind: "block", block: "B09", by: "run" });
  assert.deepEqual(matchOf(run([worker("a", { folders: ["wt-b10"] })], { ticket: "8" }), "a"), { kind: "block", block: "B08", by: "ticket" });
  assert.deepEqual(matchOf(run([worker("a", { folders: ["wt-b09"], titles: ["B10"] })]), "a"), { kind: "block", block: "B09", by: "folder" });
  assert.deepEqual(matchOf(run([worker("a", { titles: ["Mend B10"] })]), "a"), { kind: "block", block: "B10", by: "title" });
  assert.deepEqual(matchOf(run([worker("a")]), "a"), { kind: "unnamed" });
});

test("a_worker_without_a_name_of_a_block_takes_that_of_its_parent_and_never_that_of_a_coordinator", () => {
  const one = run([worker("top", { folders: ["wt-b08"] }), worker("mid", { parent: "top" }), worker("low", { parent: "mid" })]);
  for (const id of ["mid", "low"]) assert.deepEqual(matchOf(one, id), { kind: "block", block: "B08", by: "parent" });
  // The parent names B08 and has started a worker of B09, so it served both, and its silent worker
  // is of neither.
  const many = run([worker("top", { folders: ["wt-b08"] }), worker("mid", { parent: "top", name: "b09-builder" }), worker("low", { parent: "top" })]);
  assert.deepEqual(["top", "mid", "low"].map((id) => matchOf(many, id)?.kind), ["served", "block", "unnamed"]);
  // Where the file of matches names it, by Hive's own id here, it is of that block all the same.
  assert.deepEqual(matchOf(many, "top", { top: "B08" }), { kind: "block", block: "B08", by: "given" });
  // A text that names several blocks matches none.
  assert.deepEqual(matchOf(run([worker("a", { titles: ["B08 and B09"] })]), "a"), { kind: "served" });
});

test("an_agent_hour_is_the_time_between_requests_and_a_long_pause_is_not", () => {
  const started = "2030-01-05T09:00:00.000Z";
  const at = (/** @type {number[]} */ ...minutes) => ({ started, strays: [], times: minutes.map((n) => START + n * MINUTE) });
  assert.equal(atWork(at(2, 5)), 5 * MINUTE, "from the start to the last request");
  assert.equal(atWork(at(2, 2 + GAP_MS / MINUTE)), 2 * MINUTE + GAP_MS, "a pause as long as the bound is work");
  assert.equal(atWork(at(2, 3 + GAP_MS / MINUTE, 20)), 4 * MINUTE, "a longer one is not");
  assert.equal(atWork({ ...at(2, 5), started: null }), 3 * MINUTE, "without a start from the first request");
  assert.equal(atWork(at(-9, 5)), 14 * MINUTE, "a request before the start");
  assert.equal(atWork(at()), 0);
  // Two workers without a start, beside the agent that their requests count under.
  const strays = [at(1, 4).times, at(2, 5).times];
  assert.equal(atWork({ ...at(2, 5), strays }), 11 * MINUTE);
});

test("agents_beside_each_other_count_each_and_hive_s_own_split_stands_beside", () => {
  const measured = measure([run([worker("a", { name: "b08-one" }), worker("b", { name: "b08-two" })])], plan);
  assert.equal(measured.blocks.B08.own.ms, 4 * HOUR);
  assert.equal(measured.blocks.B08.own.split, 4 * MINUTE);
  assert.deepEqual(measured.over.byGap, { 5: 0, 10: 4 * HOUR, 30: 4 * HOUR });
  assert.equal(measured.blocks.B08.own.micros, 40_000_000n);
});

test("a_coordinator_is_spread_in_the_share_of_the_hours_under_it_and_what_is_unnamed_there_stays_unspread", () => {
  const measured = measure(
    [run([worker("top", { micros: 40_000_001n }), worker("a", { parent: "top", name: "b08-a" }), worker("b", { parent: "top", name: "b09-b", hours: 1 }), worker("c", { parent: "top", hours: 1 })])],
    plan,
  );
  // Under it are 2 h of B08, 1 h of B09 and 1 h of no block.
  assert.deepEqual(measured.blocks.B08.spread, { ms: HOUR, micros: 20_000_000n });
  assert.deepEqual(measured.blocks.B09.spread, { ms: HOUR / 2, micros: 10_000_000n });
  assert.deepEqual(measured.unspread, { ms: HOUR / 2, micros: 10_000_001n });
  assert.equal(measured.blocks.B08.own.ms, 2 * HOUR, "the spread is never in the block's own");
  assert.equal(measured.unnamed.ms, HOUR);
  // Every hour and every micro-dollar stands once.
  assert.equal(measured.matched.ms + measured.served.ms + measured.unnamed.ms, measured.all.ms);
  assert.equal(measured.matched.micros + measured.served.micros + measured.unnamed.micros, measured.all.micros);
});

test("a_coordinator_is_spread_over_nothing_where_the_time_of_an_agent_under_it_is_not_known_in_full", () => {
  const measured = measure([run([worker("top", { name: "B08 and B09" }), worker("a", { parent: "top", name: "b08-a" }), worker("b", { parent: "top", name: "b09-b", requests: 13 })])], plan);
  assert.deepEqual([measured.blocks.B08.spread.ms, measured.unspread.ms, measured.unspread.micros], [0, 2 * HOUR, 20_000_000n]);
});

test("a_coordinator_under_another_is_no_work_of_nobody", () => {
  const measured = measure([run([worker("top", { name: "B08 and B09" }), worker("mid", { parent: "top", name: "B08 and B09" }), worker("a", { parent: "mid", name: "b08-a" }), worker("b", { parent: "mid", name: "b09-b" })])], plan);
  assert.deepEqual([measured.blocks.B08.spread.ms, measured.blocks.B09.spread.ms, measured.unspread.ms], [2 * HOUR, 2 * HOUR, 0]);
});

test("a_block_built_twice_counts_both_and_says_so_and_its_reviews_are_shown", () => {
  const measured = measure([EARLIER, run([worker("a", { name: "b08-a" })]), run([worker("b", { name: "b08-b" }), worker("c", { name: "b08-review", hours: 1 })])], plan);
  const { own, runs, reviews, cut } = measured.blocks.B08;
  assert.deepEqual([own.ms, runs, reviews.ms, cut], [5 * HOUR, 2, HOUR, false]);
});

test("a_block_seen_on_the_first_day_may_have_begun_before_and_carries_no_constant", () => {
  const measured = measure([run([worker("a", { name: "b08-a" })])], plan);
  assert.equal(measured.blocks.B08.cut, true);
  const proposed = proposal(measured, plan, ["B08"]);
  assert.equal(proposed.unitHours.proposed, null);
  assert.match(proposed.leftOut.B08, /first day/);
  // So may every block where older runs were left out.
  const later = measure([EARLIER, run([worker("a", { name: "b08-a" })])], plan, {}, { unread: 0, older: true, elsewhere: 0 });
  assert.match(proposal(later, plan, ["B08"]).leftOut.B08, /older runs were left out/);
});

/** A run in which each of the three blocks took two hours a unit. */
const built = (more = {}) => run([worker("a", { name: "b08-a", hours: 8 }), worker("b", { name: "b09-b", hours: 4 }), worker("c", { name: "b10-c", hours: 3, ...more })]);
const ALL = ["B08", "B09", "B10"];

test("the_hours_of_a_unit_are_proposed_only_on_finished_blocks_and_on_enough_of_them", () => {
  const measured = measure([EARLIER, built()], plan);
  assert.deepEqual(proposal(measured, plan, ALL).unitHours, { now: 2, own: 2, spread: 2, most: 2, proposed: 2, why: "" });
  const open = proposal(measured, plan);
  assert.deepEqual([open.unitHours.spread, open.unitHours.proposed], [2, null]);
  assert.match(open.unitHours.why, /nobody said/);
  // One block fewer than the bar carries nothing, however long it took.
  const two = proposal(measured, plan, ALL.slice(1));
  assert.deepEqual([two.rests.blocks.length, two.unitHours.spread, two.unitHours.proposed], [FEWEST - 1, 2, null]);
  assert.match(two.unitHours.why, /fewer than 3 blocks/);
  // Nor do three blocks of which Hive holds too few hours.
  const short = run(ALL.map((id) => worker(id, { name: id, hours: LEAST_HOURS / 3 - 1 / 3 })));
  const little = proposal(measure([EARLIER, short], plan), plan, ALL);
  assert.deepEqual([little.unitHours.spread, little.unitHours.proposed], [1.2, null]);
  assert.match(little.unitHours.why, /less than 10 hours/);
  // Blocks so great that the figure would be 0.
  const vast = { ...plan, blocks: Object.fromEntries(ALL.map((id) => [id, { units: 1000, klass: "B" }])) };
  assert.deepEqual([proposal(measured, vast, ALL).unitHours.proposed, proposal(measured, vast, ALL).unitHours.why], [null, "it rounds to nothing"]);
  assert.equal(proposal(measure([EARLIER], plan), plan, ["B08"]).unitHours.why, "no block to rest on");
});

test("what_is_of_no_block_may_be_theirs_so_the_figure_is_a_least_one_and_much_of_it_stops_the_proposal", () => {
  const beside = (/** @type {number} */ hours, /** @type {any[]} */ ...more) => proposal(measure([EARLIER, built(), run([worker("x", { hours }), ...more])], plan), plan, ALL);
  // 15 h of the blocks and 3 of nobody are five parts of six; with 4 more they are less than the bar.
  const some = beside(3);
  assert.deepEqual([some.unitHours.spread, some.unitHours.most, some.unitHours.proposed], [2, 2.4, 2]);
  const many = beside(7);
  assert.ok((many.rests.share ?? 1) < ENOUGH && (many.rests.share ?? 0) > 0.5);
  assert.deepEqual([many.unitHours.most, many.unitHours.proposed], [2.9, null]);
  assert.match(many.unitHours.why, /less than 80 %/);
  // The hours of an open block are known not to be theirs, and carry nothing either.
  const other = { ...plan, blocks: { ...plan.blocks, B11: { units: 1, klass: "A" } } };
  const open = (/** @type {number} */ loose) => proposal(measure([EARLIER, built(), run([worker("o", { name: "b11-o", hours: 60 }), worker("x", { hours: loose })])], other), other, ALL);
  assert.deepEqual([open(3).unitHours.proposed, open(7).unitHours.proposed], [2, null]);
  // What a coordinator spends on workers of no block is of no block as well.
  const top = [worker("top", { hours: 9, name: "B08 and B09" }), worker("y", { parent: "top", hours: 1 })];
  assert.equal(proposal(measure([EARLIER, built(), run(top)], plan), plan, ALL).unitHours.proposed, null);
  assert.equal(proposal(measure([EARLIER, built(), run([top[0], worker("z", { parent: "top", hours: 1, name: "b08-z" })])], plan), plan, ALL).unitHours.proposed, 3.3);
});

test("a_block_with_an_agent_whose_time_is_not_known_in_full_carries_nothing", () => {
  // One request of 19 has no time.
  const partly = measure([EARLIER, built({ requests: 19 })], plan);
  assert.equal(partly.blocks.B10.own.untimed, 1);
  const proposed = proposal(partly, plan, ALL);
  assert.deepEqual(proposed.rests.blocks, ["B08", "B09"]);
  assert.match(proposed.leftOut.B10, /the time of 1 of its agents/);
  // The requests of a worker without a start have their times beside the agent's own.
  assert.equal(measure([built({ requests: 19, strays: [[START]] })], plan).blocks.B10.own.untimed, 0);
  assert.match(proposal(measure([EARLIER, run([worker("a", { name: "b08-a", hours: 0 })])], plan), plan, ALL).leftOut.B08, /no time/);
  // An agent of no block may be of one of them, so the most that they took is not known.
  const lost = proposal(measure([EARLIER, built(), run([worker("x", { hours: 0, requests: 5 })])], plan), plan, ALL);
  assert.equal(lost.unitHours.proposed, null);
  assert.match(lost.unitHours.why, /of no block, or of several/);
  const served = proposal(measure([EARLIER, built(), run([worker("x", { name: "B08 and B09", hours: 0, requests: 5 })])], plan), plan, ALL);
  assert.match(served.unitHours.why, /of no block, or of several/);
});

test("a_run_of_which_the_repository_is_not_known_is_of_no_block_but_where_a_match_names_it", () => {
  // Its names and its folder say B08, and are not taken for it.
  const gone = run([worker("g", { name: "b08-g", folders: ["wt-b08"], hours: 20 }), worker("h", { parent: "g", hours: 4 })], { name: "b08-event-store", ticket: "8", unplaced: true });
  const measured = measure([EARLIER, built(), gone], plan, {}, { unread: 0, older: false, elsewhere: 2 });
  assert.deepEqual([measured.unnamed.ms, measured.over.unplaced], [24 * HOUR, { runs: 1, ms: 24 * HOUR, micros: 40_000_000n }]);
  const proposed = proposal(measured, plan, ALL);
  assert.deepEqual([proposed.unitHours.spread, proposed.unitHours.most, proposed.unitHours.proposed], [2, 5.2, null]);
  assert.match(says(measured, proposed, plan), /2 runs of another repository were left out\. For a folder of 1 runs Hive recorded no repository.* 24\.0 agent-hours and \$40\.00/);
  // A match of its first agent is one of the workers under it too.
  assert.equal(proposal(measure([EARLIER, built(), gone], plan, { g: "B08" }), plan, ALL).unitHours.proposed, 5.2);
});

test("the_range_of_a_class_is_proposed_from_three_blocks_of_it", () => {
  const classes = (/** @type {string} */ klass, hours = 6, finished = /** @type {string[] | null} */ (ALL)) => {
    const of = { ...plan, blocks: { ...plan.blocks, B10: { units: 1.5, klass } } };
    return proposal(measure([EARLIER, built({ hours, times: worked(hours), requests: hours * 6 })], of), of, finished).classes;
  };
  assert.deepEqual(classes("B"), { B: { blocks: 3, low: 0.8, high: 1.7, proposed: true } });
  assert.deepEqual(classes("A").B, { blocks: 2, low: 0.8, high: 0.8, proposed: false });
  assert.equal(classes("B", 6, null).B.proposed, false, "the hours of the unit stay, and so does the range");
  assert.deepEqual([classes("B", 1 / 6).B.low, classes("B", 1 / 6).B.proposed], [0.1, true]);
  // A part that rounds to nothing is no end of a range.
  const small = { ...plan, blocks: { ...plan.blocks, B10: { units: 9, klass: "B" } } };
  const least = proposal(measure([EARLIER, built({ hours: 1 / 6, times: worked(1 / 6), requests: 1 })], small), small, ALL).classes.B;
  assert.deepEqual([least.low, least.proposed], [0, false]);
});

test("the_tier_is_the_run_s_and_else_untiered_and_an_unknown_cost_gives_no_constant", () => {
  const used = (/** @type {(string | null)[]} */ ...tiers) => tiers.map((tier) => ({ tier, model: "fake-model", micros: 1n, unpriced: 0, requests: 1 }));
  const long = { hours: 10 };
  const measured = measure([run([worker("a", { ...long, used: used("max") }), worker("b", { ...long, used: used("fast"), unpriced: 3 }), worker("c", { used: used("max", "fast") }), worker("d"), worker("e", { used: used("bulk") })])], plan);
  assert.deepEqual(Object.keys(measured.tiers).sort(), ["bulk", "fast", "max", "mixed", "untiered"]);
  const { rates, untiered } = proposal(measured, plan);
  assert.deepEqual(rates.max, { now: 14, measured: 2, hours: 10, atLeast: false, proposed: 2 });
  assert.deepEqual([rates.fast.atLeast, rates.fast.proposed], [true, null], "three requests of unknown cost");
  assert.deepEqual([rates.bulk.measured, rates.bulk.proposed], [10, null], "two hours carry no constant");
  assert.deepEqual(untiered, { measured: 10, hours: 2, atLeast: false });
  const partly = measure([run([worker("a", { ...long, used: used("max"), requests: 61 })])], plan);
  assert.deepEqual([proposal(partly, plan).rates.max.measured, proposal(partly, plan).rates.max.proposed], [2, null], "a request without a time");
  const free = measure([run([worker("a", { ...long, micros: 0n, used: used("max") })])], plan);
  assert.deepEqual([proposal(free, plan).rates.max.measured, proposal(free, plan).rates.max.proposed], [0, null], "no price of nothing");
});

/** The answers of the API for one project with an earlier run and one of a build, with names to look for. */
const NAMES = ["invented-project", "invented-build", "wt-b08-invented", "secret-title", "h-worker", "invented-person"];
const [PROJECT, RUN, OLD, SPACE, MID, GONE] = ["1", "2", "3", "4", "5", "6"].map((n) => `${n.repeat(8)}-2222-4333-8444-555555555555`);
const view = (/** @type {string} */ id, /** @type {string | null} */ parent, /** @type {string} */ name, more = {}) => ({
  agent: { id, parent, name, role: { kind: "reported", name }, end: null },
  started_at: "2030-01-05T09:00:00.000Z",
  time: { total: 3 * HOUR, model: MINUTE, tools: MINUTE, waiting: 3 * HOUR - 2 * MINUTE },
  cost: { money: 20_000_000, unpriced: 1 },
  requests: 10,
  ...more,
});
async function api(/** @type {string} */ home, refused = false) {
  const runs = [
    { run: { id: RUN, name: "invented-build", ticket: null, started_at: "2030-01-05T09:00:00.000Z" } },
    { run: { id: OLD, name: "older", ticket: null, started_at: "2030-01-01T09:00:00.000Z" } },
  ];
  /** The cursor behind the last page of the runs, and whether the log gives one cursor again and again. */
  const list = { last: /** @type {string | null} */ (null), again: false };
  let answers = 0;
  const trees = {
    [RUN]: { agents: [view("top", null, "coordinator"), view("w", "top", "general-purpose")], sessions: [{ session: { id: "s-top", agent: "top", harness_id: "h-top", placement: { kind: "observed", workspace: SPACE } } }] },
    [MID]: { agents: [view("mid", null, "claude", { started_at: "2030-01-03T09:00:00.000Z" })], sessions: [{ session: { id: "s-mid", agent: "mid", harness_id: "h-mid", placement: { kind: "observed", workspace: GONE } } }] },
    [OLD]: { agents: [view("old", null, "claude", { started_at: "2030-01-01T09:00:00.000Z" })], sessions: [] },
  };
  const read = (/** @type {any} */ event) => ({ state: "read", cursor: "c", again: false, event });
  const server = await standIn((route, query) => {
    // A reader that never ends is answered no more.
    if ((answers += 1) > 1000) return undefined;
    if (route === "/v1/projects") return { body: { items: [{ project: { id: PROJECT }, path: "invented-project" }] } };
    if (route === "/v1/runs") return { body: { items: query.next === "p2" ? runs.slice(1) : [runs[0]], next: query.next === "p2" ? list.last : "p2" } };
    for (const id of [RUN, MID, OLD]) if (route === `/v1/runs/${id}/tree`) return { body: { item: trees[id] } };
    if (route === "/v1/cost") return { body: { rows: trees[query.run].agents.map((one) => ({ key: [{ by: "agent", agent: one.agent.id }, { by: "tier", tier: null }, { by: "model", model: "fake-model" }], amounts: { requests: 10, cost: { money: 20_000_000, unpriced: 1 } } })) } };
    if (route === "/v1/events" && query.kind === "workspace.recorded") return { body: { items: [read({ id: "e1", data: { workspace: SPACE, folder: "C:\\work\\wt-b08-invented\\ui", checkout: "C:\\work\\wt-b08-invented", repository: "C:\\work\\invented\\.git" } }), read({ id: "e3", data: { workspace: GONE, folder: "C:\\work\\wt-b10-gone", checkout: null, repository: null } })], next: null } };
    // In pages of six.
    if (route === "/v1/events" && query.kind === "model_request.completed") {
      const stray = [0, 10].map((n) => read({ id: `stray-${n}`, agent: "no-start", session: "s-top", at: new Date(START + n * MINUTE).toISOString(), data: {} }));
      // Newest first, behind one item that does not read.
      const all = [{ state: "unread", cursor: "c" }, ...(query.run === RUN ? stray : []).concat(trees[query.run].agents.flatMap((one) => worked(2, Date.parse(one.started_at)).map((when, n) => read({ id: `${one.agent.id}-${n}`, agent: one.agent.id, at: new Date(when).toISOString(), data: {} })))).reverse()];
      const from = Number(query.after ?? 0);
      return { body: { items: all.slice(from, from + 6), next: list.again ? "6" : from + 6 < all.length ? String(from + 6) : null } };
    }
    if (route === "/v1/events") return { body: { items: query.run === RUN ? [read({ id: "e2", agent: "w", data: { worker: { harness_id: "h-worker" } } })] : [], next: null } };
    if (route === "/v1/titles") return refused ? { status: 403, body: { error: "origin_refused", message: "invented" } } : { body: { items: [{ session: "s-top", title: "secret-title of B10", by: "harness" }] } };
    return undefined;
  });
  fs.writeFileSync(path.join(home, "api.json"), JSON.stringify({ api: 1, port: server.port, token: TOKEN, proof: KEY }));
  return { ...server, runs, list };
}

/** The pauses that a test takes at once: the program waits by the timer of the process. */
function pausesOf(/** @type {import("node:test").TestContext} */ t) {
  /** @type {number[]} */
  const pauses = [];
  t.mock.method(globalThis, "setTimeout", (/** @type {() => void} */ done, /** @type {number} */ ms) => {
    pauses.push(ms);
    setImmediate(done);
  });
  return pauses;
}

test("the_command_reads_by_get_with_a_pause_writes_nothing_and_names_numbers_and_blocks_alone", async (t) => {
  const pauses = pausesOf(t);
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "recount-measure-"));
  const server = await api(home);
  const page = path.join(home, "plan.md");
  const matches = path.join(home, "matches.json");
  fs.writeFileSync(page, PAGE);
  fs.writeFileSync(matches, JSON.stringify({ "h-worker": "B09" }));
  const before = fs.readdirSync(home).sort();
  const said = { out: "", err: "" };
  const io = { env: { HIVE_HOME: home }, userHome: home, out: (/** @type {string} */ s) => (said.out += s), err: (/** @type {string} */ s) => (said.err += s) };
  const call = async (/** @type {string[]} */ ...more) => {
    said.out = said.err = "";
    return main(["measure", "--project", "invented-project", "--plan", page, ...more], io);
  };
  try {
    assert.equal(await call(), EXIT.within, said.err);
    assert.deepEqual(pauses, server.asked.slice(1).map(() => PAUSE_MS), "a pause before each request but the first");
    assert.ok(!server.asked.some((one) => one.route === "/v1/titles" || one.query.kind === "agent.started"), "titles and ids are read only where they are asked for");
    assert.match(said.out, /\| B08 \| 2 \| 1 \| folder 1, parent 1 \| 4\.2 \|/);
    assert.match(said.out, /1 more workers have no start that Hive holds/);
    assert.match(said.out, /; 2 items of the log did not read/);
    assert.match(said.out, /\| no block \| 1 \| 2\.0 \| 32\.4 % \| at least \$20\.00 \|/);
    const text = said.out;

    assert.equal(await call("--format", "json", "--from", "2030-01-02", "--titles", "yes"), EXIT.within, said.err);
    const { measured } = JSON.parse(said.out);
    assert.deepEqual([measured.over.runs, measured.all.micros, measured.all.unpriced], [1, "40000000", 2], "the older run is left out");
    assert.ok(server.asked.some((one) => one.route === "/v1/titles"));
    for (const name of [...NAMES, PROJECT, RUN, SPACE]) assert.ok(!text.includes(name) && !said.out.includes(name), name);

    // Of the older run no repository is known, so it stays beside each that is asked for.
    assert.equal(await call("--format", "json", "--repository", "c:/work/invented/"), EXIT.within, said.err);
    const { over } = JSON.parse(said.out).measured;
    assert.deepEqual([over.runs, over.elsewhere, over.unplaced], [2, 0, { runs: 1, ms: 2 * HOUR, micros: "20000000" }]);
    assert.equal(await call("--format", "json", "--repository", "C:/work/other"), EXIT.outside, "no block was matched");
    assert.deepEqual([JSON.parse(said.out).measured.over.runs, JSON.parse(said.out).measured.over.elsewhere], [1, 1]);

    // What is finished comes to the proposal, and what was left out before the day too.
    assert.equal(await call("--format", "json", "--finished", "B09"), EXIT.within, said.err);
    assert.equal(JSON.parse(said.out).proposal.leftOut.B08, "not said to be finished");
    assert.equal(await call("--format", "json", "--finished", "B08"), EXIT.within, said.err);
    assert.deepEqual(JSON.parse(said.out).proposal.rests.blocks, ["B08"]);

    // The ticket of a run is read, and a run that is given twice counts once.
    server.runs[1].run.ticket = "#10";
    server.runs.push(server.runs[1]);
    assert.equal(await call("--format", "json"), EXIT.within, said.err);
    assert.deepEqual([JSON.parse(said.out).measured.blocks.B10.by, JSON.parse(said.out).measured.over.runs], [{ ticket: 1 }, 2]);

    // A run that was left out for its day may have held B08, though the first day that was read is not its.
    server.runs.splice(1, 2, { run: { id: MID, name: "between", ticket: null, started_at: "2030-01-03T09:00:00.000Z" } }, server.runs[1]);
    for (const [from, rests] of /** @type {[string, string[]][]} */ ([["2030-01-01", ["B08"]], ["2030-01-02", []]])) {
      assert.equal(await call("--format", "json", "--finished", "B08", "--from", from), EXIT.within, said.err);
      assert.deepEqual(JSON.parse(said.out).proposal.rests.blocks, rests, from);
    }

    // The folder of that run was gone when Hive recorded it: its name is no word for a block, a match is.
    assert.equal(await call("--format", "json", "--repository", "C:/work/invented"), EXIT.within, said.err);
    assert.deepEqual([Object.keys(JSON.parse(said.out).measured.blocks), JSON.parse(said.out).measured.over.unplaced.runs], [["B08"], 2]);
    fs.writeFileSync(matches, JSON.stringify({ "h-mid": "B10" }));
    assert.equal(await call("--format", "json", "--repository", "C:/work/invented", "--matches", matches), EXIT.within, said.err);
    assert.deepEqual(JSON.parse(said.out).measured.blocks.B10.by, { given: 1 });
    fs.writeFileSync(matches, JSON.stringify({ "h-worker": "B09" }));

    // A cursor that comes again leaves what stands behind it unread, so there is no figure.
    server.list.last = "p2";
    assert.equal(await call(), EXIT.unread);
    assert.match(said.err, /\/v1\/runs: the page repeats its cursor/);
    server.list.last = null;
    server.list.again = true;
    assert.equal(await call(), EXIT.unread);
    assert.match(said.err, /\/v1\/events: the page repeats its cursor/);
    server.list.again = false;

    // The given match makes the parent a coordinator of both.
    assert.equal(await call("--matches", matches), EXIT.within, said.err);
    assert.match(said.out, /\| B09 \| 1 \| 1 \| given 1 \| 2\.0 \| 0\.0 \| 2\.2 \|/);
    assert.deepEqual(fs.readdirSync(home).sort(), before, "nothing is written");
    assert.deepEqual([...new Set(server.asked.map((one) => one.method))], ["GET"]);
  } finally {
    await server.close();
    fs.rmSync(home, { recursive: true, force: true });
  }
});

test("a_wrong_call_a_refusal_and_a_file_that_does_not_read_are_said_without_a_name", async (t) => {
  pausesOf(t);
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "recount-measure-"));
  const page = path.join(home, "plan.md");
  fs.writeFileSync(page, PAGE);
  let err = "";
  const io = { env: { HIVE_HOME: home }, userHome: home, out: () => {}, err: (/** @type {string} */ s) => (err += s) };
  const call = (/** @type {string[]} */ ...more) => main(["measure", "--project", "invented-project", "--plan", page, ...more], io);
  assert.equal(await call(), EXIT.unread, "no daemon");
  const server = await api(home, true);
  try {
    for (const wrong of [["--from", "yesterday"], ["--titles", "no"], ["--finished", "8"], ["--pause", "long"], ["--format", "xml"]]) assert.equal(await call(...wrong), EXIT.usage, wrong.join(" "));
    err = "";
    assert.equal(await call("--titles", "yes"), EXIT.unread);
    assert.match(err, /\/v1\/titles: answered 403 origin_refused/);
    assert.equal(await call("--matches", page), EXIT.unread, "no object of matches");
    const matches = path.join(home, "matches.json");
    const asked = server.asked.length;
    for (const [given, why] of [
      ['{ "h-worker": "b9" }', /once, a block such as B08/],
      ['{ "h-worker": { "h-top": "B08" } }', /once, a block such as B08/],
      ['{ "h-worker": "B08", "h-worker": "B09" }', /once, a block such as B08/],
      ['{ "h-worker": null, "h-worker" : "B08" }', /once, a block such as B08/],
      ['{ "h-worker": "B77", "h-top": "B08" }', /1 of the given matches name a block that the plan does not hold/],
    ]) {
      fs.writeFileSync(matches, /** @type {string} */ (given));
      err = "";
      assert.equal(await call("--matches", matches), EXIT.unread, String(given));
      assert.match(err, /** @type {RegExp} */ (why));
    }
    err = "";
    assert.equal(await call("--finished", "B08,B77"), EXIT.usage);
    assert.match(err, /names 1 blocks that the plan does not hold/);
    assert.equal(server.asked.length, asked, "nothing is asked for a call that is refused");
    assert.equal(await main(["measure", "--project", "invented-other"], io), EXIT.unread);
    assert.ok(!err.includes(home) && !err.includes("invented-other"), err);
  } finally {
    await server.close();
    fs.rmSync(home, { recursive: true, force: true });
  }
});

test("the_name_of_a_model_that_could_hold_more_than_a_model_is_not_said", () => {
  const of = (/** @type {string | null} */ model) => worker("a", { used: [{ tier: null, model, micros: 1n, unpriced: 0, requests: 1 }] });
  const { models } = measure([run([of("fake-model-1.5"), of("C:/invented/person | x"), of(null)])], plan);
  assert.deepEqual(Object.keys(models), ["fake-model-1.5", "other", "unknown"]);
});

test("the_text_says_what_the_figures_rest_on", () => {
  const measured = measure([EARLIER, run([worker("a", { name: "b08-a" }), worker("lost", { hours: 0, requests: 10 })])], plan, { nowhere: "B08" }, { unread: 3, older: false, elsewhere: 0 });
  const text = says(measured, proposal(measured, plan, ["B08"]), plan);
  assert.match(text, /of 1 agents the time of a request is not held, so their time is not known in full; 3 items of the log did not read/);
  assert.match(text, /1 of the given matches name nothing that was read/);
  assert.match(text, /rest on 1 blocks with 4 planned units \(B08\)\. Of their hours and those of no block together 100\.0 % are theirs/);
});
