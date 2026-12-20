// The comparison: its share, its closed list of causes, each cause by its one test, and the verdict.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { BY_DESIGN, CAUSES, CENT, IN_FLIGHT_MS, compare, within } from "./compare.mjs";
import { requestOf } from "./hive.mjs";
import { readTable } from "./prices.mjs";
import { recount } from "./recount.mjs";

const KIT_TEXT = fs.readFileSync(new URL("./fixtures/kit-prices.toml", import.meta.url), "utf8");
const KIT = readTable(KIT_TEXT, "kit-prices.toml");
const T0 = "2030-01-09T10:00:00.000Z";
const later = (seconds) => new Date(Date.parse(T0) + seconds * 1000).toISOString();

/** A line of a transcript of one request of the invented model. */
function line({ request, session = "sess-a", time = T0, model = "fake-model", usage = {}, copyOf = null }) {
  return JSON.stringify({
    type: "assistant",
    sessionId: session,
    ...(copyOf ? { requestSessionId: copyOf } : {}),
    timestamp: time,
    requestId: request,
    message: { id: `msg-${request}`, model, usage: { input_tokens: 1000, output_tokens: 100, ...usage } },
  });
}

/** A file of the recount from its lines. */
const file = (name, ...lines) => ({ file: { path: name, kind: "session", session: name, worker: null }, text: lines.map((l) => `${l}\n`).join("") });

/** An event `model_request.completed` as the API gives one. */
function event({ request, id = `ev-${request}`, agent = "agent-a", source = "transcript_import", time = T0, model = "fake-model", input = 1000, output = 100, conditions = [], uses = [], unreported = false }) {
  return {
    id,
    at: time,
    source,
    agent,
    session: "s-1",
    kind: "model_request.completed",
    data: { harness_id: request, model, tokens: { input, output, cache_read: 0, cache_write: [] }, billing: { conditions, uses, ...(unreported ? { uses_unreported: true } : {}) } },
  };
}

/** A side of Hive from events, a run that ended, and no cost table. */
const side = (events, more = {}) => ({ run: { end: { at: later(3600) } }, agents: [], sessions: [], cost: null, requests: events.map(requestOf), unread: 0, build: "0.0.0", ...more });

/** The causes of a comparison, in the order of their differences. */
const causes = (comparison) => comparison.differences.map((d) => d.cause);

test("within_is_less_than_two_in_a_hundred_and_nothing_agrees_only_with_nothing", () => {
  assert.equal(within(101n, 100n), true);
  assert.equal(within(98n, 100n), false);
  assert.equal(within(102n, 100n), false);
  assert.equal(within(1_019_999n, 1_000_000n), true);
  assert.equal(within(0n, 0n), true);
  assert.equal(within(1n, 0n), false);
});

test("the_list_of_causes_is_closed_each_named_once_and_unexplained_is_never_by_design", () => {
  assert.equal(new Set(CAUSES).size, CAUSES.length);
  assert.deepEqual([...BY_DESIGN].sort(), ["in_flight", "side_request"]);
  assert.equal(CAUSES.at(-1), "unexplained");
  assert.equal(CENT, 10_000n);
});

/** The causes that the tests below gave. */
const GIVEN = new Set();
const gives = (comparison, expected) => {
  assert.deepEqual(causes(comparison), expected);
  for (const cause of expected) {
    assert.ok(CAUSES.includes(cause), cause);
    GIVEN.add(cause);
  }
};

test("a_request_held_alike_by_both_sides_is_no_difference", () => {
  const c = compare(recount([file("a", line({ request: "r1" }))], KIT), side([event({ request: "r1" })]), KIT);
  gives(c, []);
  assert.equal(c.verdict, "within");
  assert.equal(c.total.held.micros, 1500n);
  assert.equal(c.total.recount.micros, 1500n);
});

