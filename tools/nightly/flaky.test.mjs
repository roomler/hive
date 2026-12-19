// Tests of the list of flaky tests. No forge and no runner: the reports, the marks and the tickets
// are given.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { daysBetween, flakyOf, marksOf, MARKS, standingOf, WEEK } from "./flaky.mjs";
import { linesOf } from "./history.mjs";
import { casesOf, resultOf } from "./lane.mjs";
import { SYSTEMS } from "./plan.mjs";
import { record } from "./record.mjs";
import { markerOf } from "./tickets.mjs";

const TEST = "hive cli::a_test_that_races";
/** The night `n` days after the first of a month. */
const night = (n) => `2027-03-${String(n).padStart(2, "0")}`;
const mark = (n, system = "linux-x86_64", test = TEST) => ({ night: night(n), system, test });

test("the nights between two days count across the end of a month, and a night is a day", () => {
  assert.equal(daysBetween("2027-02-27", "2027-03-02"), 3);
  assert.equal(daysBetween(night(9), night(2)), -7);
  assert.throws(() => daysBetween("2027-3-2", night(2)), /YYYY-MM-DD/);
});

test("the outcomes of a report of nextest tell a flaky test from a failure", () => {
  const report = `<testsuites><testsuite name="hive">
<testcase name="cli::a_test_that_races" classname="hive" time="1"><flakyFailure message="first try"/></testcase>
<testcase name="cli::a_test_that_fails" classname="hive" time="1"><failure message="every try"/><rerunFailure message="again"/></testcase>
<testcase name="cli::a_test_that_passes" classname="hive" time="1"/>
</testsuite></testsuites>`;
  const result = resultOf({ lane: "tests", ticket: "tests", system: "windows-x86_64", night: night(1) }, [{ code: 100, cases: casesOf(report), report: "tests-windows-x86_64.xml" }]);
  assert.deepEqual(result.failures, ["windows-x86_64: hive cli::a_test_that_fails"]);
  assert.deepEqual(marksOf([result, { lane: "soak", system: "linux-x86_64", flaky: ["hive soak::x"] }], night(1)), [{ night: night(1), system: "windows-x86_64", test: TEST }], "a flaky test of another lane is no mark of the list");
});

test("a flake that came once is listed and gets no ticket", () => {
  assert.deepEqual(standingOf([mark(1)], night(1)).get(TEST), { since: night(1), last: night(1), systems: ["linux-x86_64"], ticket: false });
  assert.equal(standingOf([mark(1)], night(WEEK)).get(TEST)?.ticket, false, "on the seventh night it is listed still, and has no ticket");
  assert.equal(standingOf([mark(1)], night(1 + WEEK)).has(TEST), false, "after a week of clean nights it is listed no more");
  assert.equal(standingOf([mark(5)], night(1)).size, 0, "a mark of a later night lists nothing on an earlier one");
});

test("a test listed for a week without a break gets a ticket, and a break of a week starts it again", () => {
  const marks = [mark(1), mark(4, "macos-arm64"), mark(7)];
  assert.equal(standingOf(marks, night(7)).get(TEST)?.ticket, false);
  assert.deepEqual(standingOf(marks, night(8)).get(TEST), { since: night(1), last: night(7), systems: ["linux-x86_64", "macos-arm64"], ticket: true });
  assert.equal(standingOf(marks, night(13)).get(TEST)?.ticket, true, "the ticket stays while the test is listed");
  assert.equal(standingOf(marks, night(14)).has(TEST), false, "a week of clean nights ends the listing");
  const again = [...marks, mark(14), mark(16)];
  assert.deepEqual(standingOf(again, night(16)).get(TEST), { since: night(14), last: night(16), systems: ["linux-x86_64"], ticket: false }, "a break of a week starts the count again");
});

