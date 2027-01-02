// Tests of the coverage ledger. Each source is given as a fixture of its form in a tree in memory;
// the last two read this checkout, as `just tools` does on every change. They hold that every thing
// has a test or a written reason, and leave the page itself to the lane `ledger` of the night.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import {
  blank,
  capabilitiesOf,
  cell,
  commandsOf,
  definitionsOf,
  hooksOf,
  kindsOf,
  ledgerOf,
  main,
  memoryTree,
  PAGE,
  pageOf,
  readAll,
  routePattern,
  routesOf,
  rowOf,
  skippedOf,
  SOURCES,
  tagsOf,
  testsOf,
  treeOf,
  Unread,
} from "./ledger.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const SCRIPT = fileURLToPath(new URL("./ledger.mjs", import.meta.url));

/** Each source in the least form that reads, with one thing of each row that a test holds. */
const SOURCE = {
  [SOURCES.kind]: "# The ledger of kinds.\nrun run.started 1 aa bb\nrun run.started 2 cc dd\nrun run.ended 1 ee ff\n",
  "crates/hive-core/golden/run.started/v2.jsonl": "{}\n",
  "crates/hive-core/golden/run.ended/v1.jsonl": "{}\n",
  [SOURCES.route]: JSON.stringify({ paths: { "/v1/runs": { get: { operationId: "runs.list" } }, "/v1/runs/{run}": { get: { operationId: "runs.get" } } } }),
  "crates/hive-testkit/src/mock_api/examples/runs.list.json": "{}",
  "crates/hive-testkit/src/mock_api/examples/runs.get.json": "{}",
  [SOURCES.command]: [
    "# Architecture",
    "",
    "| Command | Phase | Block | In the binary | Shows |",
    "|---|---|---|---|---|",
    "| `hive runs` | 1 | B15 | yes | The runs. |",
    "| `hive import` | 1 | B13 | no | The transcripts. |",
    "",
    "After the table.",
  ].join("\n"),
  "crates/hive/fixtures/cli/forty.txt": "== after 1 ==\n-- hive runs (0)\nno run\n",
  "crates/hive/tests/cli/runs.rs": '#[test]\nfn the_runs_are_listed() {\n    ran(&["runs", "--json"]);\n    get("/v1/runs/run-1");\n}\n',
  [SOURCES.hook]: "impl HookPoint {\n    pub const READ: &'static [Self] = &[\n        Self::SessionStart,\n    ];\n}\n",
  "crates/hive-claude/fixtures/hooks/one/hooks.jsonl": '{"hook_event_name": "SessionStart"}\n',
  "crates/hive-claude/tests/hooks.rs": "#[test]\nfn a_start_is_read() {\n    read(HookPoint::SessionStart);\n}\n",
  [SOURCES.definition]: 'Kinds::new()\n    .with(project::ProjectKind)\n    .later(Later {\n        kind: "connector",\n        block: "B55",\n    })\n',
  "crates/hive-registry/tests/sketches.txt": "docs/concepts/project.md #1 toml .hive/project.toml: loads, project\n",
  "crates/hive-registry/fixtures/seeded/expected.txt": "installation/projects/lab/project.toml:2 unknown_key\n",
  [SOURCES.capability]: [
    "pub const LINES: &[(Capability, Line)] = &[",
    "    (Capability::EventStream, Line::Tests(&[\"the_sources_agree\"])),",
    '    (Capability::SteerMidTurn, Line::Elsewhere("B32 confirms it live")),',
    '    (Capability::Rewind, Line::Waits { tests: &["a_rewind"], block: "B32", rest: "none" }),',
    "];",
    "",
  ].join("\n"),
  "crates/hive-adapter/src/suite.rs": "pub fn the_sources_agree() {}\n",
};

/** The blocks of a plan, with their checklists. */
const BLOCKS = [{ id: "B14", done: [["person", "A person looks."], ["script", "The load holds."], ["script", "The week holds."]] }];

const tree = (over = {}) => memoryTree(Object.fromEntries(Object.entries({ ...SOURCE, ...over }).filter(([, v]) => v !== null)));
const line = (ledger, row, name) => ledger.rows[row].lines.find((l) => l.name === name);

