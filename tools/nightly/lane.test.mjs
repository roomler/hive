// Tests of the lanes of the night. No cargo runs here: a stand-in writes the report that nextest
// would write.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { main as ledger, PAGE, pageOf, ROWS, Unread } from "../ledger/ledger.mjs";
import { CASES_VAR, casesOf, commandsOf, cpuOf, faultsOf, filterOf, imageOf, KILL, LOAD, LOAD_SECONDS, OUT, resultOf, runLane, runLedger, SCALE_VAR, SCHEMA_TESTS, SECONDS_VAR, SOAK, targetsOf, testTargetsOf } from "./lane.mjs";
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
  const elsewhere = commandsOf("measure", { scale: 4, tries: 2, temp: "d" }).map((c) => c.env.TEMP);
  assert.deepEqual(elsewhere, [undefined, undefined, "d"], "the soak alone has a temporary folder of its own");
  assert.deepEqual(commandsOf("measure", { scale: 4, tries: 2, temp: "" }), commands, "and none where it is named by nothing");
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
  const cpuIn = () => JSON.parse(fs.readFileSync(path.join(root, OUT, "budgets-macos-arm64.json"), "utf8")).cpu;
  assert.equal(cpuIn(), cpuOf(os.cpus()), "the processor of this machine");
  const soak = JSON.parse(fs.readFileSync(path.join(root, OUT, "soak-macos-arm64.json"), "utf8"));
  assert.equal(soak.passed, false);
  runLane("measure", { system: "macos-arm64", night: "2027-03-07", cpu: "Apple M1", tries: 1, root, target }, spawn);
  assert.equal(cpuIn(), "Apple M1");
  assert.throws(() => runLane("tests", { system: "a machine", night: "2027-03-07", root, target }, spawn), /as the matrix names it/);
});

test("the result names the model of the processor, and none where the system does not say it", () => {
  assert.equal(cpuOf([{ model: "AMD EPYC 7763 64-Core Processor                " }, { model: "another" }]), "AMD EPYC 7763 64-Core Processor");
  assert.equal(cpuOf([{ model: "unknown" }]), null);
  assert.equal(cpuOf([{ model: " " }]), null);
  assert.equal(cpuOf([]), null);
  const of = { lane: "measure", ticket: "budgets", system: "linux-x86_64", night: "2027-03-07" };
  assert.equal(resultOf({ ...of, cpu: "Apple M1" }, []).cpu, "Apple M1");
  assert.equal(resultOf(of, []).cpu, null);
});

test("the result names the image of a hosted runner, and none on a machine that names none", () => {
  assert.equal(imageOf({ ImageOS: "ubuntu24", ImageVersion: "20270301.1" }), "ubuntu24-20270301.1");
  assert.equal(imageOf({ ImageOS: "ubuntu24" }), null);
  assert.equal(imageOf({}), null);
  const of = { lane: "measure", ticket: "budgets", system: "linux-x86_64", night: "2027-03-07" };
  assert.equal(resultOf({ ...of, image: "ubuntu24-20270301.1" }, []).image, "ubuntu24-20270301.1");
  assert.equal(resultOf(of, []).image, null);
});

