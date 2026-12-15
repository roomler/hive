// The transcripts, the files of a run, and the recount of the invented run in `fixtures/projects/`.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { nothing } from "./recount.mjs";
import { ENDING, WORKERS, WORKER_START } from "./files.mjs";

const EXPECTED = JSON.parse(fs.readFileSync(new URL("./fixtures/projects/expected.json", import.meta.url), "utf8"));

test("nothing_is_amounts_of_zero", () => {
  const none = nothing();
  assert.equal(none.requests, 0);
  assert.equal(none.micros, 0n);
  assert.deepEqual(none.tokens.cacheWrite, {});
});

test("the_fixture_names_its_files_as_the_harness_does", () => {
  for (const file of Object.keys(EXPECTED.files)) {
    assert.ok(file.endsWith(ENDING), file);
    if (file.includes("/")) assert.ok(file.includes(`/${WORKERS}/${WORKER_START}`), file);
  }
});

test.todo("a_request_over_several_lines_counts_once_with_the_usage_of_its_last_line");
test.todo("lines_of_one_request_that_state_different_usage_are_counted");
test.todo("a_synthetic_line_and_an_error_line_are_set_aside_and_counted");
test.todo("a_line_that_copies_another_session_is_set_aside_by_its_request");
test.todo("cache_writes_are_split_by_lifetime_and_a_total_without_a_split_is_five_minutes");
test.todo("iterations_that_differ_from_the_usage_are_counted_and_the_usage_is_taken");
test.todo("a_last_line_without_its_end_waits_and_a_line_ending_in_cr_lf_reads");
test.todo("every_type_of_line_is_counted_and_nothing_is_dropped_without_a_count");
test.todo("the_files_of_a_session_are_its_own_and_its_workers_and_no_other");
test.todo("a_link_and_a_file_of_another_ending_are_not_followed");
test.todo("a_session_found_twice_or_not_at_all_is_said");
test.todo("a_request_in_two_files_counts_once_in_the_earlier_file");
test.todo("the_invented_run_recounts_to_its_expected_totals");
test.todo("a_recorded_transcript_of_the_adapter_recounts_without_an_unknown_shape");