test("the ticket of a flaky test opens after a week, and is closed on the night the test is listed no more", () => {
  const results = (flaky) => SYSTEMS.map((system) => ({ lane: "tests", system, flaky: system === "linux-x86_64" ? flaky : [] }));
  const past = [mark(1), mark(5)];
  const opening = flakyOf(night(8), results([TEST]), past, []);
  assert.deepEqual(opening.marks, [mark(8)]);
  assert.deepEqual([...opening.tickets], [[`flaky ${TEST}`, { passed: false, failures: [`${TEST} is flaky since ${night(1)}`] }]]);
  assert.ok(opening.printed.includes(`| ${TEST} | ${night(1)} | ${night(8)} | linux-x86_64 | yes |`), opening.printed.join("\n"));
  const open = [{ number: 31, body: `${markerOf(`flaky ${TEST}`)}\n` }, { number: 32, body: `${markerOf("tests")}\n` }];
  assert.deepEqual([...flakyOf(night(14), results([]), [...past, mark(8)], open).tickets], [[`flaky ${TEST}`, { passed: false, failures: [`${TEST} is flaky since ${night(1)}`] }]]);
  assert.deepEqual([...flakyOf(night(15), results([]), [...past, mark(8)], open).tickets], [[`flaky ${TEST}`, { passed: true, failures: [] }]]);
  assert.deepEqual(flakyOf(night(15), results([]), [], []).printed, ["The flaky tests: none listed."]);
});

test("the record marks the flaky tests of the night in the history, and opens the ticket of a test flaky for a week", async (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-flaky-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  for (const system of SYSTEMS) fs.writeFileSync(path.join(folder, `tests-${system}.json`), JSON.stringify({ lane: "tests", of: "tests", system, night: night(8), passed: true, failures: [], flaky: system === "macos-arm64" ? [TEST] : [], reports: [] }));
  for (const system of SYSTEMS) fs.writeFileSync(path.join(folder, `kill-${system}.json`), JSON.stringify({ lane: "kill", of: "kill", system, night: night(8), passed: true, failures: [], flaky: [], reports: [] }));
  /** @type {Map<string, string>[]} */
  const written = [];
  /** @type {string[]} */
  const created = [];
  const history = {
    head: async () => "h1",
    read: async (/** @type {string} */ file) => (file === MARKS ? `${JSON.stringify(mark(1))}\n${JSON.stringify(mark(5))}\n` : ""),
    write: async (/** @type {string | null} */ _, /** @type {Map<string, string>} */ files) => (written.push(files), "h2"),
  };
  const forge = { open: async () => [], create: async (/** @type {string} */ title) => (created.push(title), 40), edit: async () => {}, comment: async () => {}, close: async () => {} };
  const given = { folder, night: night(8), event: "schedule", run: "https://forge.example/runs/8", commit: "0123abc", lanes: ["tests"], jobs: { tests: { result: "success" } }, act: true };
  /** @type {string[]} */
  const printed = [];
  assert.equal(await record(given, { history, forge, print: (text) => printed.push(text) }), true, printed.join("\n"));
  assert.deepEqual(linesOf(written[0].get(MARKS) ?? ""), [mark(1), mark(5), mark(8, "macos-arm64")]);
  assert.deepEqual(created, [`The test ${TEST} is flaky`]);
  assert.ok(printed.includes(`- flaky ${TEST}: open #40, 1 failing`), printed.join("\n"));
});

test("a night on which the lane tests did not run leaves the list and the tickets of the flaky tests as they are", async (t) => {
  for (const [lanes, jobs] of /** @type {const} */ ([
    [["tests"], { tests: { result: "cancelled" } }],
    [["measure"], { measure: { result: "success" } }],
  ])) {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-flaky-"));
    t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
    /** @type {string[]} */
    const read = [];
    /** @type {Map<string, string>[]} */
    const written = [];
    /** @type {number[]} */
    const closed = [];
    const history = {
      head: async () => "h1",
      read: async (/** @type {string} */ file) => (read.push(file), file === MARKS ? `${JSON.stringify(mark(1))}\n` : ""),
      write: async (/** @type {string | null} */ _, /** @type {Map<string, string>} */ files) => (written.push(files), "h2"),
    };
    const open = [{ number: 31, body: `${markerOf(`flaky ${TEST}`)}\n` }];
    const forge = { open: async () => open, create: async () => 40, edit: async () => {}, comment: async () => {}, close: async (/** @type {number} */ number) => void closed.push(number), comments: async () => [] };
    const given = { folder, night: night(9), event: "schedule", run: "https://forge.example/runs/9", commit: "0123abc", lanes: [...lanes], jobs, act: true };
    /** @type {string[]} */
    const printed = [];
    await record(given, { history, forge, print: (text) => printed.push(text) });
    assert.ok(!read.includes(MARKS), `${lanes}: the marks are not read\n${printed.join("\n")}`);
    assert.ok(written.every((files) => !files.has(MARKS)), `${lanes}: no mark is written`);
    assert.deepEqual(closed, [], `${lanes}: nothing is closed\n${printed.join("\n")}`);
  }
});