test("a kind with a test is listed with its test", () => {
  const ledger = ledgerOf(tree(), BLOCKS);
  const kind = line(ledger, "kind", "run.started");
  assert.equal(kind.state, "tested");
  assert.equal(kind.about, "run, version 2", "the current version of a kind is its highest line");
  assert.equal(kind.evidence.golden, "crates/hive-core/golden/run.started/v2.jsonl");
  assert.deepEqual(ledger.missing, []);
  assert.deepEqual(ledger.problems, []);
  const page = pageOf(ledger.rows);
  assert.match(page, /\| `run\.started` \| run, version 2 \| \[crates\/hive-core\/golden\/run\.started\/v2\.jsonl\]\(\.\.\/\.\.\/crates\/hive-core\/golden\/run\.started\/v2\.jsonl\) \| tested \|/);
  // A line Ledger: is evidence too: the file that holds it.
  const tagged = ledgerOf(tree({ "crates/hive-core/golden/run.ended/v1.jsonl": null, "crates/hive-core/src/held.rs": "// Ledger: kind: run.ended\n" }), BLOCKS);
  assert.equal(line(tagged, "kind", "run.ended").evidence.line, "crates/hive-core/src/held.rs");
  assert.equal(line(tagged, "kind", "run.ended").state, "tested");
  // Its file stands in the column State, and the head of the table stays as it is.
  const head = (p) => p.split("\n").find((l) => l.startsWith("| Kind |"));
  assert.equal(head(pageOf(tagged.rows)), head(page));
  assert.match(pageOf(tagged.rows), /\| `run\.ended` \| run, version 1 \| none \| tested, by a line Ledger: in \[crates\/hive-core\/src\/held\.rs\]\(\.\.\/\.\.\/crates\/hive-core\/src\/held\.rs\) \|/);
});

test("a kind without a test and without a reason is missing, and fails the check", () => {
  const ledger = ledgerOf(tree({ "crates/hive-core/golden/run.ended/v1.jsonl": null }), BLOCKS);
  assert.equal(line(ledger, "kind", "run.ended").state, "missing");
  assert.deepEqual(ledger.missing, ["kind run.ended"]);
  assert.match(pageOf(ledger.rows), /\| `run\.ended` \| run, version 1 \| none \| missing \|/);
  // Each row that holds fails alike: a route, a command, a hook, a definition and a capability.
  const bare = ledgerOf(
    tree({
      "crates/hive-testkit/src/mock_api/examples/runs.list.json": null,
      "crates/hive-testkit/src/mock_api/examples/runs.get.json": null,
      "crates/hive/tests/cli/runs.rs": "#[test]\nfn nothing() {}\n",
      "crates/hive/fixtures/cli/forty.txt": null,
      "crates/hive-claude/fixtures/hooks/one/hooks.jsonl": null,
      "crates/hive-claude/tests/hooks.rs": null,
      "crates/hive-registry/tests/sketches.txt": null,
      "crates/hive-registry/fixtures/seeded/expected.txt": null,
      "crates/hive-adapter/src/suite.rs": null,
    }),
    BLOCKS,
  );
  assert.deepEqual(bare.missing, ["route runs.list", "route runs.get", "command runs", "hook SessionStart", "definition project", "capability EventStream"]);
  // The rows that list fail nothing.
  assert.equal(line(bare, "line", "B14.2").state, "not named");
});

test("a kind with a written reason is listed with its reason, and a kind of a later block waits for it", () => {
  const ledger = ledgerOf(
    tree({ "crates/hive-core/golden/run.ended/v1.jsonl": null, "crates/hive-core/src/kinds.rs": "/// Ledger: kind: run.ended: untested: its golden file waits for the store of B08\n" }),
    BLOCKS,
  );
  assert.equal(line(ledger, "kind", "run.ended").state, "untested: its golden file waits for the store of B08");
  assert.deepEqual(ledger.missing, []);
  const later = line(ledger, "definition", "connector");
  assert.equal(later.state, "waits for B55");
  assert.equal(line(ledger, "command", "import").state, "waits for B13", "a command not in the binary waits for its block");
  assert.equal(line(ledger, "capability", "Rewind").state, "waits for B32");
  assert.equal(line(ledger, "capability", "SteerMidTurn").state, "untested: B32 confirms it live", "a reason of the suite is a written reason");
  // A thing that waits waits, whatever names it.
  assert.deepEqual(rowOf([{ name: "x", waits: "B40", evidence: { test: "a.rs" } }]).lines[0].state, "waits for B40");
  assert.match(pageOf(ledger.rows), /\| `connector` \| none \| none \| waits for B55 \|/);
});

