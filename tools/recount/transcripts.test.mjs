// End to end: the recount against Hive on every recorded transcript of the adapter.
//
// Each fixture under `crates/hive-claude/fixtures/transcripts/` is a transcript of Claude Code that
// entered the repository through the scrubber, beside the events that Hive's tests record for its
// import, `<name>.expected.jsonl`. The test lays each fixture out as the harness does, under a
// folder of projects of its own in a temporary folder (`layout.json` names the place of each, the
// worker of `i1-sitting` in the folder of its session), finds its files as the command line does,
// recounts them with the shipped price table, and compares the recount with the requests of those
// events, priced by the recount. Every difference has its cause.
//
// The scrubber writes every text that its rules do not keep anew, the setting of `inference_geo`
// among them. So a request of a fixture bills under a setting that the shipped table neither
// prices nor names neutral, which Hive's billing leaves out (decision D11 of #26): with the shipped
// table each request is `unpriced_in_recount` and nothing else. With a table of the home that names
// the scrubbed setting neutral, as a person's table may, the two sides agree to the micro-dollar by
// agent, by model and by class.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compare } from "./compare.mjs";
import { filesOf, findSessions, readAll } from "./files.mjs";
import { requestOf } from "./hive.mjs";
import { laidOver, readTable } from "./prices.mjs";
import { recount } from "./recount.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const RECORDED = path.join(HERE, "../../crates/hive-claude/fixtures/transcripts");
const SHIPPED = readTable(fs.readFileSync(path.join(HERE, "../../crates/hive-registry/src/kinds/prices/shipped.toml"), "utf8"), "shipped.toml");

/** Each fixture by its name under the folder of recordings, with the place that the layout gives it. */
const fixtures = fs
  .readdirSync(RECORDED, { recursive: true })
  .map((name) => String(name).split(path.sep).join("/"))
  .filter((name) => name.endsWith("/transcript.jsonl"))
  .map((name) => name.slice(0, -"/transcript.jsonl".length))
  .sort();

/** The place of a fixture under the folder of a project, as `layout.json` beside it names it. */
function placeOf(fixture) {
  const layoutFile = path.join(RECORDED, path.dirname(fixture), "layout.json");
  const layout = fs.existsSync(layoutFile) ? JSON.parse(fs.readFileSync(layoutFile, "utf8")) : {};
  const named = layout[path.basename(fixture)];
  if (typeof named === "string") return named;
  // A fixture that no layout names is the file of its session, named by the session of its lines.
  const first = fs
    .readFileSync(path.join(RECORDED, fixture, "transcript.jsonl"), "utf8")
    .split("\n")
    .map((l) => (l.trim() ? JSON.parse(l) : {}))
    .find((entry) => typeof entry.sessionId === "string");
  return `${first.sessionId}.jsonl`;
}

/** The runs: each fixture alone, but a worker, which runs with the session whose folder holds it. */
const runs = (() => {
  const places = new Map(fixtures.map((f) => [f, placeOf(f)]));
  /** @type {Map<string, string[]>} */
  const byRoot = new Map();
  for (const [fixture, place] of places) {
    // A worker's place is `<session>/subagents/agent-<id>.jsonl`: its run is that of the fixture
    // beside it whose place is `<session>.jsonl`.
    const session = place.includes("/") ? `${place.split("/")[0]}.jsonl` : null;
    const root = session === null ? fixture : fixtures.find((f) => path.dirname(f) === path.dirname(fixture) && places.get(f) === session);
    assert.ok(root, `${fixture}: the session of a worker is a fixture beside it`);
    byRoot.set(root, [...(byRoot.get(root) ?? []), fixture]);
  }
  return [...byRoot].map(([root, members]) => ({ root, members: members.sort(), places }));
})();

/**
 * The recount of a run laid out under a folder of projects of its own, and Hive's side of it.
 * @param {{ root: string, members: string[], places: Map<string, string> }} run
 * @param {import("./prices.mjs").Table} table
 */
