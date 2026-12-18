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
import { recount } from "./recount.mjs";
import { readTable } from "./prices.mjs";
import { microsPerMillion } from "./money.mjs";

const LOGS = new URL("../../crates/hive-testkit/logs/", import.meta.url);
const KIT_FILE = new URL("./fixtures/kit-prices.toml", import.meta.url);
const KIT = readTable(fs.readFileSync(KIT_FILE, "utf8"), "kit-prices.toml");
const BENCH = new URL("../../crates/hive-testkit/src/runner/bench.rs", import.meta.url);
const EXPAND = new URL("../../crates/hive-testkit/src/scenario/expand.rs", import.meta.url);

/** The sample logs, by the name of their folder. */
const logs = fs
  .readdirSync(LOGS, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();

/** The field of `cache_creation` that Claude Code writes for a lifetime in milliseconds. */
function lifetimeField(ms) {
  const name = ms % 3_600_000 === 0 ? `${ms / 3_600_000}h` : ms % 60_000 === 0 ? `${ms / 60_000}m` : `${ms / 1_000}s`;
  return `ephemeral_${name}_input_tokens`;
}

/**
 * The line that a transcript of Claude Code holds for one source's event of a request. The id of a
 * request in a transcript is unique to its session, so it is written with the session's.
 * @param {Record<string, any>} event
 */
function lineOf(event) {
  const { harness_id: id, model, tokens, billing } = event.data;
  // The samples bill under no condition and report no use; a log that does is a new shape here.
  assert.deepEqual(billing, { conditions: [], uses: [] }, `${event.id}: a billing that this writer does not write`);
  const writes = tokens.cache_write ?? [];
  const usage = {
    input_tokens: tokens.input,
    output_tokens: tokens.output,
    cache_read_input_tokens: tokens.cache_read,
    cache_creation_input_tokens: writes.reduce((sum, write) => sum + write.tokens, 0),
    cache_creation: Object.fromEntries(writes.map((write) => [lifetimeField(write.lifetime), write.tokens])),
  };
  return JSON.stringify({
    type: "assistant",
    sessionId: event.session,
    timestamp: event.at,
    requestId: `${event.session}/${id}`,
    message: { id: `${event.session}/${id}`, role: "assistant", model, content: [], usage },
  });
}

/** Tokens of a view as the recount sums them. */
function tokensOf(view) {
  const cacheWrite = {};
  for (const write of view.cache_write) if (write.tokens > 0) cacheWrite[String(write.lifetime)] = (cacheWrite[String(write.lifetime)] ?? 0) + write.tokens;
  return { input: view.input, output: view.output, cacheRead: view.cache_read, cacheWrite };
}

/** Amounts of a view, or of the recount, in one shape to compare. */
const nothing = () => ({ requests: 0, money: 0n, unpriced: 0, tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: {} } });

/** Adds tokens into tokens, in place. */
function addTokens(into, tokens) {
  into.input += tokens.input;
  into.output += tokens.output;
  into.cacheRead += tokens.cacheRead;
  for (const [ms, n] of Object.entries(tokens.cacheWrite)) into.cacheWrite[ms] = (into.cacheWrite[ms] ?? 0) + n;
}

test("the_sample_logs_are_there_each_with_its_events_and_its_views", () => {
  assert.ok(logs.length > 0);
  for (const log of logs) {
    assert.ok(fs.existsSync(new URL(`${log}/events.jsonl`, LOGS)), log);
    assert.ok(fs.existsSync(new URL(`${log}/views.json`, LOGS)), log);
  }
});

