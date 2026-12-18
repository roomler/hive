// Tests of the lanes of the night. No cargo runs here: a stand-in writes the report that nextest
// would write.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { main as ledger, PAGE, pageOf, ROWS, Unread } from "../ledger/ledger.mjs";
import { casesOf, commandsOf, filterOf, imageOf, LOAD, LOAD_SECONDS, OUT, resultOf, runLane, runLedger, SCALE_VAR, SECONDS_VAR, SOAK, targetsOf, testTargetsOf } from "./lane.mjs";
import { outcomesOf } from "./record.mjs";

/** A report of nextest, in its form of JUnit, with invented tests. */
const REPORT = `<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="5" failures="1" errors="0">
    <testsuite name="hive-store::sqlite" tests="2" disabled="0" errors="0" failures="1">
        <testcase name="soak::a_week_is_taken" classname="hive-store::sqlite" time="12.500">
            <system-out>hive-budget {&quot;budget&quot;:&quot;soak.week&quot;}&#10;a &lt;b&gt; &amp; c</system-out>
        </testcase>
        <testcase name="soak::the_reads_of_a_week" classname="hive-store::sqlite" time="3.25">
            <failure type="test failure">it did not hold</failure>
            <rerunFailure type="test failure">nor again</rerunFailure>
        </testcase>
    </testsuite>
    <testsuite name="hive" tests="3" disabled="0" errors="0" failures="0">
        <testcase name="cli::a_flaky_one" classname="hive" time="0.1">
            <flakyFailure type="test failure">once</flakyFailure>
        </testcase>
        <testcase name="cli::quiet" classname="hive" time="0.010"/>
        <testcase name="cli::left_out" classname="hive" time="0"><skipped/></testcase>
    </testsuite>
</testsuites>
`;

test("the measure lane runs the budgets each try and the soak once, at its scale, built for release", () => {
  const commands = commandsOf("measure", { scale: 4, tries: 2 });
  assert.deepEqual(commands.map((c) => [c.ticket, c.argv.at(-1)]), [["budgets", LOAD], ["budgets", LOAD], ["soak", SOAK]]);
  assert.deepEqual(commands[0].env, { [SECONDS_VAR]: String(LOAD_SECONDS) });
  assert.deepEqual(commands.at(-1)?.env, { [SCALE_VAR]: "4" });
  for (const { argv } of commands) {
    assert.deepEqual(argv.slice(0, 3), ["cargo", "nextest", "run"]);
    for (const [flag, value] of [["--profile", "nightly"], ["--cargo-profile", "release"], ["--run-ignored", "all"], ["--test-threads", "1"]]) assert.equal(argv[argv.indexOf(flag) + 1], value, `${flag} ${value}`);
  }
  const [tests] = commandsOf("tests");
  assert.equal(tests.ticket, "tests");
  assert.ok(tests.argv.includes("--no-fail-fast") && tests.argv.includes("--workspace") && !tests.argv.includes("--run-ignored"), "the tests lane runs every test that a change runs, and no ignored one");
  assert.throws(() => commandsOf("model"), /model is no lane of this script/);
});

test("the outcomes of a report of nextest tell a flaky test from a failure, and keep what a test printed", () => {
  const cases = casesOf(REPORT);
  assert.deepEqual(
    cases.map((c) => [c.test, c.outcome, c.seconds]),
    [
      ["hive-store::sqlite soak::a_week_is_taken", "passed", 12.5],
      ["hive-store::sqlite soak::the_reads_of_a_week", "failed", 3.25],
      ["hive cli::a_flaky_one", "flaky", 0.1],
      ["hive cli::quiet", "passed", 0.01],
      ["hive cli::left_out", "skipped", 0],
    ],
  );
  assert.equal(cases[0].out, 'hive-budget {"budget":"soak.week"}\na <b> & c');
  assert.equal(casesOf(REPORT.replace(/&lt;b&gt; &amp; c/, "<![CDATA[x < y & z]]>"))[0].out, 'hive-budget {"budget":"soak.week"}\na x < y & z');
  assert.throws(() => casesOf("<html></html>"), /no <testsuites>/);
  assert.throws(() => casesOf('<testsuites><testcase time="1"/></testsuites>'), /no name or no classname/);
});