function play(run, table) {
  const projects = fs.mkdtempSync(path.join(os.tmpdir(), "recount-"));
  try {
    const project = path.join(projects, "invented-project");
    for (const fixture of run.members) {
      const at = path.join(project, ...(/** @type {string} */ (run.places.get(fixture))).split("/"));
      fs.mkdirSync(path.dirname(at), { recursive: true });
      fs.copyFileSync(path.join(RECORDED, fixture, "transcript.jsonl"), at);
    }
    const session = path.basename(/** @type {string} */ (run.places.get(run.root)), ".jsonl");
    const found = findSessions(projects, [session]);
    assert.deepEqual([found.missing, found.twice], [[], []], run.root);
    const files = filesOf(found.found[0]);
    assert.equal(files.length, run.members.length, `${run.root}: every file of the run is found`);
    const counted = recount(readAll(files), table);
    const events = run.members.flatMap((fixture) =>
      fs
        .readFileSync(path.join(RECORDED, `${fixture}.expected.jsonl`), "utf8")
        .split("\n")
        .filter((l) => l.trim() !== "")
        .map((l) => JSON.parse(l)),
    );
    const completed = events.filter((e) => e.kind === "model_request.completed");
    const requests = completed.map(requestOf);
    assert.ok(requests.every((r) => r !== null), `${run.root}: every event of a request reads`);
    const side = { run: null, agents: [], sessions: [], cost: null, requests, unread: 0, build: "" };
    return { counted, comparison: compare(counted, /** @type {any} */ (side), table), completed };
  } finally {
    fs.rmSync(projects, { recursive: true, force: true });
  }
}

/** The shipped table, with the scrubbed setting of `inference_geo` of the fixtures named neutral. */
function scrubbedNeutral() {
  const settings = new Set();
  for (const fixture of fixtures) {
    for (const l of fs.readFileSync(path.join(RECORDED, fixture, "transcript.jsonl"), "utf8").split("\n")) {
      const geo = l.trim() ? JSON.parse(l)?.message?.usage?.inference_geo : undefined;
      if (typeof geo === "string") settings.add(geo);
    }
  }
  assert.ok(settings.size > 0 && !settings.has("global"), "the fixtures bill under a scrubbed setting");
  const home = readTable(`as_of = 2030-01-01\nneutral = { inference_geo = ${JSON.stringify([...settings].sort())} }\n`, "home.toml");
  return laidOver(home, SHIPPED);
}

test("every_recorded_transcript_has_the_events_of_its_import_beside_it", () => {
  assert.ok(fixtures.length >= 10, `${fixtures.length} fixtures`);
  for (const fixture of fixtures) assert.ok(fs.existsSync(path.join(RECORDED, `${fixture}.expected.jsonl`)), fixture);
  assert.ok(runs.some((run) => run.members.length > 1), "a run of a session and its worker");
});

for (const run of runs) {
  test(`the_recorded_${run.root.replaceAll("/", "_")}_with_the_shipped_table_differs_by_the_scrubbed_setting_alone`, () => {
    const { counted, comparison, completed } = play(run, SHIPPED);
    assert.equal(counted.total.requests, completed.length);
    assert.ok(counted.total.requests > 0);
    assert.deepEqual(
      comparison.differences.map((d) => d.cause),
      counted.requests.map(() => "unpriced_in_recount"),
    );
    assert.equal(counted.total.unpriced, counted.total.requests);
    assert.equal(comparison.total.held.unpriced, 0);
    assert.ok(comparison.total.held.micros > 0n);
    assert.equal(comparison.verdict, "outside");
  });

  test(`the_recorded_${run.root.replaceAll("/", "_")}_recounts_to_what_hive_holds`, () => {
    const table = scrubbedNeutral();
    const { counted, comparison, completed } = play(run, table);
    assert.deepEqual(comparison.differences, []);
    assert.equal(comparison.verdict, "within");
    assert.equal(counted.total.unpriced, 0);
    assert.equal(counted.total.requests, completed.length);
    for (const rows of [comparison.byAgent, comparison.byModel]) {
      for (const row of rows) assert.deepEqual([row.recount.requests, row.recount.micros, row.recount.tokens], [row.held.requests, row.held.micros, row.held.tokens], row.key);
    }
    for (const row of comparison.byClass) assert.deepEqual([row.recount, row.recountMicros], [row.held, row.heldMicros], row.key);
    assert.equal(comparison.total.recount.micros, comparison.total.held.micros);
  });
}
