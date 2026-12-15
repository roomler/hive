// The money, the reader of TOML and the price table, each rule of `docs/concepts/cost.md` once.

import { test } from "node:test";
import assert from "node:assert/strict";
import { PER_MICRO, roundOnce } from "./money.mjs";
import { LocalDate } from "./toml.mjs";
import { promptOf } from "./prices.mjs";

test("a_request_is_rounded_once_and_a_half_goes_up", () => {
  assert.equal(roundOnce(0n), 0n);
  assert.equal(roundOnce(PER_MICRO / 2n - 1n), 0n);
  assert.equal(roundOnce(PER_MICRO / 2n), 1n);
  assert.equal(roundOnce(3n * PER_MICRO), 3n);
  // Five cache reads of the kit's small model and two cache writes: 0.5 and 2.5 micro-dollars.
  // Rounded once they are 3; rounded by class they would be 4.
  assert.equal(roundOnce(500_000n + 2_500_000n), 3n);
});

test("a_day_of_the_table_starts_at_midnight_utc", () => {
  assert.equal(new LocalDate("2030-01-09").ms(), Date.UTC(2030, 0, 9));
});

test("the_prompt_holds_input_cache_reads_and_every_cache_write", () => {
  assert.equal(promptOf({ input: 1, output: 1000, cacheRead: 20, cacheWrite: { 300000: 300, 3600000: 4000 } }), 4321);
});

test.todo("a_price_is_a_whole_number_of_micro_dollars_per_million_and_more_places_are_refused");
test.todo("the_reader_takes_the_shipped_table_and_refuses_what_toml_refuses");
test.todo("a_key_given_twice_in_one_table_is_refused_with_its_line");
test.todo("a_row_holds_from_its_day_until_a_later_row_of_its_key");
test.todo("of_the_fitting_rows_the_most_specific_prices_and_two_alike_are_unknown");
test.todo("a_threshold_prices_only_a_prompt_above_it");
test.todo("a_condition_that_is_not_neutral_needs_a_row_that_names_it");
test.todo("a_field_that_the_table_does_not_name_is_no_condition");
test.todo("a_class_with_no_tokens_costs_nothing_priced_or_not");
test.todo("a_use_is_priced_per_million_and_an_unpriced_unit_is_unknown");
test.todo("the_home_table_holds_from_its_first_day_and_the_shipped_rows_before_it");
test.todo("a_model_that_no_row_names_is_unknown_and_never_free");