test("each_cause_is_given_by_its_one_test", () => {
  const r1 = line({ request: "r1" });
  // A side request is priced from Hive's tokens and added to the recount.
  const sided = compare(recount([file("a", r1)], KIT), side([event({ request: "r1" }), event({ request: "t1", source: "telemetry" })]), KIT);
  gives(sided, ["side_request"]);
  assert.equal(sided.total.recount.micros, 3000n);
  // The transcripts alone are kept beside, without the side request (D3).
  assert.equal(sided.transcripts.micros, 1500n);
  assert.equal(sided.transcripts.requests, 1);
  // A live run holds its newest requests as in flight, on either side.
  const live = { run: { end: null } };
  gives(compare(recount([file("a", r1, line({ request: "r2", time: later(60) }))], KIT), side([event({ request: "r1" })], live), KIT), ["in_flight"]);
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1" }), event({ request: "r3", time: later(IN_FLIGHT_MS / 1000 - 1) })], live), KIT), ["in_flight"]);
  // A request that the recount set aside as a copy of a fork, and that Hive holds.
  gives(compare(recount([file("a", r1, line({ request: "r0", copyOf: "sess-z" }))], KIT), side([event({ request: "r1" }), event({ request: "r0" })]), KIT), ["copied_in_hive"]);
  // A further event of one request.
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1" }), event({ request: "r1", id: "ev-again", source: "hook" })]), KIT), ["twice_in_hive"]);
  // A request of Hive alone, from a source that is no telemetry.
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1" }), event({ request: "r9" })]), KIT), ["only_in_hive"]);
  // The recount alone, in a file of which Hive holds another request, and in one of which it holds none.
  gives(compare(recount([file("a", r1, line({ request: "r2" })), file("b", line({ request: "r3", session: "b" }))], KIT), side([event({ request: "r1" })]), KIT), ["only_in_recount", "not_in_run"]);
  // Both hold it, and a part differs.
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1", model: "haiku-5.5" })]), KIT), ["model_differs"]);
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1", output: 101 })]), KIT), ["tokens_differ"]);
  const searched = readTable(`${KIT_TEXT}\n[[use]]\nunit = "web_search_requests"\nfrom = 2000-01-01\nper_million = "10000"\n`, "searched.toml");
  gives(compare(recount([file("a", r1)], searched), side([event({ request: "r1", uses: [{ unit: "web_search_requests", count: 1 }] })]), searched), ["billing_differs"]);
  // Hive gives the requests of one file to two agents.
  gives(compare(recount([file("a", r1, line({ request: "r2" }))], KIT), side([event({ request: "r1" }), event({ request: "r2", agent: "agent-b" })]), KIT), ["agent_differs"]);
  // A setting of the transcript that the table does not name: the recount cannot price it (D11).
  const geo = readTable(`neutral = { inference_geo = "global" }\n${KIT_TEXT}`, "geo.toml");
  const elsewhere = line({ request: "r1", usage: { inference_geo: "elsewhere" } });
  const unpriced = compare(recount([file("a", elsewhere)], geo), side([event({ request: "r1" })]), geo);
  gives(unpriced, ["unpriced_in_recount"]);
  assert.equal(unpriced.verdict, "outside");
  // A condition of Hive's billing that the table does not name: the recount cannot price Hive's.
  gives(compare(recount([file("a", r1)], KIT), side([event({ request: "r1", conditions: [{ name: "batch", setting: "yes" }] })]), KIT), ["unpriced_in_hive"]);
  // Hive's cost table against its own events, priced by the recount.
  const amounts = (money) => ({ requests: 1, cost: { money, unpriced: 0 }, tokens: { input: 1000, output: 100, cache_read: 0, cache_write: [] }, cold_starts: 0, cold_start_cost: { money: 0, unpriced: 0 } });
  const cost = { total: amounts(1600), rows: [{ key: [{ by: "agent", agent: "agent-a" }, { by: "model", model: "fake-model" }], amounts: amounts(1600) }] };
  const priced = compare(recount([file("a", r1)], KIT), side([event({ request: "r1" })], { cost }), KIT);
  gives(priced, ["pricing", "pricing"]);
  assert.equal(priced.verdict, "outside");
  // A request held alike and priced otherwise: the table changes its price between the two times.
  const moved = readTable(`${KIT_TEXT}\n[[model]]\nnames = ["moving"]\nwindow = 1\n[[model.price]]\nfrom = 2030-01-01\ninput = "1"\noutput = "5"\n[[model.price]]\nfrom = 2030-01-10\ninput = "2"\noutput = "5"\n`, "moved.toml");
  const before = line({ request: "r1", model: "moving", time: "2030-01-09T23:59:00.000Z" });
  const unexplained = compare(recount([file("a", before)], moved), side([event({ request: "r1", model: "moving", time: "2030-01-10T00:01:00.000Z" })]), moved);
  gives(unexplained, ["unexplained"]);
  assert.equal(unexplained.verdict, "unexplained");
});

