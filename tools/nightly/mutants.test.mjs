// The tests of the lane mutants of the night (mutants.mjs). They run no cargo-mutants and no cargo.
import { execFileSync } from "node:child_process";
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { argsOf, baseOf, CARGO_MUTANTS, CONFIG, configProblemsOf, coreOf, coresOf, examineOf, filesIn, moduleOf, moduleProblemsOf, mutantOf, RAN, reportOf, resultOf, runCrates, shardsIn } from "./mutants.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

test("a pure core is a whole file, the functions that its module doc names, or a function whose doc says so", () => {
  const files = new Map([
    ["crates/a/src/whole.rs", "//! The cost of a day.\n//!\n//! This is a pure core of the nightly mutation lane (B23).\n\npub fn day() {}\n"],
    ["crates/a/src/named.rs", "//! What a run cost. [`per_million`] and [`waited`] are pure cores of the nightly mutation lane (B23).\n\npub fn per_million() {}\n"],
    ["crates/b/src/one.rs", "//! The split of a total.\n\n/// The waiting of a total. This is a pure core of the nightly\n/// mutation lane (B23).\n#[must_use]\npub(crate) const fn waiting() {}\n\n/// Not this one.\nfn other() {}\n"],
    ["crates/b/src/none.rs", "//! The mutation of a run is no core.\n\npub fn mutation() {}\n"],
    ["crates/b/tests/whole.rs", "//! This is a pure core of the nightly mutation lane (B23).\n"],
    ["tools/whole.rs", "//! This is a pure core of the nightly mutation lane (B23).\n"],
  ]);
  assert.deepEqual(coresOf(files), [
    { crate: "a", file: "crates/a/src/named.rs", functions: ["per_million", "waited"] },
    { crate: "a", file: "crates/a/src/whole.rs", functions: [] },
    { crate: "b", file: "crates/b/src/one.rs", functions: ["waiting"] },
  ]);
  // A sentence that names nothing makes the whole file a core, beside one that names a function.
  assert.deepEqual(coreOf("//! [`a`] is a pure core of the nightly mutation lane. So is the rest: a pure core of the nightly mutation lane.\n"), { whole: true, functions: [] });
});

test("the repository's pure cores are found, and mutants.json names only crates that hold one", () => {
  const listed = execFileSync(process.execPath, [path.join(ROOT, "tools/nightly/mutants.mjs"), "cores"], { cwd: ROOT, encoding: "utf8" }).trim().split("\n");
  assert.ok(listed.includes("crates/hive-store/src/projections/cost/amounts.rs"), listed.join("\n"));
  assert.ok(listed.includes("crates/hive-store/src/projections/time/split.rs waiting"), listed.join("\n"));
  const crates = new Set(listed.map((line) => line.split("/")[1]));
  const config = JSON.parse(fs.readFileSync(path.join(ROOT, CONFIG), "utf8"));
  assert.deepEqual(configProblemsOf(config, crates, filesIn(ROOT)), []);
  const files = new Set(listed.map((line) => line.split(" ")[0]));
  for (const [crate, c] of Object.entries(config.crates)) for (const s of c.same) assert.ok(files.has(s.file), `${crate}: a mutant that changes nothing lies in a pure core: ${s.file}`);
});

