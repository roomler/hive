// Tests of the plan of the night, and of the nightly workflow that runs it. No network, no forge
// and no clock: the date of a night is given.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { flagsOf, LANES, linesOf, NIGHT_SCALE, outputsOf, SYSTEMS, systemsOf, WEEK_SCALE } from "./plan.mjs";
import { TICKETS } from "./record.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const workflow = fs.readFileSync(path.join(root, ".github", "workflows", "nightly.yml"), "utf8").replace(/\r\n/g, "\n");

/** The jobs of the workflow, each its name and the lines of its body. */
const jobs = new Map([...workflow.split(/^jobs:\n/m)[1].matchAll(/^ {2}([\w-]+):\n((?: {4}.*\n|\s*\n)*)/gm)].map(([, name, body]) => [name, body]));

test("a run on the schedule on a Sunday is the week, and so is a run by hand that asks for it", () => {
  const night = (event, week, weekday, lanes) => outputsOf({ event, week, lanes, night: "2027-03-07", weekday });
  assert.equal(night("schedule", "", "6").week, false);
  assert.equal(night("schedule", "", "6").scale, NIGHT_SCALE);
  assert.equal(night("schedule", "", "7").week, true);
  assert.equal(night("schedule", "", "7").scale, WEEK_SCALE);
  assert.equal(night("workflow_dispatch", "true", "3").week, true);
  assert.equal(night("workflow_dispatch", "false", "7").week, false, "a run by hand on a Sunday is the week only where it asks for it");
  assert.deepEqual(night("schedule", "", "1", "tests").lanes, LANES, "a run on the schedule runs every lane, whatever is named");
  assert.deepEqual(night("workflow_dispatch", "false", "1", "tests").lanes, ["tests"]);
  assert.deepEqual(night("workflow_dispatch", "false", "1", "tests, measure tests").lanes, ["measure", "tests"]);
  assert.deepEqual(night("workflow_dispatch", "false", "1", "all").lanes, LANES);
  assert.deepEqual(night("workflow_dispatch", "false", "1", "").lanes, LANES);
  assert.throws(() => night("workflow_dispatch", "false", "1", "model"), /model is no lane of the night/);
  assert.throws(() => outputsOf({ event: "schedule", night: "7 March", weekday: "7" }), /YYYY-MM-DD/);
  assert.throws(() => outputsOf({ event: "schedule", night: "2027-03-07", weekday: "0" }), /1 to 7/);
});

test("the plan is written as the outputs of its job, and a flag that the script does not know is refused", () => {
  assert.deepEqual(linesOf(outputsOf({ event: "schedule", night: "2027-03-07", weekday: "7" })), [`lanes=${JSON.stringify(LANES)}`, "week=true", `scale=${WEEK_SCALE}`, "night=2027-03-07"]);
  assert.deepEqual(flagsOf(["--week", "", "--night", "2027-03-07"], ["week", "night"]), { week: "", night: "2027-03-07" });
  assert.throws(() => flagsOf(["--weak", "true"], ["week"]), /no such flag here: --weak/);
  assert.throws(() => flagsOf(["--week"], ["week"]), /--week needs a value/);
});

test("each lane of the plan is a job of the workflow on each system of the plan, which the record waits for", () => {
  for (const lane of LANES) {
    const body = jobs.get(lane);
    assert.ok(body, `the nightly workflow has a job \`${lane}\``);
    assert.match(body, new RegExp(`^ {4}if: contains\\(fromJSON\\(needs\\.plan\\.outputs\\.lanes\\), '${lane}'\\)$`, "m"), `the job \`${lane}\` runs where the plan names it`);
    const systems = [...body.matchAll(/^ {10}- \{ system: ([\w-]+), runner: [\w.-]+ \}$/gm)].map((m) => m[1]);
    assert.deepEqual(systems, systemsOf(lane), `the job \`${lane}\` runs on the systems of the plan, which the record reads a result of`);
    assert.match(body, new RegExp(`node tools/nightly/(?:lane\\.mjs ${lane}|${lane}\\.mjs run) `), `the job \`${lane}\` runs its lane`);
    assert.ok(Object.hasOwn(TICKETS, lane), `the record knows the tickets of the lane ${lane}`);
  }
  assert.deepEqual(Object.keys(TICKETS), LANES, "the record knows the lanes of the plan and no other");
  const needs = /^ {4}needs: \[([^\]]*)\]$/m.exec(jobs.get("record") ?? "")?.[1].split(/,\s*/);
  assert.deepEqual(needs, ["plan", ...LANES], "the record waits for the plan and every lane");
  assert.match(jobs.get("record") ?? "", /ACT: \$\{\{ github\.event_name == 'schedule' && github\.ref == 'refs\/heads\/main' \}\}/, "the record acts on a run on the schedule on the main branch alone");
  for (const [name, body] of jobs) {
    if (name === "record") assert.match(body, /^ {4}permissions:\n {6}contents: write\n {6}issues: write\n/m, "the record alone may write the history and the tickets");
    else assert.doesNotMatch(body, /: write$/m, `the job \`${name}\` writes nothing to the repository`);
  }
});