test("a line Ledger: names evidence, or a reason after untested:", () => {
  assert.deepEqual(tagsOf("// Ledger: route: runs.get\n", "a.rs"), { tags: [{ row: "route", thing: "runs.get", file: "a.rs", line: 1 }], problems: [] });
  assert.deepEqual(tagsOf("x\r\n  # Ledger: hook: Stop: untested: the harness gives it no fixture  \n", "b.toml").tags, [
    { row: "hook", thing: "Stop", file: "b.toml", line: 2, reason: "the harness gives it no fixture" },
  ]);
  for (const bad of ["// Ledger: route: runs.get: untested:", "// Ledger: route: runs.get: untested:   ", "// Ledger: route: runs get", "// Ledger: route: runs.get: tested by x", "// Ledger: route: "]) {
    const got = tagsOf(bad, "c.rs");
    assert.deepEqual(got.tags, [], bad);
    assert.match(got.problems[0], /^c\.rs:1: a line Ledger: names evidence/, bad);
  }
  // A row that the ledger does not have is prose, as a page that names the form says it.
  assert.deepEqual(tagsOf("A line `Ledger: <row>: <thing>` and Ledger::new() and Ledger: none.", "d.md"), { tags: [], problems: [] });
  // A line that names no thing of its row is a problem of the ledger, and so is one that a row of lists names untested.
  const ledger = ledgerOf(tree({ "crates/hive/src/x.rs": "// Ledger: route: runs.gone\n// Ledger: line: B14.3\n" }), BLOCKS);
  assert.deepEqual(ledger.problems, ["crates/hive/src/x.rs:1: Ledger: route: runs.gone names no route of the ledger"]);
  assert.equal(line(ledger, "line", "B14.3").state, "named");
  assert.equal(line(ledger, "line", "B14.3").evidence.line, "crates/hive/src/x.rs");
  assert.equal(line(ledger, "line", "B14.2").state, "not named");
  assert.equal(ledger.rows.line.lines.length, 2, "only the lines of kind script are listed");
  // The tools of the ledger and its page name the form, and are not read for it.
  const quiet = ledgerOf(tree({ "tools/ledger/x.test.mjs": "// Ledger: route: runs.gone\n", [PAGE]: "Ledger: route: runs.gone\n" }), BLOCKS);
  assert.deepEqual(quiet.problems, []);
});