test("where a crate names its modules, each core lies in one of them and each of them holds a test", () => {
  assert.deepEqual(["crates/a/src/b.rs", "crates/a/src/b/mod.rs", "crates/a/src/b/c.rs", "crates/a/src/lib.rs"].map(moduleOf), ["b", "b", "b::c", ""]);
  const core = "//! A pure core of the nightly mutation lane.\n";
  const files = new Map([
    ["crates/a/src/lib.rs", "mod cost;\nmod costs;\n"],
    ["crates/a/src/cost/mod.rs", core],
    ["crates/a/src/cost/day.rs", core],
    ["crates/a/src/cost/tests.rs", "    #[test]\n    fn a_day() {}\n"],
    ["crates/a/src/bare.rs", "fn f() {}\n"],
    ["crates/b/src/other.rs", core],
  ]);
  assert.deepEqual(moduleProblemsOf("a", ["cost"], files), []);
  assert.deepEqual(moduleProblemsOf("a", ["cost", "bare"], files), ["a: the module bare holds no test, so it judges nothing"]);
  const lost = (/** @type {string} */ file, /** @type {string} */ module) => `a: no module of the crate here judges the core ${file}, so each of its mutants would survive: add "${module}" to its modules, or the module above it that holds its tests`;
  // A core that is new outside the modules, also in one whose name goes on behind theirs.
  files.set("crates/a/src/costs.rs", core);
  assert.deepEqual(moduleProblemsOf("a", ["cost"], files), [lost("crates/a/src/costs.rs", "costs")]);
  files.delete("crates/a/src/costs.rs");
  // A module that the code names otherwise.
  assert.deepEqual(moduleProblemsOf("a", ["cots"], files), [lost("crates/a/src/cost/day.rs", "cost::day"), lost("crates/a/src/cost/mod.rs", "cost"), "a: there is no module cots: name it as the code does, or take it out"]);
  const named = { crates: { a: { tests: [], modules: ["cots"], timeout: 9, floor: 0, same: [] } } };
  assert.equal(configProblemsOf(named, new Set(["a"]), files).length, 3, "and the lane asks before it runs");
});

test("the lane installs the version of cargo-mutants whose lists the judge reads", () => {
  const workflow = fs.readFileSync(path.join(ROOT, ".github/workflows/nightly.yml"), "utf8");
  const pinned = [...workflow.matchAll(/cargo install cargo-mutants --version (\S+) --locked/g)].map((m) => m[1]);
  assert.deepEqual(pinned, [CARGO_MUTANTS]);
});

test("mutants.json states the tests, a floor and a reason for each mutant that changes nothing", () => {
  assert.deepEqual(configProblemsOf({ crates: { a: { tests: [], floor: 0.8, same: [{ file: "crates/a/src/x.rs", mutant: "replace f -> u8 with 0", reason: "f is 0 there" }] } } }, new Set(["a"])), []);
  assert.deepEqual(configProblemsOf({ crates: { a: { tests: [1], floor: 1.5, same: [{ file: "x", mutant: "y", reason: " " }] }, b: { tests: [], floor: 0, same: [] } } }, new Set(["a"])), [
    "a: tests is a list of the names of test targets",
    "a: floor is a share between 0 and 1",
    'a: a mutant that changes nothing names its file, its mutant and its reason: {"file":"x","mutant":"y","reason":" "}',
    "b: the crate holds no pure core",
  ]);
  const modules = (/** @type {unknown} */ named, tests = /** @type {string[]} */ ([])) => configProblemsOf({ crates: { a: { tests, modules: named, timeout: 240, floor: 0, same: [] } } });
  assert.deepEqual(modules(["projections::cost", "sanitizer"]), []);
  for (const named of [[], "sanitizer", [1], ["a:b"], ["--skip"]]) assert.deepEqual(modules(named), ["a: modules is a list of modules of the crate, as a::b"], JSON.stringify(named));
  assert.deepEqual(modules(["a"], ["accounts"]), ["a: modules stands where tests names no test target"], "a test target has modules of its own");
  const timed = (/** @type {object} */ more) => configProblemsOf({ crates: { a: { tests: [], floor: 0, same: [], ...more } } });
  for (const more of [{ modules: ["a"] }, { timeout: 240 }, { modules: ["a"], timeout: 0 }, { modules: ["a"], timeout: "240" }]) assert.deepEqual(timed(more), ["a: timeout is the least time of a mutant in whole seconds, and stands where modules does"], JSON.stringify(more));
  assert.deepEqual(configProblemsOf({}), ["mutants.json holds no object crates"]);
});

