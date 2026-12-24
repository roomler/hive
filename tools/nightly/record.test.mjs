// Tests of the record of the night. No forge: stand-ins keep the history and the tickets.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { linesOf, NIGHTS } from "./history.mjs";
import { SYSTEMS } from "./plan.mjs";
import { nightLineOf, outcomesOf, readResults, record } from "./record.mjs";

const NIGHT = { night: "2027-03-07", event: "schedule", run: "https://forge.example/runs/1", commit: "0123abc" };
const result = (lane, system, failures = []) => ({ lane, of: lane === "tests" ? "tests" : "measure", system, night: NIGHT.night, passed: failures.length === 0, failures, flaky: [], reports: [] });
const every = (lane) => SYSTEMS.map((system) => result(lane, system));
const ran = { measure: { result: "success" }, tests: { result: "failure" } };

test("a ticket fails where one system failed it, or where its job ended on a system before the lane wrote its result", () => {
  const results = [...every("budgets"), ...every("soak").filter((r) => r.system !== "windows-x86_64"), ...every("tests").map((r) => (r.system === "macos-arm64" ? result("tests", r.system, ["macos-arm64: hive cli::x"]) : r))];
  const outcomes = outcomesOf(results, { lanes: ["measure", "tests"], jobs: ran });
  assert.deepEqual(outcomes.get("budgets"), { passed: true, failures: [] });
  assert.deepEqual(outcomes.get("soak"), { passed: false, failures: ["windows-x86_64: the job of the lane ended before the lane wrote its result"] });
  assert.deepEqual(outcomes.get("tests"), { passed: false, failures: ["macos-arm64: hive cli::x"] });
  const failedQuietly = { ...result("tests", "linux-x86_64"), passed: false };
  assert.deepEqual(outcomesOf([failedQuietly], { lanes: ["tests"], jobs: ran }).get("tests")?.failures[0], "linux-x86_64: the lane failed and named no failure");
  // The schema lane runs on one system, and the record reads a result of that one alone.
  const schema = { lane: "schema", of: "schema", system: "linux-x86_64", night: NIGHT.night, passed: true, failures: [], flaky: [], reports: [] };
  const judged = { ...ran, schema: { result: "failure" } };
  assert.deepEqual(outcomesOf([schema], { lanes: ["schema"], jobs: judged }).get("schema"), { passed: true, failures: [] });
  assert.deepEqual(outcomesOf([], { lanes: ["schema"], jobs: judged }).get("schema"), { passed: false, failures: ["linux-x86_64: the job of the lane ended before the lane wrote its result"] });
  const fault = "linux-x86_64: schema generated run.started /data/x retyped: read by the reader and refused by the schema";
  assert.deepEqual(outcomesOf([{ ...schema, passed: false, failures: [fault] }], { lanes: ["schema"], jobs: judged }).get("schema"), { passed: false, failures: [fault] });
});

test("a lane that the plan left out, or whose job was skipped, did not run, and its tickets are left alone", () => {
  const outcomes = outcomesOf([], { lanes: ["tests"], jobs: { measure: { result: "success" }, tests: { result: "skipped" } } });
  assert.deepEqual([...outcomes], [["budgets", null], ["soak", null], ["tests", null], ["kill", null], ["fuzz", null], ["mutants", null], ["schema", null], ["browsers", null], ["ledger", null]]);
  assert.deepEqual(nightLineOf(NIGHT, new Map([["budgets", null], ["soak", { passed: false }], ["tests", { passed: true }]])), { ...NIGHT, lanes: { budgets: "not run", soak: "failed", tests: "passed" } });
});

test("a lane whose job was stopped at its time limit fails in other words than one that failed", () => {
  const time = (system) => `${system}: ran out of its time: the job of the lane was stopped at its limit before the lane wrote its result`;
  const results = [...every("budgets"), ...every("soak")].filter((r) => r.system !== "windows-x86_64");
  const outcomes = outcomesOf(results, { lanes: ["measure", "browsers"], jobs: { measure: { result: "cancelled" }, browsers: { result: "cancelled" } } });
  assert.deepEqual(outcomes.get("budgets"), { passed: false, failures: [time("windows-x86_64")] });
  assert.deepEqual(outcomes.get("soak"), { passed: false, failures: [time("windows-x86_64")] });
  assert.deepEqual(outcomes.get("browsers"), { passed: false, failures: [time("linux-x86_64")] });
  assert.equal(nightLineOf(NIGHT, outcomes).lanes.browsers, "failed");
});