test("a_difference_moves_held_against_recount_and_the_moves_make_the_gap", () => {
  const c = compare(recount([file("a", line({ request: "r1" }), line({ request: "r2" }))], KIT), side([event({ request: "r1", output: 300 })]), KIT);
  assert.deepEqual(causes(c), ["tokens_differ", "only_in_recount"]);
  const moved = c.differences.reduce((s, d) => s + d.moves, 0n);
  assert.equal(moved, c.total.held.micros - c.total.recount.micros);
  assert.equal(c.byCause.tokens_differ.micros, 1000n);
});

test("the_verdict_is_within_outside_or_unexplained_by_its_three_rules", () => {
  // Fifty requests alike and one more in the recount: under 2 % of the money, and within.
  const lines = Array.from({ length: 60 }, (_, n) => line({ request: `r${n}` }));
  const events = Array.from({ length: 59 }, (_, n) => event({ request: `r${n}` }));
  const near = compare(recount([file("a", ...lines)], KIT), side(events), KIT);
  assert.deepEqual(causes(near), ["only_in_recount"]);
  assert.equal(near.verdict, "within");
  // One request in two is outside, though explained.
  const far = compare(recount([file("a", line({ request: "r1" }), line({ request: "r2" }))], KIT), side([event({ request: "r1" })]), KIT);
  assert.equal(far.verdict, "outside");
});

test("a_row_within_one_cent_agrees_whatever_its_share", () => {
  // Two agents: one of a hundred requests, one of a single request that Hive does not hold. The
  // second row differs wholly, by 1,500 micro-dollars, which is under a cent.
  const lines = Array.from({ length: 100 }, (_, n) => line({ request: `r${n}` }));
  const c = compare(recount([file("a", ...lines), file("b", line({ request: "x", session: "b" }))], KIT), side(lines.map((_, n) => event({ request: `r${n}` }))), KIT);
  assert.deepEqual(causes(c), ["not_in_run"]);
  assert.equal(c.byAgent.find((row) => row.key === "").within, true);
  assert.equal(c.verdict, "within");
});

test("by_class_holds_the_tokens_of_each_side_and_the_money_of_each_class", () => {
  const c = compare(recount([file("a", line({ request: "r1", usage: { cache_read_input_tokens: 2000, cache_creation: { ephemeral_5m_input_tokens: 400 }, cache_creation_input_tokens: 400 } }))], KIT), side([event({ request: "r1" })]), KIT);
  assert.deepEqual(
    c.byClass.map((row) => [row.key, row.held, row.recount, row.recountMicros]),
    [
      ["input", 1000, 1000, 1000n],
      ["output", 100, 100, 500n],
      ["cache_read", 0, 2000, 200n],
      ["cache_write:300000", 0, 400, 500n],
    ],
  );
  assert.equal(c.total.within, false);
});