test("cargo-mutants is given the cores of a crate, its shard, its tests and the diff of a night", () => {
  const cores = [
    { file: "crates/a/src/whole.rs", functions: [] },
    { file: "crates/a/src/named.rs", functions: ["per_million", "waited"] },
  ];
  const examine = examineOf(cores);
  assert.equal(examine, "crates/a/src/whole\\.rs:|crates/a/src/named\\.rs:.*\\b(?:in|replace) (?:\\w+::)*(?:per_million|waited)\\b");
  const re = new RegExp(examine);
  for (const name of ["crates/a/src/whole.rs:3:5: replace day -> u64 with 0", "crates/a/src/named.rs:9:14: replace * with + in per_million", "crates/a/src/named.rs:2:1: replace Cost::waited -> bool with true"]) assert.match(name, re);
  for (const name of ["crates/a/src/named.rs:20:1: replace other -> u64 with 0", "crates/a/src/named.rs:9:14: replace * with + in per_millions", "crates/a/src/wholes.rs:3:5: replace day -> u64 with 0"]) assert.doesNotMatch(name, re);
  const week = argsOf("a", cores, { tests: ["cost"] }, { shard: "1/4", out: "out/a" });
  assert.deepEqual(week.slice(0, 13), ["cargo", "mutants", "--package", "a", "--no-shuffle", "--jobs", "2", "--shard", "1/4", "--output", "out/a", "--file", "crates/a/src/whole.rs"]);
  assert.ok(!week.includes("--in-diff"));
  assert.deepEqual(week.slice(week.indexOf("--")), ["--", "--lib", "--test", "cost"]);
  const night = argsOf("a", cores, {}, { shard: "0/1", out: "out/a", diff: "out/a/night.diff" });
  assert.deepEqual(night.slice(night.indexOf("--in-diff"), night.indexOf("--in-diff") + 2), ["--in-diff", "out/a/night.diff"]);
  assert.deepEqual(night.slice(night.indexOf("--")), ["--", "--lib"]);
  const some = argsOf("a", cores, { tests: [], modules: ["b::c", "d"], timeout: 240 }, { shard: "0/1", out: "out/a" });
  assert.deepEqual(some.slice(some.indexOf("--minimum-test-timeout"), some.indexOf("--")), ["--minimum-test-timeout", "240"], "a mutant has the time that all the unit tests gave it");
  assert.ok(!week.includes("--minimum-test-timeout"));
  assert.deepEqual(some.slice(some.indexOf("--")), ["--", "--lib", "--", "b::c::", "d::"], "the unit tests of the modules that the crate names, and no other");
});

test("a night mutates what changed since the last night on the schedule whose lane mutants passed", () => {
  const passed = { mutants: "passed", tests: "passed" };
  const nights = [
    { night: "2026-12-15", event: "schedule", commit: "aaaaaaa0", lanes: passed },
    { night: "2026-12-16", event: "schedule", commit: "aaaaaaa1", lanes: passed },
    { night: "2026-12-17", event: "schedule", commit: "bbbbbbb2", lanes: { mutants: "failed", tests: "passed" } },
    { night: "2026-12-18", event: "schedule", commit: "bbbbbbb3", lanes: { mutants: "not run", tests: "passed" } },
    { night: "2026-12-18", event: "schedule", commit: "bbbbbbb4", lanes: { tests: "passed" } },
    { night: "2026-12-18", event: "workflow_dispatch", commit: "ccccccc3", lanes: passed },
  ];
  const text = (/** @type {object[]} */ lines) => lines.map((n) => JSON.stringify(n)).join("\n");
  // A later night whose lane failed, or did not run, leaves the base at the earlier one that passed.
  assert.equal(baseOf(text(nights)), "aaaaaaa1");
  assert.equal(baseOf(text([...nights, { night: "2026-12-19", event: "schedule", commit: "ddddddd5", lanes: passed }])), "ddddddd5");
  assert.equal(baseOf(text(nights.slice(2))), null);
  assert.equal(baseOf(""), null);
  assert.equal(baseOf(JSON.stringify({ event: "schedule", commit: "--output=x", lanes: passed })), null);
});

test("a line of mutants.out is its file and its mutant, without the place, which moves", () => {
  assert.deepEqual(mutantOf("crates/a/src/x.rs:12:5: replace f -> u8 with 0\n"), { file: "crates/a/src/x.rs", line: 12, mutant: "replace f -> u8 with 0" });
});