test("a lane fails on a test that failed every try, and on a run that ended before any test failed", () => {
  const cases = casesOf(REPORT);
  const of = { lane: "measure", ticket: "soak", system: "linux-x86_64", night: "2027-03-07" };
  const result = resultOf(of, [{ code: 100, cases, report: "soak-linux-x86_64.xml" }]);
  assert.equal(result.passed, false);
  assert.deepEqual(result.failures, ["linux-x86_64: hive-store::sqlite soak::the_reads_of_a_week"]);
  assert.deepEqual(result.flaky, ["hive cli::a_flaky_one"]);
  assert.equal(result.lane, "soak");
  const clean = casesOf(REPORT.replace(/<failure[^]*?<\/rerunFailure>/, ""));
  assert.equal(resultOf(of, [{ code: 0, cases: clean, report: "x.xml" }]).passed, true, "a flaky test fails no lane");
  const unbuilt = resultOf(of, [{ code: 101, cases: null, report: null }]);
  assert.deepEqual(unbuilt.failures, ["linux-x86_64: nextest ended with code 101, and its report names no test that failed"]);
  assert.deepEqual(unbuilt.reports, []);
  assert.deepEqual(resultOf(of, [{ code: null, cases: [], report: null }]).failures, ["linux-x86_64: nextest ended with a signal, and its report names no test that failed"]);
});