test("a_request_of_telemetry_is_a_side_request_only_for_an_agent_and_a_session_that_the_recount_read", () => {
  // The root's transcript is read; a worker's is not, and Hive holds the worker's request, worth
  // fifty times the root's, from telemetry. It is Hive's alone, and the run is outside.
  const worker = event({ request: "w1", agent: "agent-w", source: "telemetry", input: 50_000, output: 5_000 });
  const c = compare(recount([file("a", line({ request: "r1" }))], KIT), side([event({ request: "r1" }), { ...worker, session: "s-2" }]), KIT);
  gives(c, ["only_in_hive"]);
  assert.equal(c.total.recount.micros, 1500n);
  assert.equal(c.total.held.micros, 76_500n);
  assert.equal(c.verdict, "outside");
  // The agent alone is not enough: a session of the root's agent that the recount did not read.
  const other = compare(recount([file("a", line({ request: "r1" }))], KIT), side([event({ request: "r1" }), { ...event({ request: "t1", source: "telemetry" }), session: "s-9" }]), KIT);
  gives(other, ["only_in_hive"]);
  // Nor the session alone: another agent of the session that the recount read.
  const agent = compare(recount([file("a", line({ request: "r1" }))], KIT), side([event({ request: "r1" }), event({ request: "t1", agent: "agent-w", source: "telemetry" })]), KIT);
  gives(agent, ["only_in_hive"]);
});

test("a_request_on_one_side_of_a_live_run_is_in_flight_only_within_five_minutes_of_the_newest", () => {
  const live = { run: { end: null } };
  const newest = later(IN_FLIGHT_MS / 1000 + 100);
  const run = recount([file("a", line({ request: "r1" }), line({ request: "r2" }), line({ request: "r5", time: newest }))], KIT);
  const c = compare(run, side([event({ request: "r1" }), event({ request: "r5", time: newest })], live), KIT);
  gives(c, ["only_in_recount"]);
  // Hive's side alike: a request of Hive alone, older than five minutes, is no request in flight.
  const hive = compare(recount([file("a", line({ request: "r1" }), line({ request: "r5", time: newest }))], KIT), side([event({ request: "r1" }), event({ request: "r9" }), event({ request: "r5", time: newest })], live), KIT);
  gives(hive, ["only_in_hive"]);
});

test("the_window_of_in_flight_is_five_minutes_and_a_request_of_exactly_five_minutes_before_the_newest_is_outside_it", () => {
  assert.equal(IN_FLIGHT_MS, 300_000);
  const live = { run: { end: null } };
  // Written in seconds, not from the constant: the newest request at 1000 s, Hive alone holding r9.
  const run = recount([file("a", line({ request: "r1", time: later(1000) }))], KIT);
  const at = (seconds) => compare(run, side([event({ request: "r1", time: later(1000) }), event({ request: "r9", time: later(seconds) })], live), KIT);
  gives(at(701), ["in_flight"]);
  gives(at(700), ["only_in_hive"]);
  gives(at(400), ["only_in_hive"]);
});

test("a_request_of_telemetry_that_the_recount_set_aside_as_a_copy_is_no_side_request", () => {
  const run = recount([file("a", line({ request: "r1" }), line({ request: "r0", copyOf: "sess-z" }))], KIT);
  const c = compare(run, side([event({ request: "r1" }), event({ request: "r0", source: "telemetry" })]), KIT);
  gives(c, ["copied_in_hive"]);
  assert.equal(c.total.recount.micros, 1500n);
});

test("the_causes_of_each_row_by_agent_make_its_gap_or_the_row_is_unexplained", () => {
  // Hive gives one request of a file to no agent and the rest to an agent; the recount counts the
  // file for that agent. The two rows' gaps are made by no cause.
  const run = recount([file("a", line({ request: "r1" }), line({ request: "r2" }), line({ request: "r3" }))], KIT);
  const c = compare(run, side([event({ request: "r1", agent: null }), event({ request: "r2", agent: "agent-b" }), event({ request: "r3", agent: "agent-b" })]), KIT);
  gives(c, ["agent_differs", "unexplained", "unexplained"]);
  assert.deepEqual(
    c.differences.filter((d) => d.cause === "unexplained").map((d) => [d.agent, d.worth]),
    [
      [null, 1500n],
      ["agent-b", 1500n],
    ],
  );
  assert.equal(c.verdict, "unexplained");
});

