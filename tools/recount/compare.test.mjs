// Hive's side, the comparison, the shape, the published table and the command line, against
// answers of the API as the developer records them in `fixtures/api/`.

import { test } from "node:test";
import assert from "node:assert/strict";
import { BY_DESIGN, CAUSES, CENT, within } from "./compare.mjs";
import { HOURS, WORKERS } from "./shape.mjs";
import { EXIT, main, parse } from "./main.mjs";

test("within_is_less_than_two_in_a_hundred_and_nothing_agrees_only_with_nothing", () => {
  assert.equal(within(101n, 100n), true);
  assert.equal(within(98n, 100n), false);
  assert.equal(within(102n, 100n), false);
  assert.equal(within(1_019_999n, 1_000_000n), true);
  assert.equal(within(0n, 0n), true);
  assert.equal(within(1n, 0n), false);
});

test("every_cause_is_named_once_and_unexplained_is_never_by_design", () => {
  assert.equal(new Set(CAUSES).size, CAUSES.length);
  for (const cause of BY_DESIGN) assert.ok(CAUSES.includes(cause), cause);
  assert.ok(!BY_DESIGN.has("unexplained"));
  assert.equal(CAUSES.at(-1), "unexplained");
  assert.equal(CENT, 10_000n);
});

test("the_run_of_the_acceptance_is_twelve_hours_and_thirty_workers", () => {
  assert.equal(HOURS, 12);
  assert.equal(WORKERS, 30);
});

test("a_wrong_call_exits_two", async () => {
  assert.deepEqual(parse(["compare", "--run", "r"]).flags, { run: ["r"] });
  assert.equal(parse(["nothing"]).command, null);
  const said = [];
  const io = { env: {}, userHome: "/home/invented", out: () => {}, err: (s) => said.push(s) };
  assert.equal(await main(["compare", "--run"], io), EXIT.usage);
  assert.match(said.join(""), /^Usage:/);
});

test.todo("the_door_is_taken_only_from_a_plain_file_of_the_user_and_never_a_link");
test.todo("every_request_goes_to_loopback_with_the_token_and_a_bound");
test.todo("the_events_are_read_page_by_page_to_the_end");
test.todo("an_event_that_is_no_request_is_counted_and_not_read");
test.todo("a_request_held_alike_by_both_sides_is_no_difference");
test.todo("a_side_request_is_priced_from_the_tokens_that_hive_holds_and_added");
test.todo("each_cause_is_given_by_its_one_test");
test.todo("a_file_whose_requests_hive_gives_to_two_agents_is_agent_differs");
test.todo("pricing_is_what_remains_between_hive_and_held");
test.todo("a_live_run_holds_the_newest_requests_as_in_flight");
test.todo("the_verdict_is_within_outside_or_unexplained_by_its_three_rules");
test.todo("a_row_within_one_cent_agrees_whatever_its_share");
test.todo("the_shape_counts_both_sides");
test.todo("the_published_table_holds_numbers_models_versions_and_ordinals");
test.todo("the_gate_fails_on_every_name_id_and_path_that_the_run_read");
test.todo("a_failing_gate_writes_nothing");
test.todo("each_comparison_gets_a_new_folder_under_the_home");
test.todo("compare_exits_zero_one_or_three_by_its_verdict");