test("the schema lane writes the cases into the folder of the build, installs its judge from the lock, and judges them", () => {
  const target = path.join("w", "target");
  const [cases, install, judge] = commandsOf("schema", { target });
  assert.deepEqual(cases, {
    ticket: "schema",
    argv: ["cargo", "nextest", "run", "-p", "hive-testkit", "--lib", "--locked", "--profile", "nightly", "--no-fail-fast", "--run-ignored", "all", "-E", SCHEMA_TESTS],
    env: { [CASES_VAR]: path.join(target, "schema-cases.jsonl") },
  });
  assert.equal(SCHEMA_TESTS, "test(/^nightly::schema::/)");
  assert.deepEqual([install.ticket, install.step, install.argv], ["schema", "the install of the judge", ["npm", "ci", "--prefix", "tools/nightly/schema", "--ignore-scripts", "--no-audit", "--no-fund"]]);
  assert.deepEqual([judge.ticket, judge.step, judge.argv, judge.judged], [
    "schema",
    "the judge",
    [process.execPath, "tools/nightly/schema/judge.mjs", path.join(target, "schema-cases.jsonl"), "--out", path.join(target, "schema-judged.json")],
    path.join(target, "schema-judged.json"),
  ]);
  assert.throws(() => commandsOf("fuzz"), /There are: measure, tests, kill, schema\./);
  // The faults of a judgement, each by where it came from and what changed, and a count of those it does not list.
  const faults = [
    { source: "generated", kind: "run.started", path: "/data/x", change: "retyped", why: "read by the reader and refused by the schema" },
    { source: "golden", kind: null, path: null, change: null, why: "taken by the schema and not an event" },
    { source: "golden", kind: "run.ended", path: "", change: "added", why: "w" },
  ];
  assert.deepEqual(faultsOf({ counts: { fault: 5 }, faults }), [
    "schema generated run.started /data/x retyped: read by the reader and refused by the schema",
    "schema golden of no kind as it came: taken by the schema and not an event",
    "schema golden run.ended / added: w",
    "schema: 2 more faults, which the judge counts and does not list",
  ]);
  assert.deepEqual(faultsOf({ counts: { fault: 0 }, faults: [] }), []);
});

test("the schema lane fails on each fault of its judge, on a step that failed, and runs no step after one that failed", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-lane-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const target = path.join(root, "target");
  const junit = path.join(target, "nextest", "nightly", "junit.xml");
  const quiet = '<testsuites name="nextest-run"><testsuite name="hive-testkit"><testcase name="nightly::schema::tests::the_cases_of_the_schema" classname="hive-testkit" time="50"/></testsuite></testsuites>';
  const fault = { source: "generated", kind: "run.started", path: "/data/x", change: "retyped", why: "read by the reader and refused by the schema" };
  /** Runs the lane with the codes that its three commands end with, the judge writing its judgement. */
  const lane = (/** @type {(number | null)[]} */ codes, judged = { counts: { fault: 1 }, faults: [fault] }) => {
    /** @type {string[]} */
    const ran = [];
    const spawn = (/** @type {string[]} */ argv, /** @type {Record<string, string>} */ env) => {
      const at = ran.length;
      ran.push(argv[0] === "cargo" ? `cargo ${env[CASES_VAR]}` : argv[0] === "npm" ? "npm" : "judge");
      if (at === 0) {
        fs.mkdirSync(path.dirname(junit), { recursive: true });
        fs.writeFileSync(junit, quiet);
      }
      if (at === 2 && judged !== null) fs.writeFileSync(argv.at(-1) ?? "", JSON.stringify(judged));
      return codes[at];
    };
    const passed = runLane("schema", { system: "linux-x86_64", night: "2027-03-07", root, target }, spawn);
    return { passed, ran, result: JSON.parse(fs.readFileSync(path.join(root, OUT, "schema-linux-x86_64.json"), "utf8")) };
  };
  const clean = lane([0, 0, 0], { counts: { fault: 0 }, faults: [] });
  assert.equal(clean.passed, true);
  assert.deepEqual(clean.ran, [`cargo ${path.join(target, "schema-cases.jsonl")}`, "npm", "judge"]);
  assert.deepEqual([clean.result.lane, clean.result.of, clean.result.passed, clean.result.failures, clean.result.reports], ["schema", "schema", true, [], ["schema-linux-x86_64.xml"]]);
  const faulty = lane([0, 0, 1]);
  assert.equal(faulty.passed, false);
  assert.deepEqual(faulty.result.failures, ["linux-x86_64: schema generated run.started /data/x retyped: read by the reader and refused by the schema"]);
  const crashed = lane([0, 0, 1], null);
  assert.deepEqual(crashed.result.failures, ["linux-x86_64: the judge ended with code 1"], "a judge that wrote nothing names no fault of an earlier night");
  const unread = lane([0, 0, 2], null);
  assert.deepEqual(unread.result.failures, ["linux-x86_64: the judge ended with code 2"], "a judge that could not judge names no fault of an earlier night");
  const install = lane([0, 1, 0]);
  assert.deepEqual(install.ran, [`cargo ${path.join(target, "schema-cases.jsonl")}`, "npm"], "no judge after an install that failed");
  assert.deepEqual(install.result.failures, ["linux-x86_64: the install of the judge ended with code 1"]);
  const cases = lane([100, 0, 0]);
  assert.equal(cases.ran.length, 1, "no install and no judge after the cases failed");
  assert.deepEqual(cases.result.failures, ["linux-x86_64: nextest ended with code 100, and its report names no test that failed"]);
  assert.equal(lane([0, null, 0]).result.failures[0], "linux-x86_64: the install of the judge ended with a signal");
});