test("the_kit_prices_are_the_kit_s_models", () => {
  // The kit's list is read from its source as text: the names, the prices and the windows.
  const bench = fs.readFileSync(BENCH, "utf8");
  const list = bench.slice(bench.indexOf("pub const MODELS"));
  const named = /pub const MODEL: &str = "([^"]+)";/.exec(fs.readFileSync(EXPAND, "utf8"));
  assert.ok(named, "the kit's own model is named in expand.rs");
  const models = [...list.slice(0, list.indexOf("];")).matchAll(/Model \{([^}]*)\}/g)].map((m) => {
    const fields = Object.fromEntries([...m[1].matchAll(/(\w+):\s*([^,]+),/g)].map((f) => [f[1], f[2].trim()]));
    const name = fields.name.startsWith('"') ? JSON.parse(fields.name) : fields.name.endsWith("::MODEL") ? named[1] : null;
    return { name, ...Object.fromEntries(["input", "output", "cache_read", "cache_write", "window"].map((k) => [k, BigInt(fields[k].replaceAll("_", ""))])) };
  });
  assert.ok(models.length > 0);
  assert.deepEqual([...KIT.models].sort(), models.map((m) => m.name).sort());
  const toml = fs.readFileSync(KIT_FILE, "utf8");
  for (const model of models) {
    const rows = KIT.tokens.filter((row) => row.model === model.name);
    const price = (cls) => rows.find((row) => row.cls === cls)?.micros;
    assert.equal(price("input"), model.input, model.name);
    assert.equal(price("output"), model.output, model.name);
    assert.equal(price("cache_read"), model.cache_read, model.name);
    assert.equal(price(`cache_write:${5 * 60_000}`), model.cache_write, model.name);
    assert.deepEqual(new Set(rows.map((row) => row.cls)).size, rows.length, model.name);
    assert.match(toml, new RegExp(`names = \\["${model.name.replaceAll(".", "\\.")}"\\]\\r?\\nwindow = ${model.window.toLocaleString("en").replaceAll(",", "_")}\\b`), model.name);
  }
  assert.equal(microsPerMillion("1.25"), 1_250_000n);
});

for (const log of logs) {
  test(`the_sample_${log}_costs_what_its_views_say`, () => {
    const views = JSON.parse(fs.readFileSync(new URL(`${log}/views.json`, LOGS), "utf8"));
    const last = views.checkpoints[views.checkpoints.length - 1];
    const events = fs
      .readFileSync(new URL(`${log}/events.jsonl`, LOGS), "utf8")
      .split("\n")
      .filter((line) => line.trim() !== "")
      .slice(0, last.after)
      .map((line) => JSON.parse(line));
    assert.equal(events.length, last.after, "the checkpoint counts the events before it");

    /** @type {Map<string, string[]>} */
    const lines = new Map();
    for (const event of events) {
      if (event.kind !== "model_request.completed") continue;
      assert.ok(typeof event.session === "string", `${event.id}: a request of a session`);
      lines.set(event.session, [...(lines.get(event.session) ?? []), lineOf(event)]);
    }
    const files = [...lines].map(([session, held]) => ({ file: { path: `${session}.jsonl`, kind: /** @type {const} */ ("session"), session, worker: null }, text: held.map((line) => `${line}\n`).join("") }));
    const run = recount(files, KIT);
    assert.equal(run.setAside.duplicates, 0);

    // By session: the requests, the tokens and the money of each.
    const recounted = new Map(run.files.map((f) => [f.file.session, { requests: f.amounts.requests, money: f.amounts.micros, unpriced: f.amounts.unpriced, tokens: f.amounts.tokens }]));
    const held = new Map(
      last.views.sessions
        .filter((s) => s.requests > 0)
        .map((s) => [s.session.id, { requests: s.requests, money: BigInt(s.cost.money), unpriced: s.cost.unpriced, tokens: tokensOf(s.tokens) }]),
    );
    assert.deepEqual(recounted, held);

    // By session and model, from the lines of cost, which also split by day and by tier.
    /** @type {Map<string, ReturnType<typeof nothing>>} */
    const lineSums = new Map();
    for (const line of last.views.cost_lines) {
      const key = `${line.session} ${line.model}`;
      const sum = lineSums.get(key) ?? nothing();
      sum.requests += line.amounts.requests;
      sum.money += BigInt(line.amounts.cost.money);
      sum.unpriced += line.amounts.cost.unpriced;
      addTokens(sum.tokens, tokensOf(line.amounts.tokens));
      lineSums.set(key, sum);
    }
    /** @type {Map<string, ReturnType<typeof nothing>>} */
    const mine = new Map();
    for (const request of run.requests) {
      const key = `${request.file.slice(0, -".jsonl".length)} ${request.model}`;
      const sum = mine.get(key) ?? nothing();
      const priced = run.priced.get(request.id);
      sum.requests += 1;
      if (priced?.known) sum.money += priced.micros;
      else sum.unpriced += 1;
      addTokens(sum.tokens, request.tokens);
      mine.set(key, sum);
    }
    for (const [key, sum] of lineSums) if (sum.requests === 0 && !mine.has(key)) lineSums.delete(key);
    assert.deepEqual(mine, lineSums);

    // And the whole log.
    const total = [...held.values()].reduce((a, s) => a + s.money, 0n);
    assert.equal(run.total.micros, total);
    assert.equal(run.total.requests, [...held.values()].reduce((a, s) => a + s.requests, 0));
  });
}