test("the kill tests have a line of their own in the record: a step that its bound ended fails the ticket kill, and not tests", () => {
  const results = [...every("tests"), ...every("kill").filter((r) => r.system !== "macos-arm64")];
  const outcomes = outcomesOf(results, { lanes: ["tests"], jobs: { tests: { result: "failure" } } });
  assert.deepEqual(outcomes.get("tests"), { passed: true, failures: [] });
  assert.deepEqual(outcomes.get("kill"), { passed: false, failures: ["macos-arm64: the job of the lane ended before the lane wrote its result"] });
  assert.deepEqual(nightLineOf(NIGHT, outcomes).lanes, { budgets: "not run", soak: "not run", tests: "passed", kill: "failed", fuzz: "not run", mutants: "not run", schema: "not run", browsers: "not run", ledger: "not run" });
});

test("the results are read from every folder of the download, and a file that is no result is refused", (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-record-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  fs.mkdirSync(path.join(folder, "nightly-measure-linux-x86_64"));
  fs.writeFileSync(path.join(folder, "nightly-measure-linux-x86_64", "soak-linux-x86_64.json"), JSON.stringify(result("soak", "linux-x86_64")));
  fs.writeFileSync(path.join(folder, "nightly-measure-linux-x86_64", "soak-linux-x86_64.xml"), "<testsuites/>");
  assert.deepEqual(readResults(folder).map((r) => [r.lane, r.system]), [["soak", "linux-x86_64"]]);
  fs.writeFileSync(path.join(folder, "other.json"), "{}");
  assert.throws(() => readResults(folder), /other\.json is no result of a lane/);
});

/** Stand-ins of the history and the forge that count what they were asked to write. */
function standIns() {
  const writes = { history: /** @type {Map<string, string>[]} */ ([]), tickets: /** @type {string[]} */ ([]) };
  /** @type {import("./history.mjs").History} */
  const history = { head: async () => null, read: async () => "", write: async (_, files) => (writes.history.push(files), "c1") };
  const write = (/** @type {string} */ what) => async () => {
    writes.tickets.push(what);
    return 5;
  };
  /** @type {import("./tickets.mjs").Forge} */
  const forge = { open: async () => [], create: write("create"), edit: write("edit"), comment: write("comment"), close: write("close") };
  return { history, forge, writes };
}

test("a run that is not on the schedule on the main branch writes its plan and acts on nothing", async (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-record-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  for (const r of [...every("budgets"), ...every("soak"), ...every("tests"), ...every("kill")]) fs.writeFileSync(path.join(folder, `${r.lane}-${r.system}.json`), JSON.stringify(r.lane === "soak" && r.system === "linux-aarch64" ? result("soak", r.system, ["linux-aarch64: a leak"]) : r));
  const given = { folder, ...NIGHT, event: "workflow_dispatch", lanes: ["measure", "tests"], jobs: ran };
  const quiet = standIns();
  /** @type {string[]} */
  const printed = [];
  assert.equal(await record({ ...given, act: false }, { history: quiet.history, forge: quiet.forge, print: (line) => printed.push(line) }), true);
  assert.deepEqual(quiet.writes, { history: [], tickets: [] });
  assert.ok(printed.includes("- soak: failed, 1 failing"), printed.join("\n"));
  assert.ok(printed.includes("- soak: would open a ticket, 1 failing"), printed.join("\n"));
  assert.ok(printed.some((line) => line.startsWith("The history: a run that is not on the schedule")), printed.join("\n"));
  const acting = standIns();
  assert.equal(await record({ ...given, event: "schedule", act: true }, { history: acting.history, forge: acting.forge, print: () => {} }), true);
  assert.deepEqual(acting.writes.tickets, ["create"]);
  assert.deepEqual(linesOf(acting.writes.history[0].get(NIGHTS) ?? "")[0].lanes, { budgets: "passed", soak: "failed", tests: "passed", kill: "passed", fuzz: "not run", mutants: "not run", schema: "not run", browsers: "not run", ledger: "not run" });
  const broken = standIns();
  broken.history.write = async () => {
    throw new Error("the forge is away");
  };
  /** @type {string[]} */
  const said = [];
  assert.equal(await record({ ...given, act: true }, { history: broken.history, forge: broken.forge, print: (line) => said.push(line) }), false, "a record that could not write the history fails its job");
  assert.deepEqual(broken.writes.tickets, ["create"], "and still keeps the tickets");
  assert.ok(said.includes("The history could not be written: the forge is away"));
});
