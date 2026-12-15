// The measurement for the re-basing of the plan.

import { test } from "node:test";
import assert from "node:assert/strict";
import { blockOf } from "./measure.mjs";

test("a_session_belongs_to_the_block_its_first_prompt_names_first", () => {
  assert.deepEqual(blockOf("Build B27 from its ticket, then B28"), { block: "B27", fix: false });
  assert.deepEqual(blockOf("work in b30-lane-a"), { block: "B30", fix: false });
  assert.deepEqual(blockOf("B26 fix: B13 takes the last line of a request"), { block: "B26", fix: true });
  assert.equal(blockOf("look at the cockpit"), null);
  assert.equal(blockOf("B260 is no block"), null);
});

test.todo("an_agent_hour_is_model_and_tool_time_and_waiting_is_not");
test.todo("the_coordinator_is_spread_over_the_blocks_in_the_share_of_their_own");
test.todo("a_fix_of_the_acceptance_counts_to_b26_with_the_block_it_fixed");
test.todo("the_tier_is_the_run_s_and_else_the_model_s");
test.todo("the_proposal_names_numbers_and_blocks_and_nothing_else");