const config = { crates: { a: { floor: 0.75, same: [{ file: "crates/a/src/x.rs", mutant: "replace g -> u8 with 0", reason: "g is 0 there" }] } } };
const shard = (/** @type {string} */ k, /** @type {Record<string, string[]>} */ lists, code = 2) => ({ shard: k, crates: { a: { code, mutated: true, lists } } });

test("a night fails on a mutant that survives, unless it changes nothing", () => {
  const caught = ["crates/a/src/x.rs:1:1: replace f -> u8 with 1", "crates/a/src/x.rs:2:1: replace f -> u8 with 0"];
  const passed = resultOf({ system: "linux-x86_64", night: "2026-12-18", week: false }, [shard("0/1", { caught, missed: ["crates/a/src/x.rs:30:1: replace g -> u8 with 0"] })], config, 1);
  assert.equal(passed.passed, true, passed.failures.join("\n"));
  assert.deepEqual(passed.shares.a, { caught: 2, missed: 0, timeout: 0, unviable: 0, share: 1 });
  const failed = resultOf({ system: "linux-x86_64", night: "2026-12-18", week: false }, [shard("0/1", { caught, missed: ["crates/a/src/x.rs:9:1: replace h -> bool with true"] })], config, 1);
  assert.equal(failed.passed, false);
  assert.deepEqual(failed.failures, ["linux-x86_64: a mutant survives: a: crates/a/src/x.rs:9:1: replace h -> bool with true"]);
  assert.equal(failed.lane, "mutants");
  // One of the same name in another file is another mutant.
  const elsewhere = resultOf({ system: "linux-x86_64", night: "2026-12-18", week: false }, [shard("0/1", { caught, missed: ["crates/a/src/y.rs:30:1: replace g -> u8 with 0"] })], config, 1);
  assert.deepEqual(elsewhere.failures, ["linux-x86_64: a mutant survives: a: crates/a/src/y.rs:30:1: replace g -> u8 with 0"]);
  // A night with nothing changed in the cores mutates nothing and passes.
  const none = resultOf({ system: "linux-x86_64", night: "2026-12-18", week: false }, [{ shard: "0/1", crates: { a: { code: 0, mutated: false, lists: {} } } }], config, 1);
  assert.equal(none.passed, true);
});

test("the week holds the share of each crate against its floor, over every shard, and lists what survives", () => {
  const week = { system: "linux-x86_64", night: "2026-12-20", week: true };
  const shards = [
    shard("0/2", { caught: ["c:1:1: one", "c:2:1: two"], timeout: ["c:3:1: three"], unviable: ["c:4:1: four"] }, 3),
    shard("1/2", { caught: ["c:5:1: five"], missed: ["c:6:1: six"] }),
  ];
  const held = resultOf(week, shards, config, 2);
  assert.equal(held.passed, true, held.failures.join("\n"));
  assert.deepEqual(held.shares.a, { caught: 3, missed: 1, timeout: 1, unviable: 1, share: 0.8 });
  assert.deepEqual(held.survivors, ["a: c:6:1: six"]);
  const under = resultOf(week, [shards[1]], config, 2);
  assert.deepEqual(under.failures, ["linux-x86_64: 1 of 2 shards left nothing: their job ended before cargo-mutants did", "linux-x86_64: a caught 50.0 % of its mutants, under its floor of 75.0 %"]);
  // A share exactly at the floor holds it.
  const at = resultOf(week, [shard("0/1", { caught: ["c:1:1: one", "c:2:1: two", "c:3:1: three"], missed: ["c:4:1: four"] })], config, 1);
  assert.equal(at.shares.a.share, 0.75);
  assert.equal(at.passed, true, at.failures.join("\n"));
  // The judge prints the survivors beside the shares and the failures.
  assert.deepEqual(reportOf(under), [
    "a: 1 caught, 0 timed out, 1 survived, 0 unviable: 50.0 %",
    "survives: a: c:6:1: six",
    "linux-x86_64: 1 of 2 shards left nothing: their job ended before cargo-mutants did",
    "linux-x86_64: a caught 50.0 % of its mutants, under its floor of 75.0 %",
  ]);
});