test("a_row_by_model_outside_makes_the_run_outside_though_the_total_and_the_agents_are_within", () => {
  // A hundred requests of a dollar each, alike; one of another model that Hive does not hold, worth
  // two cents, under 2 % of the run and of its agent, and all of its model's row.
  const big = Array.from({ length: 100 }, (_, n) => line({ request: `r${n}`, usage: { input_tokens: 1_000_000, output_tokens: 0 } }));
  const small = line({ request: "rs", model: "sonnet-5.5", usage: { input_tokens: 6_000, output_tokens: 0 } });
  const events = Array.from({ length: 100 }, (_, n) => event({ request: `r${n}`, input: 1_000_000, output: 0 }));
  const c = compare(recount([file("a", ...big, small)], KIT), side(events), KIT);
  gives(c, ["only_in_recount"]);
  assert.equal(c.total.within, true);
  assert.ok(c.byAgent.every((row) => row.within));
  assert.deepEqual(
    c.byModel.map((row) => [row.key, row.within]),
    [
      ["fake-model", true],
      ["sonnet-5.5", false],
    ],
  );
  assert.equal(c.verdict, "outside");
});

test("a_class_of_tokens_outside_makes_the_run_outside_though_the_money_agrees", () => {
  // Cache reads at no price: the recount reads cache reads that Hive does not hold, the money is the
  // same on both sides, and the class of cache reads is outside.
  const free = readTable(`as_of = 2030-01-01\n[[model]]\nnames = ["free-reads"]\n[[model.price]]\nfrom = 2000-01-01\ninput = "1"\noutput = "5"\ncache_read = "0"\n`, "free.toml");
  const c = compare(recount([file("a", line({ request: "r1", model: "free-reads", usage: { cache_read_input_tokens: 5_000 } }))], free), side([event({ request: "r1", model: "free-reads" })]), free);
  gives(c, ["tokens_differ"]);
  assert.equal(c.total.held.micros, c.total.recount.micros);
  assert.ok(c.byAgent.every((row) => row.within) && c.byModel.every((row) => row.within));
  assert.equal(c.byClass.find((row) => row.key === "cache_read").within, false);
  assert.equal(c.verdict, "outside");
});

test("a_comparison_of_nothing_says_so_and_is_never_within", () => {
  // No request on either side.
  const empty = compare(recount([], KIT), side([]), KIT);
  assert.equal(empty.verdict, "nothing_compared");
  // Every request of unknown cost on both sides, alike: no money was compared.
  const unknown = compare(recount([file("a", line({ request: "r1", model: "unlisted" }))], KIT), side([event({ request: "r1", model: "unlisted" })]), KIT);
  assert.deepEqual(causes(unknown), []);
  assert.equal(unknown.verdict, "nothing_compared");
  // One request of known cost is something compared.
  const one = compare(recount([file("a", line({ request: "r1", model: "unlisted" }), line({ request: "r2" }))], KIT), side([event({ request: "r1", model: "unlisted" }), event({ request: "r2" })]), KIT);
  assert.equal(one.verdict, "within");
});

test("an_event_that_does_not_read_as_a_request_is_a_request_of_unknown_cost", () => {
  const c = compare(recount([file("a", line({ request: "r1" }))], KIT), side([event({ request: "r1" })], { unread: 2 }), KIT);
  assert.deepEqual([c.total.held.requests, c.total.held.unpriced, c.total.held.micros], [3, 2, 1500n]);
});

test("every_cause_of_the_list_is_given_by_a_test_above", () => {
  assert.deepEqual([...GIVEN].sort(), [...CAUSES].sort());
});
