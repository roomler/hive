// The published table and its gate: numbers, models, versions and ordinals, and nothing that the
// run read.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { CAUSES, VERDICTS, compare } from "./compare.mjs";
import { requestOf } from "./hive.mjs";
import { readTable } from "./prices.mjs";
import { UNKNOWN_VERSION, WORDS, hold, namesOf, rest, table } from "./publish.mjs";
import { recount } from "./recount.mjs";

const KIT = readTable(fs.readFileSync(new URL("./fixtures/kit-prices.toml", import.meta.url), "utf8"), "kit-prices.toml");

/** What an invented run read. */
const READ = {
  paths: ["/home/invented-user/.claude/projects/-work-invented-project/sess-alpha.jsonl", "C:\\Users\\invented-user\\.hive"],
  folders: ["/work/invented-project"],
  branches: ["feature-invented"],
  ids: ["sess-alpha", "req_0123456789abcdefghij", "agent-short"],
  names: ["Invented Run", "rev"],
  user: "invented-user",
  computer: "box",
};

test("the_names_of_a_run_are_its_paths_their_segments_its_ids_and_names_and_the_user_s", () => {
  const names = namesOf(READ);
  for (const name of ["invented-user", "-work-invented-project", "sess-alpha.jsonl", "sess-alpha", "invented-project", "feature-invented", "req_0123456789abcdefghij", "invented run", "box"]) assert.ok(names.has(name), name);
  // A short segment of a path or a short name is not searched for, but the computer's and the user's names are.
  for (const name of ["work", "home", "rev", "c:"]) assert.ok(!names.has(name), name);
});

test("the_gate_fails_on_every_name_id_and_path_that_the_run_read", () => {
  const names = namesOf(READ);
  const models = new Set(["fake-model"]);
  const refused = [
    ["the run of invented run", "name"],
    ["a session sess-alpha", "name"],
    ["on BOX", "name"],
    ["11111111-2222-4333-8444-555555555555", "id"],
    ["req_ZZZZZZZZZZZZZZZZZZZZ9", "id"],
    ["C:\\data", "path"],
    ["under /var", "path"],
    ["~/x", "path"],
    ["a/b", "path"],
  ];
  for (const [text, what] of refused) assert.ok(hold(text, names, models).some((f) => f.what === what && f.line === 1), text);
  // Numbers, the words of the template, the models of the table, the products and versions stand.
  const passes = "| fake-model | $1.50 | 1.5 % | 1,000 against 1,000 |\nHive 0.4.0, Claude Code 2.1.347, the price table as of 2026-12-13.\nagent 2, worker";
  assert.deepEqual(hold(passes, names, models), []);
  assert.deepEqual(hold("Claude Code", new Set(["claude"]), models), [], "a product of the docs stands where a segment names part of it");
  assert.deepEqual(hold("fake-model", new Set(["model"]), models), [], "a model of the table stands where a segment names part of it");
});

test("the_gate_takes_only_the_shapes_of_its_allow_list_and_refuses_each_kind_of_leak", () => {
  // What an invented run read, with names shorter than the second net searches for.
  const read = {
    ...READ,
    ids: [...READ.ids, "1234567", "abcdefabcdefabcdefabcdef"],
    names: [...READ.names, "q4x", "developer-2", "dev"],
  };
  const names = namesOf(read);
  const models = new Set(["fake-model"]);
  // Each try, with the kinds of finding that it gives: `text` is the allow-list, the rest the second net.
  const tries = [
    ["an agent's name in free text", "Claude Code 2.1.347 developer-2", ["text", "name"]],
    ["an agent's name in another case", "Claude Code 2.1.347 DEVELOPER-2", ["text", "name"]],
    ["a run's name of three letters", "Claude Code 2.1.347-q4x", ["text"]],
    ["a role of three letters", "Claude Code 2.1.347 dev", ["text"]],
    ["the user's name", "Hive 0.4.0 invented-user", ["text", "name"]],
    ["the computer's name in a host's", "Hive 0.4.0 box.corp.example", ["text", "name"]],
    ["a session's UUID", "Hive 11111111-2222-4333-8444-555555555555", ["text", "id"]],
    ["a request's id", "Hive req_0123456789abcdefghij", ["text", "name", "id"]],
    ["a path of Windows", "Hive C:\\Users\\x", ["text", "name", "path"]],
    ["a path of POSIX", "Hive /home/x", ["text", "path"]],
    ["a relative path", "Hive work/invented", ["text", "path"]],
    ["a project's name split by a space", "Claude Code 2.1.347 invented project", ["text"]],
    ["a project's name with an underscore", "Claude Code 2.1.347 invented_project", ["text"]],
    ["a project's name over two lines", "Claude Code 2.1.347 invented-\nproject", ["text"]],
    ["a project's name with a zero width space", "Claude Code 2.1.347 invented\u200b-project", ["text"]],
    ["a branch", "Claude Code 2.1.347 feature-invented", ["text", "name"]],
    ["a name that the run did not read", "Claude Code 2.1.347 inventedcorp", ["text"]],
    ["an address of mail", "Claude Code 2.1.347 someone@example.com", ["text"]],
    ["an id of letters alone that the run read", "Hive abcdefabcdefabcdefabcdef", ["text", "name"]],
    ["an id of letters alone that the run did not read", "Hive QwErTyUiOpAsDfGhJkLzXc", ["text"]],
    ["a number that is a read id, with its digits grouped", "| all | $1.50 | 1,234,567 against 1,234,567 |", ["name"]],
    ["a number that is a read id", "| all | 1234567 |", ["name"]],
    ["a model of the table with a name glued to it", "fake-modeldeveloper-2", ["text", "name"]],
    ["the text of a prompt", "Claude Code 2.1.347 please refactor the billing module", ["text"]],
  ];
  assert.equal(tries.length, 24);
  for (const [what, text, kinds] of tries) {
    const found = hold(text, names, models);
    assert.ok(found.length > 0, what);
    assert.deepEqual([...new Set(found.map((f) => f.what))].sort(), [...kinds].sort(), what);
  }
  // The words of the program are its own: none of the words of the tries is one.
  for (const word of ["please", "invented", "project", "inventedcorp", "developer-2"]) assert.ok(!WORDS.has(word), word);
});