test("a shard that was stopped at its time limit fails the lane in other words than one that left nothing", () => {
  const of = { system: "linux-x86_64", night: "2026-12-24", week: false };
  assert.deepEqual(resultOf(of, [], config, 1, "cancelled").failures, ["linux-x86_64: ran out of its time: 1 of 1 shards stopped at the limit of the job, and the mutants that survived there stand in the log of the shard alone"]);
  assert.deepEqual(resultOf(of, [], config, 1, "failure").failures, ["linux-x86_64: 1 of 1 shards left nothing: their job ended before cargo-mutants did"]);
  assert.equal(resultOf(of, [shard("0/1", { caught: ["c:1:1: one"] })], config, 1, "success").passed, true);
});

test("a shard that is told to stop keeps what it found, crate by crate, and the judge names it and what was not reached", async (t) => {
  const out = fs.mkdtempSync(path.join(os.tmpdir(), "hive-mutants-"));
  t.after(() => fs.rmSync(out, { recursive: true, force: true }));
  const read = () => JSON.parse(fs.readFileSync(path.join(out, RAN), "utf8"));
  /** @param {string} crate */
  const of = (crate) => ({ crate, folder: path.join(out, crate), argv: ["mutate", crate] });
  let told = false;
  /** @type {any[]} what stood in the file as each crate began */
  const before = [];
  const spawn = async (/** @type {string[]} */ [, crate]) => {
    before.push(read());
    const made = path.join(out, crate, "mutants.out");
    fs.mkdirSync(made, { recursive: true });
    fs.writeFileSync(path.join(made, "mutants.json"), JSON.stringify([1, 2, 3, 4]));
    fs.writeFileSync(path.join(made, "caught.txt"), `crates/${crate}/src/x.rs:1:1: one\n`);
    if (crate === "b") fs.writeFileSync(path.join(made, "missed.txt"), "crates/b/src/x.rs:2:1: two\n");
    told = crate === "b";
    return told ? 1 : 0;
  };
  await runCrates([of("a"), of("b"), of("c"), { ...of("d"), argv: null }], "0/1", out, { spawn, stopped: () => told });
  assert.equal(before.length, 2, "no crate is begun once the shard is told to stop");
  assert.deepEqual(before[0].planned, ["a", "b", "c", "d"]);
  assert.deepEqual(Object.keys(before[1].crates).sort(), ["a", "d"], "the file holds the first crate before the second begins");
  assert.ok(!fs.existsSync(path.join(out, "b", "mutants.out")), "what cargo-mutants wrote, its lock among it, is not uploaded");
  const night = { system: "linux-x86_64", night: "2026-12-24", week: false };
  assert.deepEqual(resultOf(night, shardsIn([out]), config, 1).failures, [
    "linux-x86_64: ran out of its time: shard 0/1 stopped in b after 2 of 4 mutants",
    "linux-x86_64: ran out of its time: shard 0/1 did not reach c",
    "linux-x86_64: a mutant survives: b: crates/b/src/x.rs:2:1: two",
  ]);
  // A shard whose script broke, and that nobody told to stop, did not run out of its time.
  assert.deepEqual(resultOf(night, [before[1]], config, 1).failures, ["linux-x86_64: ended early: shard 0/1 did not reach b, c"]);
});

test("in the week a crate that a shard did not finish is held to no floor, and the lane fails all the same", () => {
  const week = { system: "linux-x86_64", night: "2026-12-27", week: true };
  const cut = shard("0/1", { missed: ["c:1:1: one"] });
  Object.assign(cut.crates.a, { stopped: true, found: 9 });
  assert.deepEqual(resultOf(week, [cut], config, 1).failures, ["linux-x86_64: ran out of its time: shard 0/1 stopped in a after 1 of 9 mutants"]);
  assert.deepEqual(resultOf(week, [cut], config, 1).survivors, ["a: c:1:1: one"]);
});