/** The folder of the repository. */
const ROOT = path.resolve(import.meta.dirname, "..", "..");

/**
 * The tests of the workspace that are ignored for the night, as their attribute says: each with
 * its crate, the test binary whose folder or file holds it, or null in the source of a crate, and
 * its path from the module of its file.
 * @returns {{ crate: string, binary: string | null, test: string }[]}
 */
function nightTestsOf() {
  const found = [];
  const crates = path.join(ROOT, "crates");
  for (const crate of fs.readdirSync(crates)) {
    for (const part of ["src", "tests"]) {
      const top = path.join(crates, crate, part);
      if (!fs.existsSync(top)) continue;
      for (const file of fs.readdirSync(top, { recursive: true, encoding: "utf8" })) {
        if (!file.endsWith(".rs")) continue;
        const pieces = file.replace(/\.rs$/, "").split(/[\\/]/);
        const binary = part === "tests" ? pieces[0] : null;
        const modules = (part === "tests" ? pieces.slice(1) : pieces).filter((piece, at, all) => !(at === all.length - 1 && ["mod", "lib", "main"].includes(piece)));
        const text = fs.readFileSync(path.join(top, file), "utf8");
        for (const [, name] of text.matchAll(/#\[ignore = "every night[^"]*"\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)/g)) found.push({ crate, binary, test: [...modules, name].join("::") });
      }
    }
  }
  return found;
}

/** The regular expression of a filter of the form `test(/<expression>/)`. */
const regexOf = (/** @type {string} */ filter) => new RegExp(/test\(\/(.*)\/\)/.exec(filter)?.[1] ?? "$^");

test("the lane kill runs the kill tests of the night, the ignored tests of every module named kill, and no other ignored test", () => {
  const [kill, ...more] = commandsOf("kill");
  assert.equal(more.length, 0);
  assert.equal(kill.ticket, "kill");
  assert.deepEqual(kill.env, {});
  assert.deepEqual(kill.argv.slice(0, 3), ["cargo", "nextest", "run"]);
  for (const [flag, value] of [["--profile", "nightly"], ["--run-ignored", "only"], ["-E", KILL]]) assert.equal(kill.argv[kill.argv.indexOf(flag) + 1], value, `${flag} ${value}`);
  assert.ok(!kill.argv.includes("--cargo-profile"), "the lane kill runs on the build of the lane tests");
  const [tests] = commandsOf("tests");
  assert.deepEqual(kill.argv.slice(0, tests.argv.length), tests.argv, "under the profile and the flags of the lane tests");
  assert.equal(filterOf("kill", new Set(["kill"])), `binary_id(/::kill$/) | (${KILL})`);
  const killing = regexOf(KILL);
  for (const name of ["sqlite::kill::a_thousand_rounds_of_ending_the_writer", "timers::kill::a_thousand_rounds_of_killing_the_driver", "kill::a_round", "a::kill::tests::x"]) assert.match(name, killing);
  for (const name of ["sqlite::soak::a_simulated_week_is_taken", "killer::x", "skill::x", "a::kill_switch::x", "kill"]) assert.doesNotMatch(name, killing);
});

test("every test of the workspace that is ignored for the night is run by a lane of the night, the thousand rounds of the store's kill test among them", () => {
  const night = nightTestsOf();
  const store = night.find((t) => t.crate === "hive-store" && t.test === "sqlite::kill::a_thousand_rounds_of_ending_the_writer");
  assert.ok(store, `the kill test of the store is ignored for the night where the lane kill looks for it: ${JSON.stringify(night)}`);
  /** @type {[string, string, string][]} */
  const lanes = [["soak", "soak", SOAK], ["load", "load", LOAD], ["kill", "kill", KILL], ["schema", "", SCHEMA_TESTS]];
  for (const t of night) {
    const by = lanes.filter(([, binary, filter]) => t.binary === binary || (filter === LOAD ? t.binary !== null && /^load::/.test(t.test) : regexOf(filter).test(t.test)));
    assert.ok(by.length > 0, `${t.crate} ${t.test} is ignored for the night, and no lane runs it: name its module or its file soak, load or kill, or add it to the schema lane`);
  }
  assert.deepEqual(lanes.filter(([, , filter]) => filter === KILL).length, 1);
});

test("the job of the lane tests runs the lane kill after it, where the tests failed too, in a step with its own time bound", () => {
  const workflow = fs.readFileSync(path.join(ROOT, ".github", "workflows", "nightly.yml"), "utf8");
  const job = /\n {2}tests:\n([\s\S]*?)\n {2}\S/.exec(workflow)?.[1] ?? "";
  const steps = job.split(/\n {6}- name: /).slice(1);
  const at = (/** @type {RegExp} */ run) => steps.findIndex((step) => run.test(step));
  const tests = at(/node tools\/nightly\/lane\.mjs tests /);
  const kill = at(/node tools\/nightly\/lane\.mjs kill /);
  assert.ok(tests >= 0 && kill > tests, "the lane kill runs after the lane tests, in the same job");
  assert.match(steps[kill], /\n {8}if: \$\{\{ !cancelled\(\) \}\}\n/, "it runs where the lane tests failed");
  const bound = Number(/\n {8}timeout-minutes: (\d+)\n/.exec(steps[kill])?.[1]);
  const whole = Number(/\n {4}timeout-minutes: (\d+)\n/.exec(job)?.[1]);
  assert.ok(bound > 0 && whole > bound, `the step has its own bound, ${bound} minutes, within the job's ${whole}`);
  assert.ok(at(/upload-artifact/) > kill, "the results of the lane kill are kept with those of the lane tests");
});

test("the job of the lane tests installs on Linux the secret service that the store tests of the vault start, as the job everything does, before the tests", () => {
  const workflow = fs.readFileSync(path.join(ROOT, ".github", "workflows", "nightly.yml"), "utf8");
  const stepsOf = (/** @type {string} */ name) => (new RegExp(`\\n {2}${name}:\\n([\\s\\S]*?)\\n {2}\\S`).exec(workflow)?.[1] ?? "").split(/\n {6}- name: /).slice(1);
  // The step runs the script, and the script installs both packages: its own tests say how.
  const script = fs.readFileSync(path.join(ROOT, "tools", "ci", "install-secret-service.sh"), "utf8");
  assert.match(script, /^ +apt-get .*\binstall .*\bgnome-keyring\b.*\bdbus\b/m, "the script installs gnome-keyring and dbus");
  const installs = (/** @type {string} */ step) => /\n {8}run: bash tools\/ci\/install-secret-service\.sh(\n|$)/.test(step);
  const everything = stepsOf("everything").find(installs);
  assert.ok(everything, "the job everything installs gnome-keyring and dbus");
  const steps = stepsOf("tests");
  const at = (/** @type {RegExp} */ run) => steps.findIndex((step) => run.test(step));
  const install = steps.findIndex(installs);
  assert.ok(install >= 0, "the job of the lane tests installs gnome-keyring and dbus");
  assert.equal(steps[install], everything, "with the step of the job everything, word for word");
  assert.match(steps[install], /\n {8}if: runner\.os == 'Linux'\n/, "on Linux alone");
  assert.ok(install < at(/node tools\/nightly\/lane\.mjs tests /), "before the lane tests");
  assert.ok(install < at(/node tools\/nightly\/lane\.mjs kill /), "and before the lane kill");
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
