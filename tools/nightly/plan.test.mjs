// Tests of the plan of the night, and of the nightly workflow that runs it. No network, no forge
// and no clock: the date of a night is given.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { flagsOf, LANES, linesOf, NIGHT_SCALE, NIGHT_SHARDS, ONLY_ON, outputsOf, SHARDS_AT_ONCE, SYSTEMS, systemsOf, WEEK_SCALE, WEEK_SHARDS } from "./plan.mjs";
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
  assert.deepEqual(night("schedule", "", "6").shards, [...Array(NIGHT_SHARDS).keys()], "a night mutates in its shards, from 0");
  assert.deepEqual(night("schedule", "", "7").shards, [...Array(WEEK_SHARDS).keys()], "the week mutates in its shards, from 0");
  assert.ok(WEEK_SHARDS > NIGHT_SHARDS, "the week has more shards than a night");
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

test("the scales of the soak in the plan are the ones that the kit's week names and was measured at", () => {
  const week = fs.readFileSync(path.join(root, "crates", "hive-testkit", "src", "nightly", "week.rs"), "utf8");
  const scale = (/** @type {string} */ name) => Number(new RegExp(`^pub const ${name}: u32 = (\\d+);$`, "m").exec(week)?.[1]);
  assert.equal(NIGHT_SCALE, scale("NIGHT"), "hive_testkit::nightly::week::NIGHT");
  assert.equal(WEEK_SCALE, scale("WEEK"), "hive_testkit::nightly::week::WEEK");
});

test("the plan is written as the outputs of its job, and a flag that the script does not know is refused", () => {
  assert.deepEqual(linesOf(outputsOf({ event: "schedule", night: "2027-03-07", weekday: "7" })), [`lanes=${JSON.stringify(LANES)}`, "week=true", `scale=${WEEK_SCALE}`, "night=2027-03-07", `shards=${JSON.stringify([...Array(WEEK_SHARDS).keys()])}`]);
  assert.deepEqual(flagsOf(["--week", "", "--night", "2027-03-07"], ["week", "night"]), { week: "", night: "2027-03-07" });
  assert.throws(() => flagsOf(["--weak", "true"], ["week"]), /no such flag here: --weak/);
  assert.throws(() => flagsOf(["--week"], ["week"]), /--week needs a value/);
});

test("each lane of the plan is a job of the workflow on each system of the plan, which the record waits for", () => {
  for (const lane of LANES) {
    const body = jobs.get(lane);
    assert.ok(body, `the nightly workflow has a job \`${lane}\``);
    assert.match(body, new RegExp(`^ {4}if: (?:contains\\(fromJSON\\(needs\\.plan\\.outputs\\.lanes\\), '${lane}'\\)|\\$\\{\\{ !cancelled\\(\\) && needs\\.plan\\.result == 'success' && contains\\(fromJSON\\(needs\\.plan\\.outputs\\.lanes\\), '${lane}'\\) \\}\\})$`, "m"), `the job \`${lane}\` runs where the plan names it`);
    const systems = [...body.matchAll(/^ {10}- \{ system: ([\w-]+), runner: [\w.-]+ \}$/gm)].map((m) => m[1]);
    assert.deepEqual(systems, systemsOf(lane), `the job \`${lane}\` runs on the systems of the plan, which the record reads a result of`);
    assert.match(body, new RegExp(`node tools/nightly/(?:lane\\.mjs ${lane}|${lane}\\.mjs (?:run|judge)) `), `the job \`${lane}\` runs its lane, or judges what its shards ran`);
    assert.ok(Object.hasOwn(TICKETS, lane), `the record knows the tickets of the lane ${lane}`);
  }
  assert.deepEqual(Object.keys(TICKETS), LANES, "the record knows the lanes of the plan and no other");
  assert.deepEqual(systemsOf("tests"), SYSTEMS, "a lane runs on every system of the plan unless it names fewer");
  assert.deepEqual(systemsOf("schema"), ["linux-x86_64"], "the schema lane runs on one system");
  for (const [lane, systems] of Object.entries(ONLY_ON)) {
    assert.ok(LANES.includes(lane), `${lane} is a lane of the plan`);
    assert.ok(systems.length > 0 && systems.every((s) => SYSTEMS.includes(s)), `the systems of the lane ${lane} are systems of the plan`);
  }
  const needs = /^ {4}needs: \[([^\]]*)\]$/m.exec(jobs.get("record") ?? "")?.[1].split(/,\s*/);
  assert.deepEqual(needs, ["plan", ...LANES], "the record waits for the plan and every lane");
  assert.match(jobs.get("record") ?? "", /ACT: \$\{\{ github\.event_name == 'schedule' && github\.ref == 'refs\/heads\/main' \}\}/, "the record acts on a run on the schedule on the main branch alone");
  for (const [name, body] of jobs) {
    if (name === "record") assert.match(body, /^ {4}permissions:\n {6}contents: write\n {6}issues: write\n/m, "the record alone may write the history and the tickets");
    else assert.doesNotMatch(body, /: write$/m, `the job \`${name}\` writes nothing to the repository`);
  }
});