/** A comparison with a row of every kind that the table writes, as an invented run gives it. */
function every() {
  const one = (micros, requests = 1) => ({ requests, tokens: { input: 1, output: 1, cacheRead: 1, cacheWrite: {} }, uses: {}, micros, byClass: {}, unpriced: 0, unknown: {} });
  const row = (key, hive = one(2_000_000n)) => ({ key, hive, held: one(2_000_000n), recount: one(1_000_000n, 3), within: false });
  const cls = (key, hive) => ({ key, hive, held: 7, recount: 0, heldMicros: 1n, recountMicros: 0n, within: false });
  const causes = Object.fromEntries(CAUSES.map((cause) => [cause, { count: 1, micros: 1_000_000n }]));
  return {
    total: row(""),
    transcripts: one(0n),
    byAgent: [row("a-root"), row("a-worker", null), row("")],
    byModel: [row("fake-model"), row("a-model-of-no-price")],
    byClass: [cls("input", 1), cls("output", null), cls("cache_read", 1), cls("cache_write:300000", 1), cls("another", 1)],
    differences: [],
    byCause: causes,
    live: true,
    priced: false,
    roots: { "a-root": null, "a-worker": "a-root" },
    verdict: "nothing_compared",
  };
}

/** The table of [`every`], with versions of each kind. */
const everyTable = (harness = ["2.1.347", "a", "b"]) => table(every(), { hive: "0.4.0", harness, asOf: "2030-01-01" }, new Set(["fake-model"]));

test("the_words_of_the_template_are_no_names_in_the_template_s_own_places", () => {
  const models = new Set(["fake-model"]);
  // A run that read every word of the template as a name, as the first agent of a session is named
  // `coordinator` and a folder may be named `output`: the user's name is searched for from three letters.
  for (const verdict of VERDICTS) for (const live of [true, false]) for (const priced of [true, false]) for (const harness of [["2.1.347", "a", "b"], ["a"], []]) {
    const text = table({ ...every(), verdict, live, priced }, { hive: harness.length ? "0.4.0" : "a", harness, asOf: "2030-01-01" }, models);
    for (const name of WORDS) assert.deepEqual(hold(text, namesOf({ ...READ, names: [], user: name }), models), [], `${name} in\n${text}`);
  }
  // What the gate leaves to the second net of such a table is no word at all.
  let section = "";
  for (const line of everyTable().split("\n")) {
    if (line.startsWith("### ")) section = line;
    assert.doesNotMatch(rest(line, section).split("fake-model").join(""), /[a-z]/i, line);
  }
});