test("the filter of a lane names a test binary only where the workspace holds one of that name", () => {
  const metadata = {
    packages: [
      { targets: [{ name: "hive", kind: ["lib"] }, { name: "load", kind: ["bin"] }, { name: "daemon", kind: ["test"] }] },
      { targets: [{ name: "soak", kind: ["test"] }, { name: "soak_bench", kind: ["bench"] }] },
    ],
  };
  const targets = testTargetsOf(metadata);
  assert.deepEqual([...targets].sort(), ["daemon", "soak"], "only test targets count: a binary named load is none");
  assert.equal(filterOf("load", targets), LOAD);
  assert.equal(filterOf("soak", targets), `binary_id(/::soak$/) | (${SOAK})`);
  assert.deepEqual(commandsOf("measure", { tries: 1, targets }).map((c) => c.argv.at(-1)), [LOAD, `binary_id(/::soak$/) | (${SOAK})`]);
  assert.deepEqual(commandsOf("measure", { tries: 1 }).map((c) => c.argv.at(-1)), [LOAD, SOAK], "with no test target named, no binary is named");
  for (const c of commandsOf("measure", { tries: 1 })) assert.doesNotMatch(c.argv.at(-1) ?? "", /binary_id/, "with no test target named, no binary is named");
  for (const argv of commandsOf("measure", { tries: 1, targets: new Set(["load"]) }).map((c) => c.argv.at(-1) ?? "")) {
    for (const [, name] of argv.matchAll(/binary_id\(\/::(\w+)\$\//g)) assert.ok(name === "load", `${argv} names only a binary that is there`);
  }
});

test("the lane measure reads the test targets of the workspace from cargo metadata, and the lane tests reads none", () => {
  /** @type {[string[], string][]} */
  const ran = [];
  const run = (/** @type {string[]} */ argv, /** @type {string} */ cwd) => (ran.push([argv, cwd]), JSON.stringify({ packages: [{ targets: [{ name: "soak", kind: ["test"] }, { name: "hive", kind: ["bin"] }] }] }));
  assert.deepEqual([...targetsOf("measure", "work", run)], ["soak"]);
  assert.deepEqual(ran, [[["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], "work"]]);
  assert.deepEqual([...targetsOf("tests", "work", run)], []);
  assert.equal(ran.length, 1, "the lane tests runs no cargo metadata");
});

test("a lane writes the result of each of its tickets and the report of each run, and says whether it passed", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-lane-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const target = path.join(root, "target");
  /** @type {string[][]} */
  const ran = [];
  const spawn = (/** @type {string[]} */ argv, /** @type {Record<string, string>} */ env) => {
    ran.push([argv.at(-1) ?? "", JSON.stringify(env)]);
    const soak = argv.at(-1) === SOAK;
    fs.mkdirSync(path.join(target, "nextest", "nightly"), { recursive: true });
    fs.writeFileSync(path.join(target, "nextest", "nightly", "junit.xml"), soak ? REPORT : REPORT.replace(/<failure[^]*?<\/rerunFailure>/, ""));
    return soak ? 100 : 0;
  };
  const passed = runLane("measure", { system: "macos-arm64", night: "2027-03-07", scale: 2, tries: 2, root, target }, spawn);
  assert.equal(passed, false, "the soak failed, so the lane fails");
  assert.equal(ran.length, 3);
  assert.deepEqual(fs.readdirSync(path.join(root, OUT)).sort(), ["budgets-macos-arm64-1.xml", "budgets-macos-arm64-2.xml", "budgets-macos-arm64.json", "soak-macos-arm64.json", "soak-macos-arm64.xml"]);
  const budgets = JSON.parse(fs.readFileSync(path.join(root, OUT, "budgets-macos-arm64.json"), "utf8"));
  assert.deepEqual([budgets.lane, budgets.of, budgets.system, budgets.night, budgets.passed, budgets.reports], ["budgets", "measure", "macos-arm64", "2027-03-07", true, ["budgets-macos-arm64-1.xml", "budgets-macos-arm64-2.xml"]]);
  const soak = JSON.parse(fs.readFileSync(path.join(root, OUT, "soak-macos-arm64.json"), "utf8"));
  assert.equal(soak.passed, false);
  assert.throws(() => runLane("tests", { system: "a machine", night: "2027-03-07", root, target }, spawn), /as the matrix names it/);
});

test("the result names the image of a hosted runner, and none on a machine that names none", () => {
  assert.equal(imageOf({ ImageOS: "ubuntu24", ImageVersion: "20270301.1" }), "ubuntu24-20270301.1");
  assert.equal(imageOf({ ImageOS: "ubuntu24" }), null);
  assert.equal(imageOf({}), null);
  const of = { lane: "measure", ticket: "budgets", system: "linux-x86_64", night: "2027-03-07" };
  assert.equal(resultOf({ ...of, image: "ubuntu24-20270301.1" }, []).image, "ubuntu24-20270301.1");
  assert.equal(resultOf(of, []).image, null);
});

test("the lane ledger fails where the page differs from what the generator writes, or a thing is missing, and its ticket names each line", async (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-lane-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  // The ledger of a checkout with nothing in it: the check of the ledger itself, on a reader that a test gives.
  const empty = { rows: Object.fromEntries(ROWS.map((row) => [row, { lines: [] }])), missing: [], problems: [] };
  const on = (/** @type {() => Promise<any>} */ read) => (/** @type {string[]} */ argv, /** @type {any} */ io) => ledger(argv, { ...io, read });
  const quiet = { log: () => {}, error: () => {} };
  const how = { system: "linux-x86_64", night: "2027-03-07", image: "ubuntu24-20270301.1", root };
  const result = () => JSON.parse(fs.readFileSync(path.join(root, OUT, "ledger-linux-x86_64.json"), "utf8"));
  fs.mkdirSync(path.join(root, path.dirname(PAGE)), { recursive: true });
  fs.writeFileSync(path.join(root, PAGE), pageOf(empty.rows));
  assert.equal(await runLedger(how, on(async () => empty), quiet), true, "the page that the generator writes passes");
  assert.deepEqual(result(), { lane: "ledger", of: "ledger", system: "linux-x86_64", night: "2027-03-07", image: "ubuntu24-20270301.1", passed: true, failures: [], flaky: [], reports: [] });
  fs.writeFileSync(path.join(root, PAGE), `${pageOf(empty.rows)}A line that a change added and the generator does not write.\n`);
  assert.equal(await runLedger(how, on(async () => empty), quiet), false, "a page that differs fails the lane");
  assert.deepEqual(result().failures, ["linux-x86_64: docs/testing/ledger.md is not what the ledger writes from this checkout: run node tools/ledger/ledger.mjs write."]);
  assert.equal(fs.readFileSync(path.join(root, PAGE), "utf8").endsWith("the generator does not write.\n"), true, "the lane writes no page");
  // The ticket of the lane fails with the line of the page, and the plan reads the lane on its one system.
  const outcomes = outcomesOf([{ ...result(), folder: root }], { lanes: ["ledger"], jobs: { ledger: { result: "failure" } } });
  assert.deepEqual(outcomes.get("ledger"), { passed: false, failures: result().failures });
  assert.equal(outcomes.get("tests"), null);
  fs.writeFileSync(path.join(root, PAGE), pageOf(empty.rows));
  assert.equal(await runLedger(how, on(async () => ({ ...empty, missing: ["kind run.paused"] })), quiet), false, "a thing with neither a test nor a reason fails it too");
  assert.deepEqual(result().failures, ["linux-x86_64: missing: kind run.paused has neither a test nor a written reason"]);
  assert.equal(await runLedger(how, on(async () => { throw new Unread("x.rs: does not read"); }), quiet), false, "and so does a source that does not read");
  assert.deepEqual(result().failures, ["linux-x86_64: The ledger could not be read: x.rs: does not read"]);
  assert.equal(await runLedger(how, async () => 1, quiet), false);
  assert.deepEqual(result().failures, ["linux-x86_64: the check of the ledger ended with code 1 and named no failure"]);
  await assert.rejects(runLedger({ ...how, system: "a machine" }, on(async () => empty), quiet), /as the matrix names it/);
});