test("the mutants run in the shards of the plan, and their lane is judged also where a shard failed", () => {
  const shards = jobs.get("mutants-shards") ?? "";
  assert.match(shards, /^ {4}if: contains\(fromJSON\(needs\.plan\.outputs\.lanes\), 'mutants'\)$/m, "the shards run where the plan names the lane");
  assert.match(shards, /^ {8}shard: \$\{\{ fromJSON\(needs\.plan\.outputs\.shards\) \}\}$/m, "a job for each shard of the plan");
  assert.match(shards, new RegExp(`^ {6}fail-fast: false\\n {6}max-parallel: ${SHARDS_AT_ONCE}\\n`, "m"), "and no more of them at once than the plan says");
  assert.match(shards, /OF: \$\{\{ strategy\.job-total \}\}\n[\s\S]*mutants\.mjs run --shard "\$SHARD\/\$OF" /, "each job runs its shard of all of them");
  assert.match(shards, /^ {10}name: mutants-shard-\$\{\{ matrix\.shard \}\}$/m, "each shard keeps what it found under a name that the record does not take in");
  assert.match(shards, /CARGO_PROFILE_DEV_OPT_LEVEL: "0"\n {6}CARGO_PROFILE_DEV_DEBUG: "0"\n {6}RUST_MIN_STACK: "16777216"\n/, "the crates of the workspace build without optimisation and without debug information, and the tests get the stack that they then need");
  assert.match(shards, /printf '\[profile\.dev\.package\."\*"\]\\nopt-level = 1\\n' >> "\$\{CARGO_HOME:-\$HOME\/\.cargo\}\/config\.toml"\n[\s\S]*mutants\.mjs run /, "the dependencies keep the optimisation of the dev profile, set before the shard builds");
  const limit = /^ {4}timeout-minutes: \$\{\{ needs\.plan\.outputs\.week == 'true' && (\d+) \|\| (\d+) \}\}$/m.exec(shards);
  const stop = /STOP: \$\{\{ needs\.plan\.outputs\.week == 'true' && (\d+) \|\| (\d+) \}\}\n {8}run: timeout --signal=INT --kill-after=2m "\$\{STOP\}m" node tools\/nightly\/mutants\.mjs run /.exec(shards);
  assert.ok(limit && stop, "a shard is told to stop, by SIGINT, before the limit of its job");
  for (const at of [1, 2]) assert.equal(Number(limit[at]) - Number(stop[at]), 10, "ten minutes before it, for the steps before the shard and the upload after it");
  const judge = jobs.get("mutants") ?? "";
  assert.match(judge, /^ {4}needs: \[plan, mutants-shards\]$/m, "the lane waits for its shards");
  assert.match(judge, /^ {4}if: \$\{\{ !cancelled\(\) && needs\.plan\.result == 'success' && /m, "and is judged also where a shard failed or ended early");
  assert.match(judge, /^ {6}- name: Take what the shards found\n[\s\S]*pattern: mutants-shard-\*\n/m, "and takes in what each kept");
  assert.match(judge, /SHARDS: \$\{\{ needs\.plan\.outputs\.shards \}\}\n[\s\S]*mutants\.mjs judge mutants-in\/\* .*--shards "\$SHARDS"/, "the lane holds what the shards kept to the shards of the plan");
  assert.match(judge, /ENDED: \$\{\{ needs\.mutants-shards\.result \}\}\n[\s\S]*mutants\.mjs judge .*--ended "\$ENDED"/, "and is told how the job of the shards ended, so that a time limit is named as one");
  assert.match(jobs.get("plan") ?? "", /^ {6}shards: \$\{\{ steps\.plan\.outputs\.shards \}\}$/m, "the plan gives its shards to the lane");
});
