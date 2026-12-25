// The command line, end to end: a recorded transcript of the adapter laid out under an invented
// folder of projects, and a stand-in of Hive's API that answers with the events that Hive's tests
// record for its import. It reaches no network, no real home and no real harness.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { EXIT, NO_TABLE, SHIPPED, main, parse } from "./main.mjs";
import { heldCost } from "./compare.mjs";
import { requestOf } from "./hive.mjs";
import { laidOver, readTable } from "./prices.mjs";
import { SHORTEST } from "./publish.mjs";
import { KEY, TOKEN, standIn } from "./standin.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.join(HERE, "../../crates/hive-claude/fixtures/transcripts/release-2.1.347");
const SESSION = JSON.parse(fs.readFileSync(path.join(FIXTURE, "layout.json"), "utf8"))["h1-base"].replace(/\.jsonl$/, "");
const EVENTS = fs
  .readFileSync(path.join(FIXTURE, "h1-base.expected.jsonl"), "utf8")
  .split("\n")
  .filter((l) => l.trim() !== "")
  .map((l) => JSON.parse(l))
  .filter((e) => e.kind === "model_request.completed");
const RUN = { id: "11111111-2222-4333-8444-555555555555", name: "invented-run", end: { at: "2030-01-07T09:00:00.000Z" } };

/** A bench: a home, a folder of projects with the fixture in it, and a table of the home. */
function bench() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "recount-main-"));
  const home = path.join(root, "hive-home");
  const project = path.join(root, "projects", "invented-project");
  fs.mkdirSync(home, { recursive: true });
  fs.mkdirSync(project, { recursive: true });
  fs.copyFileSync(path.join(FIXTURE, "h1-base", "transcript.jsonl"), path.join(project, `${SESSION}.jsonl`));
  // The scrubbed setting of `inference_geo` of the fixture is named neutral, as a person's table may.
  const geo = JSON.parse(fs.readFileSync(path.join(project, `${SESSION}.jsonl`), "utf8").split("\n").find((l) => l.includes('"inference_geo"'))).message.usage.inference_geo;
  const homeTable = path.join(root, "home-prices.toml");
  fs.writeFileSync(homeTable, `as_of = 2030-01-01\nneutral = { inference_geo = "${geo}" }\n`);
  const said = { out: "", err: "" };
  const io = { env: { HIVE_HOME: home }, userHome: root, out: (s) => (said.out += s), err: (s) => (said.err += s) };
  return { root, home, projects: path.join(root, "projects"), homeTable, said, io, done: () => fs.rmSync(root, { recursive: true, force: true }) };
}

/**
 * The stand-in of the API of a run of the fixture, with Hive's cost table priced as the table prices.
 * A test may give the run another name, other events, other sessions of the tree, or no tree.
 */
async function api(home, table, { runName = RUN.name, agentName = "invented-agent", events = EVENTS, sessions = [{ session: { id: EVENTS[0].session, harness_id: SESSION } }], tree = true } = {}) {
  const run = { ...RUN, name: runName };
  const requests = events.map(requestOf);
  const money = requests.reduce((s, r) => s + Number(heldCost(table, r).micros ?? 0), 0);
  const writes = new Map();
  for (const r of requests) for (const [ms, n] of Object.entries(r.tokens.cacheWrite)) writes.set(Number(ms), (writes.get(Number(ms)) ?? 0) + n);
  const sum = (key) => requests.reduce((s, r) => s + r.tokens[key], 0);
  const tokens = { input: sum("input"), output: sum("output"), cache_read: sum("cacheRead"), cache_write: [...writes].sort((a, b) => a[0] - b[0]).map(([lifetime, n]) => ({ lifetime, tokens: n })) };
  const amounts = { requests: requests.length, cost: { money, unpriced: 0 }, tokens, cold_starts: 0, cold_start_cost: { money: 0, unpriced: 0 } };
  const server = await standIn((route, query) => {
    if (route === "/v1/runs" && query.name === run.name) return { body: { items: [{ run }] } };
    if (route === `/v1/runs/${run.id}/tree` && tree) return { body: { item: { run: { run, project_path: "/work/invented-project" }, agents: [{ agent: { id: EVENTS[0].agent, parent: null, name: agentName } }], sessions } } };
    if (route === "/v1/cost") return { body: { total: amounts, rows: [{ key: [{ by: "agent", agent: EVENTS[0].agent }, { by: "model", model: EVENTS[0].data.model }], amounts }] } };
    if (route === "/v1/installation") return { body: { build: "0.0.0" } };
    if (route === "/v1/events") return { body: { items: events.map((event, n) => ({ state: "read", cursor: `c${n}`, again: false, event })), next: null } };
    return undefined;
  });
  fs.writeFileSync(path.join(home, "api.json"), JSON.stringify({ api: 1, port: server.port, token: TOKEN, proof: KEY }));
  return server;
}

