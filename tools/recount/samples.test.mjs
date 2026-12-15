// End to end: the recount against Hive on every sample log of the test kit.
//
// For each log under `crates/hive-testkit/logs/` that holds requests, the events up to its last
// checkpoint become transcripts, one file for each session, a request written over one to three
// lines by the number of its sources. The recount reads them with `fixtures/kit-prices.toml` and is
// held to the views of that checkpoint: the requests and tokens of each session, and the money of
// `cost_lines` by session and by model, exactly. A log is read as data, never as code of Hive.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

const LOGS = new URL("../../crates/hive-testkit/logs/", import.meta.url);

/** The sample logs, by the name of their folder. */
const logs = fs
  .readdirSync(LOGS, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();

test("the_sample_logs_are_there_each_with_its_events_and_its_views", () => {
  assert.ok(logs.length > 0);
  for (const log of logs) {
    assert.ok(fs.existsSync(new URL(`${log}/events.jsonl`, LOGS)), log);
    assert.ok(fs.existsSync(new URL(`${log}/views.json`, LOGS)), log);
  }
});

for (const log of logs) test.todo(`the_sample_${log}_costs_what_its_views_say`);