test("a_name_that_is_spelt_like_a_word_of_the_template_is_refused_in_every_other_place", () => {
  const models = new Set(["fake-model"]);
  const text = everyTable();
  assert.deepEqual(hold(text, namesOf({ ...READ, names: ["coordinator"] }), models), []);
  const lines = text.split("\n");
  const at = (/** @type {string} */ start) => lines.findIndex((line) => line.startsWith(start));
  /** The kinds of what the gate finds once one line is another. */
  const found = (/** @type {number} */ index, /** @type {string} */ line, /** @type {string} */ name) => {
    const changed = lines.with(index, line).join("\n");
    return hold(changed, namesOf({ ...READ, names: [name] }), models).filter((f) => f.line === index + 1).map((f) => f.what);
  };
  // In each column of the row of an agent but that of its label.
  const agent = at("| agent 1, coordinator |");
  const cells = lines[agent].slice(2, -2).split(" | ");
  for (let column = 1; column < cells.length; column++) {
    const line = `| ${cells.with(column, "coordinator").join(" | ")} |`;
    assert.deepEqual(found(agent, line, "coordinator"), ["name"], line);
  }
  const others = [
    // The label alone, a second one behind it, and the word of another section.
    [agent, lines[agent].replace("agent 1, coordinator", "coordinator"), "coordinator"],
    [agent, lines[agent].replace("agent 1, coordinator", "agent 1, coordinator coordinator"), "coordinator"],
    [agent, lines[agent].replace("agent 1, coordinator", "output"), "output"],
    [at("| fake-model |"), lines[at("| fake-model |")].replace("fake-model", "worker"), "worker"],
    [at("| input |"), lines[at("| input |")].replace("input", "agent 1, worker"), "worker"],
    [at("| side_request |"), lines[at("| side_request |")].replace("side_request", "coordinator"), "coordinator"],
    // A cell more than the table has, a line of its own, and the lines of the versions and the verdict.
    [agent, `${lines[agent]} coordinator |`, "coordinator"],
    [at("### By model"), "### coordinator", "coordinator"],
    [at("Hive "), lines[at("Hive ")].replace("2.1.347", "coordinator"), "coordinator"],
    [at("The verdict:"), lines[at("The verdict:")].replace("nothing_compared", "coordinator"), "coordinator"],
  ];
  for (const [index, line, name] of others) assert.ok(found(/** @type {number} */ (index), /** @type {string} */ (line), /** @type {string} */ (name)).includes("name"), /** @type {string} */ (line));
});

test("a_version_of_another_form_is_published_as_unknown_version_and_counted", () => {
  const line = (request, version) => JSON.stringify({ type: "assistant", sessionId: "sess-alpha", timestamp: "2030-01-09T10:00:00.000Z", requestId: request, version, message: { model: "fake-model", usage: { input_tokens: 1000, output_tokens: 100 } } });
  const text = [line("r1", "2.1.347"), line("r2", "2.1.347 inventedcorp q4x"), line("r3", "2.1.348-beta"), line("r4", "2.1.347")].map((l) => `${l}\n`).join("");
  const counted = recount([{ file: { path: "a.jsonl", kind: "session", session: "sess-alpha", worker: null }, text }], KIT);
  const event = (harness) => ({ id: `ev-${harness}`, at: "2030-01-09T10:00:00.000Z", source: "transcript_import", agent: "agent-root-1", session: "s", kind: "model_request.completed", data: { harness_id: harness, model: "fake-model", tokens: { input: 1000, output: 100, cache_read: 0, cache_write: [] }, billing: { conditions: [], uses: [] } } });
  const side = { run: { id: "r", end: { at: "2030-01-09T11:00:00.000Z" } }, agents: [], sessions: [], cost: null, requests: ["r1", "r2", "r3", "r4"].map((r) => requestOf(event(r))), unread: 0, build: "0.4.0 for inventedcorp" };
  const published = table(compare(counted, side, KIT), { hive: side.build, harness: counted.seen.versions, asOf: KIT.asOf }, KIT.models);
  const versions = published.split("\n").find((l) => l.startsWith("Hive "));
  assert.equal(versions, `Hive ${UNKNOWN_VERSION}, Claude Code 2.1.347, ${UNKNOWN_VERSION} for 2 versions of another form, the price table as of 2000-01-01.`);
  assert.doesNotMatch(published, /inventedcorp|q4x|beta/);
  assert.deepEqual(hold(published, namesOf(READ), KIT.models), []);
  // A build of the form stands as it is.
  const plain = table(compare(counted, { ...side, build: "0.4.0" }, KIT), { hive: "0.4.0", harness: [], asOf: KIT.asOf }, KIT.models);
  assert.ok(plain.split("\n").includes("Hive 0.4.0, Claude Code of no version read, the price table as of 2000-01-01."));
});