test("a crate with a core that yields no viable mutant fails the week, and passes a night", () => {
  const none = (/** @type {boolean} */ week) => resultOf({ system: "linux-x86_64", night: "2026-12-20", week }, [shard("0/2", { unviable: ["c:1:1: one"] }, 0), shard("1/2", {}, 0)], config, 2);
  assert.deepEqual(none(true).failures, ["linux-x86_64: a yields no viable mutant in the week: the expression of its cores matches none, or none of them builds"]);
  assert.equal(none(false).passed, true, none(false).failures.join("\n"));
});

test("cargo-mutants that gives no answer fails the lane", () => {
  const result = resultOf({ system: "linux-x86_64", night: "2026-12-18", week: false }, [shard("0/1", {}, 4), shard("0/1", {}, null)], config, 1);
  assert.deepEqual(result.failures, ["linux-x86_64: a, shard 0/1: cargo-mutants ended with code 4", "linux-x86_64: a, shard 0/1: cargo-mutants ended with a signal"]);
});

test("the judge reads a night of one shard, which the download unpacks straight into its folder, and an empty night passes and says so", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-mutants-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const of = { system: "linux-x86_64", night: "2026-12-21", week: false };
  /** @param {string} folder @param {object} ran */
  const kept = (folder, ran) => {
    fs.mkdirSync(path.join(folder, "a"), { recursive: true });
    fs.writeFileSync(path.join(folder, "a", "night.diff"), "diff\n");
    fs.writeFileSync(path.join(folder, RAN), JSON.stringify(ran));
  };
  /** @param {string} folder */
  const given = (folder) => fs.readdirSync(folder).map((name) => path.join(folder, name));
  // The one artifact of a night lies in the folder of the download itself, so `mutants-in/*` names
  // its ran.json and the folder of its crate: cargo-mutants found nothing to mutate in the diff.
  const empty = path.join(root, "empty");
  kept(empty, { shard: "0/1", crates: { a: { code: 0, mutated: true, lists: { caught: [], missed: [], timeout: [], unviable: [] } }, b: { code: 0, mutated: false, lists: {} } } });
  const passed = resultOf(of, shardsIn(given(empty)), config, 1);
  assert.equal(passed.passed, true, passed.failures.join("\n"));
  assert.deepEqual(reportOf(passed), [
    "a: 0 caught, 0 timed out, 0 survived, 0 unviable: 100.0 %",
    "b: 0 caught, 0 timed out, 0 survived, 0 unviable: 100.0 %",
    "linux-x86_64: no mutant to test this night: nothing that cargo-mutants mutates changed in the pure cores since the base",
  ]);
  // The same layout with a mutant that survives still fails, and names it.
  const survives = path.join(root, "survives");
  kept(survives, shard("0/1", { caught: ["crates/a/src/x.rs:1:1: replace f -> u8 with 1"], missed: ["crates/a/src/x.rs:9:1: replace h -> bool with true"] }));
  const failed = resultOf(of, shardsIn(given(survives)), config, 1);
  assert.deepEqual(failed.failures, ["linux-x86_64: a mutant survives: a: crates/a/src/x.rs:9:1: replace h -> bool with true"]);
  assert.ok(!reportOf(failed).some((line) => line.includes("no mutant to test")));
  // Several artifacts lie each in a folder of its own, and a folder named twice counts once, so a
  // shard that left nothing is still missed.
  const week = path.join(root, "week");
  kept(path.join(week, "mutants-shard-0"), shard("0/2", { caught: ["c:1:1: one"] }));
  fs.mkdirSync(path.join(week, "mutants-shard-1"), { recursive: true });
  const shards = shardsIn([...given(week), path.join(week, "mutants-shard-0"), path.join(week, "mutants-shard-0", RAN)]);
  assert.deepEqual(shards.map((s) => s.shard), ["0/2"]);
  assert.deepEqual(resultOf({ ...of, week: true }, shards, config, 2).failures.slice(0, 1), ["linux-x86_64: 1 of 2 shards left nothing: their job ended before cargo-mutants did"]);
});