test("a_wrong_call_exits_two", async () => {
  assert.deepEqual(parse(["compare", "--run", "r"]).flags, { run: ["r"] });
  assert.equal(parse(["nothing"]).command, null);
  assert.deepEqual(parse(["compare", "--session", "s"]).wrong, ["--session", "--run"]);
  const b = bench();
  try {
    for (const argv of [["compare", "--run"], ["compare"], ["recount", "--run", "r"], ["measure"]]) assert.equal(await main(argv, b.io), EXIT.usage, argv.join(" "));
    assert.match(b.said.err, /^Usage:/);
  } finally {
    b.done();
  }
});

test("the_recount_alone_writes_its_results_to_a_new_folder_of_the_home", async () => {
  const b = bench();
  try {
    const argv = ["recount", "--session", SESSION, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable];
    assert.equal(await main(argv, b.io), EXIT.within);
    assert.equal(await main(argv, b.io), EXIT.within);
    const written = JSON.parse(fs.readFileSync(path.join(b.home, "recount", "2", "recount.json"), "utf8"));
    assert.equal(written.total.requests, EVENTS.length);
    assert.equal(written.total.unpriced, 0);
    assert.ok(fs.existsSync(path.join(b.home, "recount", "1", "recount.json")));
    assert.equal(await main(["recount", "--session", "no-such-session", "--projects", b.projects], b.io), EXIT.unread);
  } finally {
    b.done();
  }
});