test("an_address_of_four_numbers_is_no_version_and_a_read_number_is_found_grouped_by_points_or_spaces", () => {
  const line = (request, version) => JSON.stringify({ type: "assistant", sessionId: "sess-alpha", timestamp: "2030-01-09T10:00:00.000Z", requestId: request, version, message: { model: "fake-model", usage: { input_tokens: 1000, output_tokens: 100 } } });
  // An address of documentation as a transcript's version and as Hive's build.
  const text = [line("r1", "2.1.347"), line("r2", "192.0.2.10")].map((l) => `${l}\n`).join("");
  const counted = recount([{ file: { path: "a.jsonl", kind: "session", session: "sess-alpha", worker: null }, text }], KIT);
  const event = (harness) => ({ id: `ev-${harness}`, at: "2030-01-09T10:00:00.000Z", source: "transcript_import", agent: "agent-root-1", session: "s", kind: "model_request.completed", data: { harness_id: harness, model: "fake-model", tokens: { input: 1000, output: 100, cache_read: 0, cache_write: [] }, billing: { conditions: [], uses: [] } } });
  const side = { run: { id: "r", end: { at: "2030-01-09T11:00:00.000Z" } }, agents: [], sessions: [], cost: null, requests: ["r1", "r2"].map((r) => requestOf(event(r))), unread: 0, build: "192.0.2.11" };
  const published = table(compare(counted, side, KIT), { hive: side.build, harness: counted.seen.versions, asOf: KIT.asOf }, KIT.models);
  assert.equal(published.split("\n").find((l) => l.startsWith("Hive ")), `Hive ${UNKNOWN_VERSION}, Claude Code 2.1.347, ${UNKNOWN_VERSION} for 1 version of another form, the price table as of 2000-01-01.`);
  assert.doesNotMatch(published, /192\.0\.2/);
  // Nor does the gate take one where it is written.
  const names = namesOf({ ...READ, ids: [...READ.ids, "1234567"] });
  const models = new Set(["fake-model"]);
  const kinds = (/** @type {string} */ text) => [...new Set(hold(text, names, models).map((f) => f.what))].sort();
  assert.deepEqual(kinds("Claude Code 192.0.2.10."), ["text"]);
  assert.deepEqual(kinds("Claude Code 2.1.347."), []);
  // A number that the run read is found grouped by commas, by points and by spaces, and bare.
  for (const text of ["| all | 1,234,567 |", "| all | 1.234.567 |", "| all | 1 234 567 |", "| all | 1234567 |"]) assert.deepEqual(kinds(text), ["name"], text);
  // Numbers that the run did not read stand, however they are grouped.
  assert.deepEqual(kinds("| all | 1.234.568 | 7 654 321 | 1,000 against 1,000 |"), []);
});

test("the_published_table_holds_numbers_models_versions_and_ordinals", () => {
  const line = (request, model = "fake-model") => JSON.stringify({ type: "assistant", sessionId: "sess-alpha", timestamp: "2030-01-09T10:00:00.000Z", requestId: request, message: { model, usage: { input_tokens: 1000, output_tokens: 100 } } });
  const text = `${line("req_0123456789abcdefghij")}\n${line("req-2", "unknown-model-x")}\n`;
  const counted = recount([{ file: { path: READ.paths[0], kind: "session", session: "sess-alpha", worker: null }, text }], KIT);
  const event = (harness, agent, model = "fake-model") => ({ id: `ev-${harness}`, at: "2030-01-09T10:00:00.000Z", source: "transcript_import", agent, session: "s", kind: "model_request.completed", data: { harness_id: harness, model, tokens: { input: 1000, output: 100, cache_read: 0, cache_write: [] }, billing: { conditions: [], uses: [] } } });
  const side = {
    run: { id: "11111111-2222-4333-8444-555555555555", name: "Invented Run", end: { at: "2030-01-09T11:00:00.000Z" } },
    agents: [{ agent: { id: "agent-root-1", parent: null, name: "Invented Run" } }, { agent: { id: "agent-worker-1", parent: "agent-root-1", name: "invented worker" } }],
    sessions: [],
    cost: null,
    requests: [requestOf(event("req_0123456789abcdefghij", "agent-root-1")), requestOf(event("req-3", "agent-worker-1"))],
    unread: 0,
    build: "0.4.0",
  };
  const comparison = compare(counted, side, KIT);
  const published = table(comparison, { hive: "0.4.0", harness: ["2.1.347"], asOf: "2030-01-01" }, KIT.models);
  const names = namesOf({ ...READ, ids: [...READ.ids, "agent-root-1", "agent-worker-1", "req-3", side.run.id], names: [...READ.names, "invented worker"] });
  assert.deepEqual(hold(published, names, KIT.models), []);
  assert.match(published, /The verdict: outside\./);
  assert.match(published, /\| agent 1, coordinator \|/);
  assert.match(published, /\| agent 2, worker \|/);
  assert.match(published, /\| an unlisted model 1 \|/);
  assert.match(published, /\| fake-model \|/);
  assert.match(published, /Hive 0\.4\.0, Claude Code 2\.1\.347, the price table as of 2030-01-01\./);
  assert.match(published, /\| only_in_hive \| 1 \|/);
  // The transcripts alone stand beside the line of the verdict (D3).
  assert.match(published, /\| the transcripts alone, without the side requests \| none \| /);
  assert.doesNotMatch(published, /unknown-model-x|agent-root|sess-alpha|req[-_]/);
});