test("each source of a row is read from a fixture of its form, and a source that does not read fails", () => {
  const t = tree();
  const tests = testsOf(t);
  assert.deepEqual(kindsOf(t).map((k) => k.name), ["run.started", "run.ended"]);
  assert.deepEqual(routesOf(t, tests).map((r) => [r.name, r.about]), [["runs.list", "GET `/v1/runs`"], ["runs.get", "GET `/v1/runs/{run}`"]]);
  assert.deepEqual(commandsOf(t, tests).map((c) => [c.name, c.waits ?? null, c.evidence.snapshot, c.evidence.test]), [
    ["runs", null, "crates/hive/fixtures/cli/forty.txt", "crates/hive/tests/cli/runs.rs"],
    ["import", "B13", null, null],
  ]);
  assert.deepEqual(hooksOf(t, tests)[0].evidence, { fixture: "crates/hive-claude/fixtures/hooks/one/hooks.jsonl", test: "crates/hive-claude/tests/hooks.rs" });
  assert.deepEqual(definitionsOf(t).map((d) => [d.name, d.waits ?? null, d.evidence.loads, d.evidence.refused]), [
    ["project", null, "crates/hive-registry/tests/sketches.txt", "crates/hive-registry/fixtures/seeded/expected.txt"],
    ["connector", "B55", null, null],
  ]);
  assert.deepEqual(capabilitiesOf(t).map((c) => [c.name, c.evidence.tests, c.reason ?? null, c.waits ?? null]), [
    ["EventStream", "crates/hive-adapter/src/suite.rs", null, null],
    ["SteerMidTurn", null, "B32 confirms it live", null],
    ["Rewind", null, null, "B32"],
  ]);
  // A test of a source file is its module of tests: the code above it is no evidence.
  const src = tree({ "crates/hive/tests/cli/runs.rs": null, "crates/hive/src/cli/runs.rs": 'const WORDS: &[&str] = &["runs"];\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n' });
  assert.equal(commandsOf(src, testsOf(src))[0].evidence.test, null);
  const inMod = tree({ "crates/hive/tests/cli/runs.rs": null, "crates/hive/src/cli/runs.rs": '#[cfg(test)]\nmod tests {\n    fn t() { ran(&["runs"]); }\n}\n' });
  assert.equal(commandsOf(inMod, testsOf(inMod))[0].evidence.test, "crates/hive/src/cli/runs.rs");
  // A test of a named capability that no file defines is no evidence.
  assert.equal(capabilitiesOf(tree({ "crates/hive-adapter/src/suite.rs": "pub fn another() {}\n" }))[0].evidence.tests, null);
  // A capability is tested only where every test that it names is defined, not where one of them is.
  const half = SOURCE[SOURCES.capability].replace('Line::Tests(&["the_sources_agree"])', 'Line::Tests(&["the_sources_agree", "a_test_never_written"])');
  assert.equal(capabilitiesOf(tree({ [SOURCES.capability]: half }))[0].evidence.tests, null);
  assert.deepEqual(ledgerOf(tree({ [SOURCES.capability]: half }), BLOCKS).missing, ["capability EventStream"]);
  // A comment between the fields of a .later(...), or beside a line of READ, is no part of it.
  const commented = 'Kinds::new()\n    // B11\n    .with(project::ProjectKind)\n    .later(Later {\n        // the connectors\n        kind: "connector", /* a later block */\n        block: "B55",\n    })\n';
  assert.deepEqual(definitionsOf(tree({ [SOURCES.definition]: commented })).map((d) => [d.name, d.waits ?? null]), [["project", null], ["connector", "B55"]]);
  const noted = "pub const READ: &'static [Self] = &[\n    // the start, and Self::Old once\n    Self::SessionStart, /* , */\n];\n";
  assert.deepEqual(hooksOf(tree({ [SOURCES.hook]: noted }), []).map((h) => h.name), ["SessionStart"]);

  const fails = [
    [{ [SOURCES.kind]: null }, kindsOf, /ledger\.txt: is not in the checkout/],
    [{ [SOURCES.kind]: "# only a comment\n" }, kindsOf, /holds no kind/],
    [{ [SOURCES.kind]: "run run.started one aa bb\n" }, kindsOf, /line 1 is not a line of a kind/],
    [{ [SOURCES.route]: "{" }, routesOf, /openapi\.json: does not parse/],
    [{ [SOURCES.route]: "{}" }, routesOf, /has no paths/],
    [{ [SOURCES.route]: JSON.stringify({ paths: { "/v1/x": { get: {} } } }) }, routesOf, /GET \/v1\/x has no operationId/],
    [{ [SOURCES.route]: JSON.stringify({ paths: {} }) }, routesOf, /has no operation/],
    [{ [SOURCES.command]: "# Architecture\n" }, commandsOf, /has no table of commands/],
    [{ [SOURCES.command]: "| Command | Phase | Block | In the binary | Shows |\n|---|---|---|---|---|\n| `hive runs` | 1 | B15 | maybe | x |\n" }, commandsOf, /is not a row of a command/],
    [{ [SOURCES.hook]: "pub enum HookPoint {}\n" }, hooksOf, /has no list READ/],
    [{ [SOURCES.hook]: "pub const READ: &'static [Self] = &[];\n" }, hooksOf, /lists no point/],
    [{ [SOURCES.definition]: 'Kinds::new().later(Later { kind: "connector", block: "B55" })\n' }, definitionsOf, /has no kind built/],
    [{ [SOURCES.definition]: "Kinds::new()\n    .with(project::ProjectKind)\n    .with(crate::kinds::role::RoleKind)\n" }, definitionsOf, /holds 2 calls \.with\(\.\.\.\) or \.later\(\.\.\.\) and the ledger reads 1/],
    [{ [SOURCES.definition]: "Kinds::new()\n    .with(project::ProjectKind)\n    .with(prices::PricesKind::new())\n" }, definitionsOf, /holds 2 calls/],
    [{ [SOURCES.definition]: 'Kinds::new()\n    .with(project::ProjectKind)\n    .later(Later { block: "B55", kind: "connector" })\n' }, definitionsOf, /holds 2 calls/],
    [{ [SOURCES.hook]: "pub const READ: &'static [Self] = &[\n    Self::SessionStart,\n    HookPoint::Stop,\n];\n" }, hooksOf, /lists 2 points in READ and the ledger reads 1/],
    [{ [SOURCES.capability]: "pub enum Line {}\n" }, capabilitiesOf, /has no LINES/],
    [{ [SOURCES.capability]: "pub const LINES: &[(Capability, Line)] = &[\n];\n" }, capabilitiesOf, /lists no capability/],
    [{ [SOURCES.capability]: "pub const LINES: &[(Capability, Line)] = &[\n    (Capability::X, Line::Other),\n];\n" }, capabilitiesOf, /the line of X is no Line::Tests/],
  ];
  for (const [over, reader, message] of fails) {
    const broken = tree(over);
    assert.throws(() => reader(broken, testsOf(broken)), (e) => e instanceof Unread && message.test(e.message), String(message));
    assert.throws(() => ledgerOf(broken, BLOCKS), Unread, "the whole ledger fails with the source");
  }
});

