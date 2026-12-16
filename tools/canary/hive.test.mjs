// Tests of the commands of Hive that the canary runs. Run: node --test tools/canary/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { commands, setupStaysOnTheBench, scrub, costOf, checkOf, SCRUB_VARIABLES, PROJECT } from "./hive.mjs";
import { PROJECT as BENCH_PROJECT } from "./bench.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const recorded = (/** @type {string} */ name) => fs.readFileSync(path.join(here, "fixtures", "cost", name), "utf8");

test("setup names the bench's profile, and a setup without it is refused", () => {
  const all = commands({ hive: "hive", profile: "/s/profile", port: 1, workspace: "/s/workspace", transcripts: "/s/t" });
  assert.ok(setupStaysOnTheBench(all.setup.args, "/s/profile"));
  assert.ok(!setupStaysOnTheBench(["setup", "claude"], "/s/profile"));
  assert.ok(!setupStaysOnTheBench(["setup", "claude", "--config-dir", "/elsewhere"], "/s/profile"));
  assert.ok(!setupStaysOnTheBench(["setup", "claude", "--config-dir", "/s/profile", "--config-dir", "/elsewhere"], "/s/profile"));
});

test("the scrub is the adapter's own test, named exactly, with the recording and the fixture in its environment", () => {
  const { command, env } = scrub({ cargo: "cargo", recording: "/s/recording", fixture: "/s/fixture" });
  assert.deepEqual(command.args.slice(-3), ["--", "--exact", "a_canary_recording_becomes_its_fixture"]);
  assert.deepEqual(env, { [SCRUB_VARIABLES.recording]: "/s/recording", [SCRUB_VARIABLES.fixture]: "/s/fixture" });
});

test("Hive's totals are read from a recorded answer of GET /v1/cost, by project", () => {
  assert.equal(PROJECT, BENCH_PROJECT.name, "the project of the cost is the bench's");
  assert.deepEqual(costOf(JSON.parse(recorded("filed.json"))), {
    money: 41_250,
    unpriced: false,
    elsewhere: 0,
    requests: 7,
    totals: { money: 41_250, requests: 7, input: 2150, output: 1840, cacheRead: 61_200, cacheWrite: 10_000 },
  });
  const elsewhere = costOf(JSON.parse(recorded("elsewhere.json")));
  assert.deepEqual([elsewhere.money, elsewhere.unpriced, elsewhere.elsewhere, elsewhere.requests], [30_000, true, 11_250, 5], "a cost filed under another project, and one not priced, are both seen");
  assert.equal(elsewhere.totals.cacheWrite, 8000);
  assert.deepEqual(costOf(JSON.parse(recorded("empty.json"))), { money: 0, unpriced: false, elsewhere: 0, requests: 0, totals: { money: 0, requests: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 } }, "a table without the project's row filed nothing under it");
  assert.equal(costOf(JSON.parse(recorded("elsewhere.json")), "01938000-0000-7000-8000-00000000b00c").money, 11_250);
  const filed = JSON.parse(recorded("filed.json"));
  assert.throws(() => costOf({ ...filed, by: ["day"] }), /no cost table by project/);
  assert.throws(() => costOf({ ...filed, rows: [...filed.rows, filed.rows[0]] }), /in two rows/);
  assert.throws(() => costOf({ ...filed, total: { ...filed.total, cost: { money: 1.5, unpriced: 0 } } }), /no amounts of a cost table in its total/);
  assert.throws(() => costOf({ ...filed, rows: [{ ...filed.rows[0], amounts: { ...filed.rows[0].amounts, tokens: { ...filed.rows[0].amounts.tokens, cache_write: [{ lifetime: 300000 }] } } }] }), /in the row of the project/);
  assert.throws(() => costOf("Internal Server Error"), /no cost table/);
});

test("the check of Hive is read from what hive import check printed, shapes and counts alone", () => {
  assert.deepEqual(checkOf(recorded("check-passed.txt"), 0), { passed: true, unknown: [] });
  assert.deepEqual(checkOf(recorded("check-unknown.txt"), 1), {
    passed: false,
    unknown: [
      { shape: "system/a_new_note", count: 5 },
      { shape: "a-kind-whose-name-is-longer-than-its-column", count: 2 },
      { shape: "no line", count: 1 },
    ],
  });
  assert.deepEqual(checkOf(recorded("check-passed.txt").replaceAll("\n", "\r\n"), 0), { passed: true, unknown: [] }, "the line ends of Windows");
  assert.deepEqual(checkOf("", 2), { passed: false, unknown: [] }, "a folder that could not be read");
  assert.deepEqual(checkOf(recorded("check-passed.txt"), null), { passed: false, unknown: [] }, "a check that was ended");
});