test("compare_exits_zero_and_publishes_a_table_that_names_nothing", async () => {
  const b = bench();
  const table = laidOver(readTable(fs.readFileSync(b.homeTable, "utf8"), "home"), readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped"));
  const server = await api(b.home, table);
  try {
    const out = path.join(b.home, "out");
    const code = await main(["compare", "--run", RUN.name, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", out], b.io);
    assert.equal(code, EXIT.within, b.said.err);
    const comparison = JSON.parse(fs.readFileSync(path.join(out, "comparison.json"), "utf8"));
    assert.equal(comparison.verdict, "within");
    assert.deepEqual(comparison.differences, []);
    const published = fs.readFileSync(path.join(out, "published.md"), "utf8");
    assert.match(published, /The verdict: within\./);
    assert.match(published, /Claude Code 2\.1\.347/);
    for (const read of [SESSION, RUN.id, RUN.name, EVENTS[0].agent, EVENTS[0].data.harness_id, b.root]) assert.ok(!published.includes(read), read);
    for (const file of ["recount.json", "hive.json", "differences.jsonl"]) assert.ok(fs.existsSync(path.join(out, file)), file);
    // The transcripts alone stand beside the verdict's line (D3).
    assert.match(published, /\| the transcripts alone, without the side requests \|/);
    // The terminal names the home as <home>, and nothing that the run read.
    assert.equal(b.said.out, "the verdict: within; the results are in <home>/out, and the table to publish is published.md there\n");
    for (const read of [SESSION, RUN.id, RUN.name, EVENTS[0].agent, b.root, b.home]) assert.ok(!b.said.out.includes(read) && !b.said.err.includes(read), read);
  } finally {
    await server.close();
    b.done();
  }
});

test("compare_with_the_shipped_table_alone_is_outside_by_the_scrubbed_setting", async () => {
  const b = bench();
  const shipped = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped");
  const server = await api(b.home, shipped);
  try {
    const out = path.join(b.home, "out");
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--out", out], b.io), EXIT.outside);
    const causes = fs.readFileSync(path.join(out, "differences.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l).cause);
    assert.deepEqual(causes, EVENTS.map(() => "unpriced_in_recount"));
  } finally {
    await server.close();
    b.done();
  }
});

test("a_failing_gate_writes_nothing_and_exits_four", async () => {
  const b = bench();
  const table = laidOver(readTable(fs.readFileSync(b.homeTable, "utf8"), "home"), readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped"));
  // A run whose name is a number that the table holds: the gate cannot tell the two apart, and refuses.
  const runName = String(EVENTS.map(requestOf).reduce((s, r) => s + r.tokens.cacheRead, 0));
  assert.ok(runName.length >= SHORTEST, runName);
  const server = await api(b.home, table, { runName });
  try {
    const out = path.join(b.home, "out");
    assert.equal(await main(["compare", "--run", runName, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", out], b.io), EXIT.refused);
    assert.ok(!fs.existsSync(path.join(out, "published.md")));
    assert.match(b.said.err, /^the verdict: within; the gate refused the published table: line \d+, a name/);
    assert.ok(!b.said.err.includes(runName));
  } finally {
    await server.close();
    b.done();
  }
});

test("a_run_whose_names_are_words_of_the_template_is_published", async () => {
  const b = bench();
  const table = laidOver(readTable(fs.readFileSync(b.homeTable, "utf8"), "home"), readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped"));
  // Hive names the first agent of a session so, and a run may be named by any word of the table.
  const server = await api(b.home, table, { runName: "recount", agentName: "coordinator" });
  try {
    const out = path.join(b.home, "out");
    assert.equal(await main(["compare", "--run", "recount", "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", out], b.io), EXIT.within, b.said.err);
    assert.match(fs.readFileSync(path.join(out, "published.md"), "utf8"), /\| agent 1, coordinator \|/);
  } finally {
    await server.close();
    b.done();
  }
});

test("the_results_stay_in_the_home_and_an_out_elsewhere_is_refused", async () => {
  const b = bench();
  try {
    for (const out of [path.join(b.root, "out"), b.home, path.join(b.home, ".."), path.join(b.home, "..", "elsewhere")]) {
      const argv = ["recount", "--session", SESSION, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", out];
      assert.equal(await main(argv, b.io), EXIT.usage, out);
    }
    assert.ok(!fs.existsSync(path.join(b.root, "out")));
    assert.ok(!fs.existsSync(path.join(b.root, "elsewhere")));
    assert.match(b.said.err, /--out names a folder under Hive's home/);
    // A folder under the home is taken, and the terminal names it under <home>.
    const argv = ["recount", "--session", SESSION, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", path.join(b.home, "mine", "first")];
    assert.equal(await main(argv, b.io), EXIT.within);
    assert.ok(fs.existsSync(path.join(b.home, "mine", "first", "recount.json")));
    assert.match(b.said.out, /the results are in <home>\/mine\/first\n$/);
    assert.ok(!b.said.out.includes(b.root));
  } finally {
    b.done();
  }
});

test("an_out_through_a_link_or_a_junction_that_leads_out_of_the_home_is_refused", async () => {
  const b = bench();
  /** @type {string[]} */
  const links = [];
  /** A link of the kind of the system: a junction on Windows, a symbolic link elsewhere. */
  const link = (target, at) => {
    fs.symlinkSync(target, at, "junction");
    links.push(at);
  };
  try {
    const recountTo = (out, io = b.io) => main(["recount", "--session", SESSION, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable, "--out", out], io);
    const outside = path.join(b.root, "outside");
    fs.mkdirSync(outside);
    link(outside, path.join(b.home, "link"));
    assert.equal(await recountTo(path.join(b.home, "link", "x")), EXIT.usage);
    assert.equal(await recountTo(path.join(b.home, "link")), EXIT.usage);
    assert.deepEqual(fs.readdirSync(outside), []);
    // A link that leads nowhere is refused, and nothing is made where it would lead.
    link(path.join(b.root, "nowhere"), path.join(b.home, "dangling"));
    assert.equal(await recountTo(path.join(b.home, "dangling", "x")), EXIT.usage);
    assert.ok(!fs.existsSync(path.join(b.root, "nowhere")));
    assert.match(b.said.err, /^(--out names a folder under Hive's home: the results stay in the home on the node\n){3}$/);
    // A link under the home that leads to a folder of the home is taken, and said under <home>.
    fs.mkdirSync(path.join(b.home, "kept"));
    link(path.join(b.home, "kept"), path.join(b.home, "inner"));
    assert.equal(await recountTo(path.join(b.home, "inner", "first")), EXIT.within);
    assert.ok(fs.existsSync(path.join(b.home, "kept", "first", "recount.json")));
    assert.match(b.said.out, /the results are in <home>\/kept\/first\n$/);
    // A home that is itself reached through a link takes a folder under it.
    const real = path.join(b.root, "real-home");
    fs.mkdirSync(real);
    link(real, path.join(b.root, "linked-home"));
    const io = { ...b.io, env: { HIVE_HOME: path.join(b.root, "linked-home") } };
    assert.equal(await recountTo(path.join(b.root, "linked-home", "mine"), io), EXIT.within);
    assert.ok(fs.existsSync(path.join(real, "mine", "recount.json")));
    assert.match(b.said.out, /the results are in <home>\/mine\n$/);
    assert.ok(!b.said.out.includes(b.root) && !b.said.err.includes(b.root));
  } finally {
    for (const at of links.reverse()) fs.unlinkSync(at);
    b.done();
  }
});

test("a_file_that_does_not_read_is_said_by_its_kind_and_its_ordinal_and_no_path", async () => {
  const b = bench();
  try {
    const bad = path.join(b.root, "invented-table.toml");
    fs.writeFileSync(bad, "as_of = 2030-01-01\nwindow = 1.5.0\n");
    const argv = ["recount", "--session", SESSION, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", bad];
    assert.equal(await main(argv, b.io), EXIT.unread);
    assert.equal(b.said.err, `the price table does not read: the table of --prices number 2, line 2: ${NO_TABLE}\n`);
    // A table that does not read is said by its kind and its line, and never by its text.
    for (const text of ["as_of = 2030-01-01\ninvented_key = 1\n", 'as_of = 2030-01-01\n[[model]]\nnames = ["invented-model", "invented-model"]\n']) {
      fs.writeFileSync(bad, text);
      b.said.err = "";
      assert.equal(await main(argv, b.io), EXIT.unread);
      assert.match(b.said.err, /^the price table does not read: the table of --prices number 2(, line \d+)?: it does not read as a price table\n$/, text);
      assert.ok(!b.said.err.includes("invented"), text);
    }
    b.said.err = "";
    const gone = path.join(b.root, "no-such-table.toml");
    assert.equal(await main(["recount", "--session", SESSION, "--projects", b.projects, "--prices", gone], b.io), EXIT.unread);
    assert.match(b.said.err, /the price table does not read: the table of --prices number 1: ENOENT\n$/);
    for (const read of [b.root, "invented-table", "no-such-table"]) assert.ok(!b.said.err.includes(read), read);
  } finally {
    b.done();
  }
});

test("a_route_that_fails_is_said_by_its_template_and_never_by_the_run_s_id", async () => {
  const b = bench();
  const table = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped");
  const server = await api(b.home, table, { tree: false });
  try {
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects], b.io), EXIT.unread);
    assert.equal(b.said.err, "Hive's side does not read: /v1/runs/{run}/tree: answered 404 not_found\n");
  } finally {
    await server.close();
    b.done();
  }
});

test("compare_stops_at_a_session_of_the_run_whose_transcript_is_missing", async () => {
  const b = bench();
  const table = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped");
  const sessions = [{ session: { id: EVENTS[0].session, harness_id: SESSION } }, { session: { id: "invented-session-2", harness_id: "invented-harness-session" } }];
  const server = await api(b.home, table, { sessions });
  try {
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable], b.io), EXIT.unread);
    assert.equal(b.said.err, "1 sessions have no transcript and 0 have two under the folder of projects\n");
    assert.ok(!fs.existsSync(path.join(b.home, "recount")));
  } finally {
    await server.close();
    b.done();
  }
});

test("compare_stops_at_a_session_of_the_run_whose_transcript_is_found_twice", async () => {
  const b = bench();
  const table = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped");
  const server = await api(b.home, table);
  try {
    const twin = path.join(b.projects, "invented-project-two");
    fs.mkdirSync(twin);
    fs.copyFileSync(path.join(b.projects, "invented-project", `${SESSION}.jsonl`), path.join(twin, `${SESSION}.jsonl`));
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED), "--prices", b.homeTable], b.io), EXIT.unread);
    assert.equal(b.said.err, "0 sessions have no transcript and 1 have two under the folder of projects\n");
    assert.ok(!fs.existsSync(path.join(b.home, "recount")));
  } finally {
    await server.close();
    b.done();
  }
});

test("compare_of_a_run_with_nothing_to_compare_says_so_and_exits_one", async () => {
  const b = bench();
  const table = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped");
  const server = await api(b.home, table, { events: [], sessions: [] });
  try {
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects, "--prices", fileURLToPath(SHIPPED)], b.io), EXIT.outside);
    assert.match(b.said.out, /^the verdict: nothing_compared; /);
    const published = fs.readFileSync(path.join(b.home, "recount", "1", "published.md"), "utf8");
    assert.match(published, /The verdict: nothing_compared\..*\nNeither side holds a request of known cost, so nothing was compared\./);
  } finally {
    await server.close();
    b.done();
  }
});

test("compare_without_a_daemon_of_the_user_s_own_exits_three", async () => {
  const b = bench();
  try {
    assert.equal(await main(["compare", "--run", RUN.name, "--projects", b.projects], b.io), EXIT.unread);
    assert.match(b.said.err, /no daemon of the user's own/);
  } finally {
    b.done();
  }
});