test("a route is asked by a test that names its path, with each parameter as any one name", () => {
  const p = routePattern("/v1/runs/{run}");
  for (const text of ['get("/v1/runs/run-1")', "format!(\"/v1/runs/{id}\")", "`/v1/runs/${run}`", 'get("/v1/runs/{}?after=2")', "/v1/runs/{run}"]) assert.ok(p.test(text), text);
  for (const text of ['get("/v1/runs")', 'get("/v1/runs/run-1/tree")', 'get("/v1/runs/")', "/v2/runs/run-1"]) assert.ok(!p.test(text), text);
  const list = routePattern("/v1/runs");
  assert.ok(list.test('get("/v1/runs?limit=2")'));
  assert.ok(!list.test('get("/v1/runs/run-1")'), "a longer path is another route");
  assert.ok(!list.test('get("/v1/runsx")'));
  // Only the path of the route counts: a test of another path holds only that one.
  const only = tree({ "crates/hive/tests/cli/runs.rs": '#[test]\nfn t() { get("/v1/runs/run-7"); }\n' });
  const routes = routesOf(only, testsOf(only));
  assert.deepEqual(routes.map((r) => r.evidence.test), [null, "crates/hive/tests/cli/runs.rs"]);
});

test("a test that a cfg of a system leaves out is listed with the reason of its doc", () => {
  const t = tree({
    "crates/hive/src/home.rs": [
      "fn code() {}",
      "",
      "    /// A link stands only where the system lets the test make one.",
      "    /// So it runs on Unix alone.",
      "    #[test]",
      "    #[cfg(unix)]",
      "    fn a_link_is_refused() {}",
      "",
      "    #[cfg_attr(",
      "        windows,",
      '        ignore = "the pipe of Windows takes no signal"',
      "    )]",
      "    #[test]",
      "    fn a_signal_ends_it() {}",
      "",
      "    #[cfg(target_os = \"macos\")]",
      "    #[tokio::test]",
      "    async fn bare() {}",
      "",
      "    #[cfg(unix)]",
      "    fn not_a_test() {}",
      "",
      "    #[test]",
      "    #[cfg(feature = \"x\")]",
      "    fn a_feature_is_no_system() {}",
    ].join("\n"),
    "crates/hive/tests/unix_only.rs": "//! The signals of Unix, which Windows does not send.\n#![cfg(unix)]\n#[test]\nfn t() {}\n",
    // A module with a body that a cfg leaves out, with a brace in a string and a comment that the count of its braces passes over.
    "crates/hive/tests/cli/console.rs": [
      "#[test]",
      "fn everywhere() {}",
      "",
      "/// The console of Windows, which no other system has.",
      "#[cfg(windows)]",
      "mod windows {",
      '    const OPEN: &str = "{"; // }',
      "    const BRACE: char = '{';",
      "",
      "    #[test]",
      "    fn a_name_shows_on_a_console() {}",
      "}",
      "",
      "#[test]",
      "fn after_the_module() {}",
    ].join("\n"),
    // A module declared under a cfg, whose file holds the tests, and a module declared in it.
    "crates/hive/src/daemon/mod.rs": "pub mod lock;\n#[cfg(windows)]\npub mod session;\n",
    "crates/hive/src/daemon/lock.rs": "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_lock_everywhere() {}\n}\n",
    "crates/hive/src/daemon/session.rs": "//! The end of the session of the user on Windows.\n//!\n//! More of it.\n\nmod window;\n\n#[cfg(test)]\nmod tests {\n    /// The end stops the daemon.\n    #[test]\n    fn the_end_stops_the_daemon() {}\n\n    #[test]\n    fn called_off() {}\n}\n",
    "crates/hive/src/daemon/session/window.rs": "#[test]\nfn a_window_is_made() {}\n",
  });
  assert.deepEqual(
    skippedOf(t).map((s) => [s.name, s.about, s.reason ?? null]),
    [
      ["hive the_end_stops_the_daemon", "windows, by mod session", "The end stops the daemon."],
      ["hive called_off", "windows, by mod session", "The end of the session of the user on Windows."],
      ["hive a_window_is_made", "windows, by mod session", "The end of the session of the user on Windows."],
      ["hive a_link_is_refused", "unix", "A link stands only where the system lets the test make one. So it runs on Unix alone."],
      ["hive a_signal_ends_it", "ignored on windows", "the pipe of Windows takes no signal"],
      ["hive bare", 'target_os = "macos"', null],
      ["hive a_name_shows_on_a_console", "windows, by mod windows", "The console of Windows, which no other system has."],
      ["crates/hive/tests/unix_only.rs", "unix", "The signals of Unix, which Windows does not send."],
    ],
  );
  // Without a doc, a test of a module that a cfg leaves out is still listed, with no reason.
  const bare = tree({ "crates/hive/tests/cli/console.rs": "#[cfg(windows)]\nmod windows {\n    #[test]\n    fn a_name_shows() {}\n}\n" });
  assert.deepEqual(skippedOf(bare).map((s) => [s.name, s.reason ?? null]), [["hive a_name_shows", null]]);
  const ledger = ledgerOf(t, BLOCKS);
  assert.deepEqual(ledger.rows.skipped.lines.map((l) => l.state), ["listed", "listed", "listed", "listed", "listed", "no reason given", "listed", "listed"]);
  assert.deepEqual(ledger.missing, [], "a test without a reason fails nothing");
  // A reason is one cell of the table: its bars and its backslashes are escaped, on one line.
  assert.equal(cell("a | b \\ c\n  d"), "a \\| b \\\\ c d");
  // A span of code shows its backslashes and its < as they are; outside one, a < is no tag.
  assert.equal(cell("read `<folder>\\CON|x` as <folder>\\CON"), "read `<folder>\\CON\\|x` as &lt;folder>\\\\CON");
  // Comments, strings and characters are blanked in place, and a lifetime is not a character.
  assert.equal(blank("a /* { */ \"{\\\"\" '{' r#\"}\"# 'b: x // }\ny"), "a         \"   \" ' ' r#\" \"# 'b: x     \ny");
  assert.equal(blank('x("//") // y', false), 'x("//")     ');
  assert.match(pageOf(ledger.rows), /\| `hive bare` \| target_os = "macos" \| \[crates\/hive\/src\/home\.rs\]\(\.\.\/\.\.\/crates\/hive\/src\/home\.rs\) \| no reason given \|/);
});

test("the command writes the page, or the file that --out names, and its check ends with 1 on a page that differs and with 2 on a source that does not read", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ledger-"));
  try {
    const errors = [];
    const said = [];
    const run = (argv, read) => main(argv, { root: dir, read, error: (m) => errors.push(m), log: (m) => said.push(m) });
    const good = async () => ledgerOf(tree(), BLOCKS);
    const page = pageOf(ledgerOf(tree(), BLOCKS).rows);
    const at = path.join(dir, PAGE);
    fs.mkdirSync(path.dirname(at), { recursive: true });
    assert.equal(await run(["check"], good), 1, "a page that is not there differs");
    assert.match(errors.pop(), /is not what the ledger writes from this checkout: run node tools\/ledger\/ledger\.mjs write\.$/);
    said.splice(0);
    assert.equal(await run(["write"], good), 0);
    assert.equal(fs.readFileSync(at, "utf8"), page);
    assert.equal(await run(["check"], good), 0);
    // Both print what each section holds in all, which the page does not hold.
    const totals = ["kind: 2 in all: 2 tested.", "route: 2 in all: 2 tested.", "command: 2 in all: 1 tested, 1 waits.", "hook: 1 in all: 1 tested.", "definition: 2 in all: 1 tested, 1 waits.", "capability: 3 in all: 1 tested, 1 untested, 1 waits.", "skipped: 0 in all: none.", "line: 2 in all: 2 not named."];
    assert.deepEqual(said.splice(0), [...totals, ...totals]);
    assert.doesNotMatch(page, /\d in all/);
    fs.writeFileSync(at, page.replace(/\n/g, "\r\n"));
    assert.equal(await run(["check"], good), 0, "a page with the line endings of Windows is the same page");
    assert.deepEqual(errors, []);
    fs.writeFileSync(at, page + "A line by hand.\n");
    assert.equal(await run(["check"], good), 1);
    assert.match(errors.pop(), /is not what the ledger writes/);
    const out = path.join(dir, "elsewhere.md");
    assert.equal(await run(["write", "--out", out], good), 0);
    assert.equal(fs.readFileSync(out, "utf8"), page);
    assert.equal(fs.readFileSync(at, "utf8"), page + "A line by hand.\n", "--out leaves the page alone");
    assert.equal(await run(["check"], async () => { throw new Unread("x.rs: does not read"); }), 2);
    assert.equal(await run(["write"], async () => { throw new Unread("x.rs: does not read"); }), 2);
    assert.equal(fs.readFileSync(at, "utf8"), page + "A line by hand.\n", "a source that does not read writes no page");
    assert.deepEqual(errors.splice(0), ["The ledger could not be read: x.rs: does not read", "The ledger could not be read: x.rs: does not read"]);
    const missing = async () => ledgerOf(tree({ "crates/hive-core/golden/run.ended/v1.jsonl": null }), BLOCKS);
    fs.writeFileSync(at, pageOf((await missing()).rows));
    assert.equal(await run(["check"], missing), 1, "a missing thing fails a page that is the same");
    assert.equal(await run(["write"], missing), 1, "and fails the write, which still writes the page");
    assert.deepEqual(errors.splice(0), ["missing: kind run.ended has neither a test nor a written reason", "missing: kind run.ended has neither a test nor a written reason"]);
    for (const bad of [[], ["read"], ["check", "--out", "x"], ["write", "--out"], ["write", "--to", "x"]]) {
      assert.equal(await run(bad, good), 2, bad.join(" "));
      assert.match(errors.pop(), /^Usage: /);
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

/**
 * The changes from the lines of one text to those of another, by their longest common run of
 * lines: each as the lines [from, to) of the first text that it takes away, and the lines that it
 * puts in their place.
 * @param {string[]} a
 * @param {string[]} b
 */
function changes(a, b) {
  const common = Array.from({ length: a.length + 1 }, () => new Int32Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) common[i][j] = a[i] === b[j] ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
  const out = [];
  let at = null;
  for (let i = 0, j = 0; i < a.length || j < b.length; ) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      if (at) out.push(at);
      at = null;
      i++;
      j++;
    } else if (j < b.length && (i === a.length || common[i][j + 1] >= common[i + 1][j])) {
      at ??= { from: i, to: i, lines: [] };
      at.lines.push(b[j++]);
    } else {
      at ??= { from: i, to: i, lines: [] };
      at.to = ++i;
    }
  }
  if (at) out.push(at);
  return out;
}

/**
 * The merge of two texts that each changed a base, as git merges them: the changes of the two
 * sides go in where no change of one side touches a change of the other, with no line of the base
 * between them that neither changed. Where two do, the merge is a conflict, and it gives null.
 * @param {string} base
 * @param {string} ours
 * @param {string} theirs
 */
function merge(base, ours, theirs) {
  const lines = base.split("\n");
  const [a, b] = [changes(lines, ours.split("\n")), changes(lines, theirs.split("\n"))];
  if (a.some((x) => b.some((y) => x.from <= y.to && y.from <= x.to))) return null;
  for (const c of [...a, ...b].sort((x, y) => y.from - x.from)) lines.splice(c.from, c.to - c.from, ...c.lines);
  return lines.join("\n");
}

test("two changes that add different things beside each other merge on the page without a conflict, and give the page of both", () => {
  // The merge of this test meets a conflict where git meets one.
  assert.equal(merge("a\nb\nc\n", "a\nB\nc\n", "a\nb\nC\n"), null, "two changes on neighbouring lines meet");
  assert.equal(merge("a\nb\nc\nd\n", "A\nb\nc\nd\n", "a\nb\nc\nD\n"), "A\nb\nc\nD\n");
  assert.equal(merge("a\nb\n", "a\nx\nb\n", "a\ny\nb\n"), null, "two lines put in at one place meet");
  // Each change adds a kind at the end of the ledger of kinds, as a block adds one, with its golden file.
  const kinds = SOURCE[SOURCES.kind];
  const agent = { "crates/hive-core/golden/agent.started/v1.jsonl": "{}\n" };
  const tool = { "crates/hive-core/golden/tool.called/v1.jsonl": "{}\n" };
  const page = (over) => pageOf(ledgerOf(tree(over), BLOCKS).rows);
  const base = page({});
  const ours = page({ [SOURCES.kind]: kinds + "agent agent.started 1 aa bb\n", ...agent });
  const theirs = page({ [SOURCES.kind]: kinds + "tool tool.called 1 aa bb\n", ...tool });
  const both = page({ [SOURCES.kind]: kinds + "agent agent.started 1 aa bb\ntool tool.called 1 aa bb\n", ...agent, ...tool });
  assert.equal(merge(base, ours, theirs), both);
  // A change to the state of one thing beside the addition of another merges too.
  const ended = page({ [SOURCES.kind]: kinds + "tool tool.called 1 aa bb\n", ...tool, "crates/hive-core/golden/run.ended/v1.jsonl": null, "crates/hive-core/src/kinds.rs": "// Ledger: kind: run.ended: untested: the store of B08\n" });
  const changed = page({ "crates/hive-core/golden/run.ended/v1.jsonl": null, "crates/hive-core/src/kinds.rs": "// Ledger: kind: run.ended: untested: the store of B08\n" });
  assert.equal(merge(base, changed, theirs), ended);
  // No line counts the things, so none changes with each of them.
  assert.doesNotMatch(both, /\d in all/);
});

test("the rows of a section are in the order of their names, whatever order the source gives", () => {
  const shuffled = "# The ledger of kinds.\nrun run.ended 1 ee ff\nrun run.started 2 cc dd\nrun run.started 1 aa bb\n";
  const rows = (p) => p.split("\n").filter((l) => /^\| `run\./.test(l));
  assert.deepEqual(rows(pageOf(ledgerOf(tree({ [SOURCES.kind]: shuffled }), BLOCKS).rows)), rows(pageOf(ledgerOf(tree(), BLOCKS).rows)));
  assert.deepEqual(rows(pageOf(ledgerOf(tree(), BLOCKS).rows)).map((l) => l.split(" ")[1]), ["`run.ended`", "`run.started`"], "the source gives run.started first");
  // A name that is the same in two rows is ordered by its file.
  const twice = ledgerOf(tree({ "crates/hive/src/b.rs": '#[cfg(windows)]\n#[test]\nfn twice() {}\n', "crates/hive/src/a.rs": '#[cfg(unix)]\n#[test]\nfn twice() {}\n' }), BLOCKS);
  const skipped = pageOf(twice.rows).split("\n").filter((l) => l.startsWith("| `hive twice`"));
  assert.deepEqual(skipped.map((l) => /\| \[(crates\/hive\/src\/\w\.rs)\]/.exec(l)[1]), ["crates/hive/src/a.rs", "crates/hive/src/b.rs"]);
  // Evidence that the section has no column for fails the page, and is not dropped.
  assert.throws(() => pageOf({ ...twice.rows, hook: { lines: [{ name: "x", evidence: { other: "a.rs" }, state: "tested" }] } }), /no column for the evidence other of x/);
});

/** The tree of this checkout, read once for the two tests that read it. */
let checkout;
const checkoutTree = () => (checkout ??= treeOf(ROOT));

/** A tree with some of its files replaced or added. */
const overlay = (base, texts) => {
  const files = [...new Set([...base.files, ...Object.keys(texts)])].sort();
  const text = (f) => (f in texts ? texts[f] : base.text(f));
  return { files, has: (f) => f in texts || base.has(f), text, source: (f) => (f in texts ? texts[f] : base.source(f)) };
};

test("every thing of this checkout has a test or a written reason, whatever the page holds, which the night compares", async () => {
  const ledger = await readAll(ROOT, checkoutTree());
  assert.deepEqual(ledger.problems, [], "every line Ledger: names a thing of its row");
  assert.deepEqual(ledger.missing, [], "every thing has a test or a written reason");
  for (const row of ["kind", "route", "command", "hook", "definition", "capability"]) assert.ok(ledger.rows[row].lines.length > 0, `the row ${row} reads its things`);
  const usage = spawnSync(process.execPath, [SCRIPT, "check", "--out", "x"], { encoding: "utf8" });
  assert.equal(usage.status, 2);
  assert.match(usage.stderr, /^Usage: /);
});

test("a new event kind without a golden file fails the check: the seeded fault", async () => {
  const { load } = await import("../../plan/lib.mjs");
  const base = checkoutTree();
  // A kind that Hive never gets: a name that it might have would be there one day, with its golden file.
  const kind = "run.seeded_by_this_test";
  assert.ok(!base.source(SOURCES.kind).includes(kind));
  const seeded = overlay(base, { [SOURCES.kind]: `${base.source(SOURCES.kind)}run ${kind} 1 aa bb\n` });
  const ledger = ledgerOf(seeded, load().blocks);
  assert.deepEqual(ledger.missing, [`kind ${kind}`]);
  assert.equal(line(ledger, "kind", kind).state, "missing");
});
