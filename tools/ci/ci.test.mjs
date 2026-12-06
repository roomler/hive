// Tests of the scripts that CI runs. Run: node --test tools/ci/*.test.mjs
// No network and no model. Some tests build throwaway git repositories in the system's temporary
// folder, and one answers the questions of the gate from a server on this machine.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";
import { scopeOf, decide, outputOf } from "./scope.mjs";
import { affected, flagsOf, docFlagsOf, misplaced } from "./crates.mjs";
import { commands, nothingToMeasure, cover } from "./cover.mjs";
import { parseLcov, writeLcov, relative, byCrate, parseFloors, hold } from "./coverage.mjs";
import { APPROVED, MOVED, WRITERS, PERSON, namesOf, ticketFits, authorToAsk, fromHere, runOf, judgedLine } from "./gate.mjs";
import { CHECK, WORKFLOW, EVENT, newest, judgedIn, verdict, genuine, queueCommand } from "./genuine.mjs";
import { REQUIRED, LABEL, wanted, holds, requiredIn, stageOf, settle } from "./settings.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-ci-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};
const gitIn = (dir) => (...argv) => execFileSync("git", ["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", "-c", "core.hooksPath=", ...argv], { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
const write = (dir, name, text) => {
  fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
  fs.writeFileSync(path.join(dir, name), text);
};

// ---- a script as the program that was started

// The mistake that this guards against is a quiet one: a check that takes itself for a module that
// another one loaded does nothing, and ends with success.
test("a script knows that it was started, also where the command line reaches it through a link", (t) => {
  const dir = scratch(t);
  const main = pathToFileURL(path.join(here, "main.mjs")).href;
  write(dir, "real/script.mjs", `import { isMain } from ${JSON.stringify(main)};\nconsole.log(isMain(import.meta.url) ? "started" : "loaded");\n`);
  write(dir, "real/loader.mjs", 'import "./script.mjs";\n');
  // A junction on Windows, which needs no right that a runner lacks, and a symbolic link elsewhere.
  fs.symlinkSync(path.join(dir, "real"), path.join(dir, "link"), "junction");
  const run = (...file) => execFileSync(process.execPath, [path.join(dir, ...file)], { encoding: "utf8" }).trim();
  assert.equal(run("real", "script.mjs"), "started");
  assert.equal(run("link", "script.mjs"), "started");
  assert.equal(run("real", "loader.mjs"), "loaded");
  // Every script of this folder asks the same question, and none compares the two paths as text.
  for (const name of fs.readdirSync(here).filter((n) => n.endsWith(".mjs") && !n.endsWith(".test.mjs") && n !== "main.mjs")) {
    const text = fs.readFileSync(path.join(here, name), "utf8");
    assert.match(text, /^if \(isMain\(import\.meta\.url\)\) \{$/m, name);
    assert.doesNotMatch(text, /process\.argv\[1\]/, name);
  }
});

// Blocks that come later own folders under tools/ and hold no turn on the justfile. Their tests run
// in CI only because the recipe finds every test under tools/.
test("`just tools` runs every test of a script under tools/, at any depth, and none of a package", (t) => {
  const recipe = fs.readFileSync(path.join(root, "justfile"), "utf8").match(/^tools:.*\r?\n((?:[ \t]+\S.*(?:\r?\n|$))+)/m);
  assert.ok(recipe, "the justfile has a recipe `tools`");
  const lines = recipe[1].split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  assert.deepEqual(lines, ['node --test "tools/**/*.test.mjs"']);
  const dir = scratch(t);
  const named = (name) => `import { test } from "node:test";\ntest(${JSON.stringify(name)}, () => {});\n`;
  write(dir, "tools/ci/top.test.mjs", named("top"));
  write(dir, "tools/later/b/c/deep.test.mjs", named("deep"));
  write(dir, "tools/later/node_modules/pkg/package.test.mjs", named("package"));
  write(dir, "tools/later/helper.mjs", named("helper"));
  write(dir, "elsewhere/outside.test.mjs", named("outside"));
  // The runner tells a test file that it runs under another runner by this variable. Here it runs alone.
  const env = { ...process.env };
  delete env.NODE_TEST_CONTEXT;
  const r = spawnSync(process.execPath, ["--test", "--test-reporter=tap", "tools/**/*.test.mjs"], { cwd: dir, encoding: "utf8", env });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.deepEqual([...r.stdout.matchAll(/^ok \d+ - (\S+)$/gm)].map((m) => m[1]).sort(), ["deep", "top"]);
});

// ---- scope

test("a change to a crate needs that crate, and a change to its manifest has the advisories read", () => {
  assert.deepEqual(scopeOf(["crates/hive-core/src/id/mod.rs", "crates/hive-store/tests/log.rs", "crates/hive-core/src/lib.rs"]), { rust: ["hive-core", "hive-store"], ui: false, deps: false });
  assert.deepEqual(scopeOf(["crates/hive-core/Cargo.toml"]), { rust: ["hive-core"], ui: false, deps: true });
  // A page inside a crate may be the text of its documentation, so it counts as the crate.
  assert.deepEqual(scopeOf(["crates/hive-core/README.md"]).rust, ["hive-core"]);
});

test("a light change needs no heavy check, and the web UI is built for its own paths", () => {
  const light = ["docs/plan.md", "docs/concepts/event.md", "README.md", "CONTRIBUTING.md", "plan/owners.toml", "plan/blocks/0-foundations.mjs", "tools/docs-check/check.mjs", ".github/ISSUE_TEMPLATE/contract-change.yml", ".github/pull_request_template.md", "LICENSE", ".gitignore"];
  for (const path of light) assert.deepEqual(scopeOf([path]), { rust: [], ui: false, deps: false }, path);
  assert.deepEqual(outputOf(scopeOf(light)), { rust: "none", ui: "false", deps: "false", heavy: "false" });
  assert.deepEqual(outputOf(scopeOf(["ui/src/App.vue", "docs/plan.md"])), { rust: "none", ui: "true", deps: "false", heavy: "true" });
});

test("what the checks themselves are made of needs everything, and so does a path that no line names", () => {
  for (const path of ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "justfile", "coverage.toml", ".config/nextest.toml", ".config/deny.toml", ".github/workflows/ci.yml", "tools/ci/scope.mjs", ".gitattributes", "crates/notes.txt", "a/new/kind.of.file"]) {
    const s = scopeOf([path, "docs/plan.md"]);
    assert.equal(s.rust, "all", path);
    assert.equal(s.ui, true, path);
  }
  for (const path of ["Cargo.toml", "Cargo.lock", ".config/deny.toml"]) assert.equal(scopeOf([path]).deps, true, path);
  assert.equal(scopeOf(["justfile"]).deps, false);
  assert.deepEqual(outputOf(scopeOf(["crates/hive-core/src/lib.rs", "justfile"])), { rust: "all", ui: "true", deps: "false", heavy: "true" });
});

test("a pull request is checked by its paths, the merge queue in full, and anything else in full as well", () => {
  const crate = ["crates/hive-core/src/lib.rs"];
  assert.deepEqual(outputOf(decide("pull_request", crate)), { rust: "hive-core", ui: "false", deps: "false", heavy: "true" });
  assert.deepEqual(outputOf(decide("merge_group", crate)), { rust: "all", ui: "true", deps: "false", heavy: "true" });
  assert.deepEqual(outputOf(decide("merge_group", ["crates/hive-core/Cargo.toml"])).deps, "true");
  for (const event of ["pull_request", "merge_group"]) {
    assert.deepEqual(outputOf(decide(event, ["docs/plan.md"])), { rust: "none", ui: "false", deps: "false", heavy: "false" }, event);
    assert.deepEqual(outputOf(decide(event, null)), { rust: "all", ui: "true", deps: "true", heavy: "true" }, `${event}, with a change that could not be read`);
  }
  for (const event of ["push", "schedule", "workflow_dispatch", ""]) assert.equal(outputOf(decide(event, ["docs/plan.md"])).rust, "all", event);
});

test("the scope is read from the merge that git holds, and everything is checked where that is not the merge of the event", (t) => {
  const dir = scratch(t);
  const git = gitIn(dir);
  git("init", "--quiet", "--initial-branch=main");
  write(dir, "crates/hive-core/src/lib.rs", "// one\n");
  write(dir, "docs/plan.md", "# The plan\n");
  git("add", "-A");
  git("commit", "--quiet", "-m", "base");
  git("checkout", "--quiet", "-b", "change");
  write(dir, "crates/hive-core/src/lib.rs", "// two\n");
  write(dir, "docs/plan.md", "# The plan, changed\n");
  git("commit", "--quiet", "-am", "change");
  const head = git("rev-parse", "HEAD");
  git("checkout", "--quiet", "main");
  write(dir, "docs/other.md", "# Another page\n");
  git("add", "-A");
  git("commit", "--quiet", "-m", "the branch moved on");
  const base = git("rev-parse", "HEAD");
  git("merge", "--quiet", "--no-ff", "-m", "merge", "change");
  const run = (event, payload) => {
    const out = path.join(dir, "..", `${path.basename(dir)}.out`);
    fs.writeFileSync(out, "");
    t.after(() => fs.rmSync(out, { force: true }));
    const eventPath = path.join(dir, "..", `${path.basename(dir)}.json`);
    fs.writeFileSync(eventPath, JSON.stringify(payload));
    t.after(() => fs.rmSync(eventPath, { force: true }));
    const r = spawnSync(process.execPath, [path.join(here, "scope.mjs")], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_EVENT_NAME: event, GITHUB_EVENT_PATH: eventPath, GITHUB_OUTPUT: out } });
    assert.equal(r.status, 0, r.stderr);
    return { said: r.stdout, out: fs.readFileSync(out, "utf8") };
  };
  // What the branch gained meanwhile, docs/other.md, is no part of the change.
  const pr = run("pull_request", { pull_request: { head: { sha: head } } });
  assert.equal(pr.out, "rust=hive-core\nui=false\ndeps=false\nheavy=true\n");
  assert.match(pr.said, /^2 paths changed\. The checks follow the paths of the change\.\n/);
  assert.equal(run("pull_request", { pull_request: { head: { sha: base } } }).out, "rust=all\nui=true\ndeps=true\nheavy=true\n", "the checkout is not the merge of that pull request");
  // In the queue the change is read against the first parent of the commit, whatever base the event names.
  const merged = git("rev-parse", "HEAD");
  assert.equal(run("merge_group", { merge_group: { base_sha: base, head_sha: merged } }).out, "rust=all\nui=true\ndeps=false\nheavy=true\n");
  assert.equal(run("merge_group", { merge_group: { base_sha: head, head_sha: merged } }).out, "rust=all\nui=true\ndeps=false\nheavy=true\n", "a base that is not the first parent is not used");
  assert.match(run("merge_group", { merge_group: { base_sha: head, head_sha: merged } }).said, /^2 paths changed\./);
  assert.equal(run("merge_group", { merge_group: { base_sha: base, head_sha: head } }).out, "rust=all\nui=true\ndeps=true\nheavy=true\n", "the checkout is not the commit that the event names");
  assert.equal(run("push", {}).out, "rust=all\nui=true\ndeps=true\nheavy=true\n");
});

// ---- crates

const pkg = (name, ...deps) => ({ name, targets: [{ kind: [name === "hive-cli" ? "bin" : "lib"], doctest: name !== "hive-cli" }], dependencies: deps.map((d) => (typeof d === "string" ? { name: d, source: null } : d)) });
const WORKSPACE = { packages: [pkg("hive-core", { name: "serde", source: "registry+https://github.com/rust-lang/crates.io-index" }), pkg("hive-store", "hive-core"), pkg("hive-api", "hive-store"), pkg("hive-cli", "hive-api", "hive-core"), pkg("hive-testkit")] };

test("a crate is checked with every crate that depends on it, through any number of crates", () => {
  assert.deepEqual(affected(WORKSPACE, ["hive-api"]), ["hive-api", "hive-cli"]);
  assert.deepEqual(affected(WORKSPACE, ["hive-store"]), ["hive-api", "hive-cli", "hive-store"]);
  assert.deepEqual(affected(WORKSPACE, ["hive-testkit"]), ["hive-testkit"]);
  assert.deepEqual(affected(WORKSPACE, ["hive-cli", "hive-testkit"]), ["hive-cli", "hive-testkit"]);
  assert.equal(flagsOf(affected(WORKSPACE, ["hive-api"])), "-p hive-api -p hive-cli");
  // The examples in the documentation are run for the crates that have a library.
  assert.equal(docFlagsOf(WORKSPACE, affected(WORKSPACE, ["hive-api"])), "-p hive-api");
  assert.equal(docFlagsOf(WORKSPACE, ["hive-cli"]), "");
  assert.equal(docFlagsOf(WORKSPACE, null), "--workspace");
  // A crate from outside that bears the name of one of ours is no crate of the workspace.
  const twin = { packages: [pkg("hive-core"), pkg("hive-store", { name: "hive-core", source: "registry+https://github.com/rust-lang/crates.io-index" })] };
  assert.deepEqual(affected(twin, ["hive-core"]), ["hive-core"]);
});

test("the whole workspace is meant where every crate is touched, and where a crate is gone", () => {
  assert.equal(affected(WORKSPACE, ["hive-core", "hive-testkit"]), null);
  assert.equal(affected(WORKSPACE, ["hive-gone"]), null, "nobody can say what depended on a crate that is no longer there");
  assert.equal(flagsOf(null), "--workspace");
  const bad = spawnSync(process.execPath, [path.join(here, "crates.mjs"), "hive-core; rm -rf ."], { encoding: "utf8" });
  assert.equal(bad.status, 2);
});

// ---- the tests under coverage

test("the tests and the report are two commands of cargo, each for the chosen crates", () => {
  assert.deepEqual(commands("2", "2", ["-p", "hive-core", "-p", "hive-store"]), {
    tests: ["llvm-cov", "nextest", "--locked", "--no-tests=pass", "--partition", "slice:2/2", "--no-report", "-p", "hive-core", "-p", "hive-store"],
    report: ["llvm-cov", "report", "--lcov", "--output-path", "target/lcov.info", "-p", "hive-core", "-p", "hive-store"],
  });
  assert.deepEqual(commands("1", "1", ["--workspace"]).tests.slice(-2), ["--no-report", "--workspace"]);
  assert.deepEqual(commands("1", "1", ["--workspace"]).report, ["llvm-cov", "report", "--lcov", "--output-path", "target/lcov.info"]);
  // A wrong call is refused before cargo is started.
  for (const argv of [[], ["0", "2", "--workspace"], ["3", "2", "--workspace"], ["1", "2"], ["1", "2", "--workspace", "--no-fail-fast"], ["1", "2", "-p"], ["1", "2", "-p", "a b"]]) {
    const called = spawnSync(process.execPath, [path.join(here, "cover.mjs"), ...argv], { encoding: "utf8" });
    assert.equal(called.status, 2, argv.join(" "));
    assert.match(called.stderr, /^Usage: /);
  }
});

test("a failing test fails the run, and a report with nothing to measure does not", () => {
  // What llvm-cov wrote on the runners where no chosen crate held a function for that system.
  const NOTHING = "error: failed to generate report: process didn't exit successfully\n--- stderr\nerror: failed to load coverage: 'seeded-549a, hive_core-9fb9': no coverage data found\nerror: could not load coverage information\n";
  assert.equal(nothingToMeasure(NOTHING), true);
  assert.equal(nothingToMeasure("error: failed to load coverage: malformed instrumentation profile data\n"), false);
  assert.equal(nothingToMeasure(""), false);
  // `steps` are the answers of cargo, in the order it is started.
  const cargo = (...steps) => {
    const asked = [];
    return { asked, run: (argv, quiet) => (asked.push(`${argv[1]}${quiet ? " quiet" : ""}`), steps.shift()) };
  };
  const failed = cargo({ status: 100 });
  assert.deepEqual(cover("1", "2", ["--workspace"], failed.run), { code: 100 });
  assert.deepEqual(failed.asked, ["nextest"], "the report is not written for tests that failed");
  const passed = cargo({ status: 0 }, { status: 0, stderr: "" });
  assert.deepEqual(cover("1", "2", ["--workspace"], passed.run), { code: 0 });
  assert.deepEqual(passed.asked, ["nextest", "report quiet"]);
  assert.deepEqual(cover("1", "2", ["-p", "hive-core"], cargo({ status: 0 }, { status: 1, stderr: NOTHING }).run), { code: 0, empty: true });
  const broken = "error: failed to load coverage: malformed instrumentation profile data\n";
  assert.deepEqual(cover("1", "2", ["-p", "hive-core"], cargo({ status: 0 }, { status: 1, stderr: broken }).run), { code: 1, stderr: broken });
  // A step that a signal ended has no code, and that is a failure too.
  assert.deepEqual(cover("1", "2", ["--workspace"], cargo({ status: null }).run), { code: 1 });
  assert.equal(cover("1", "2", ["--workspace"], cargo({ status: 0 }, { status: null, stderr: "" }).run).code, 1);
});

// ---- coverage

const LINUX =["TN:", "SF:/home/runner/work/hive/hive/crates/hive-core/src/id/mod.rs", "FN:1,new", "FN:5,parse", "FNDA:3,new", "FNDA:0,parse", "DA:1,3", "DA:2,3", "DA:5,0", "DA:6,0", "LF:4", "LH:2", "end_of_record", "SF:/home/runner/work/hive/hive/crates/hive-core/tests/ids.rs", "DA:1,1", "end_of_record", "SF:/home/runner/.cargo/registry/src/index/serde/src/lib.rs", "DA:1,9", "end_of_record", ""].join("\n");
const WINDOWS = ["SF:D:\\a\\hive\\hive\\crates\\hive-core\\src\\id\\mod.rs", "FN:5,parse", "FNDA:2,parse", "DA:1,0", "DA:5,2", "DA:9,1", "end_of_record", "SF:D:\\a\\hive\\hive\\crates\\hive-node\\src\\service.rs", "DA:1,0", "DA:2,0", "end_of_record", ""].join("\r\n");

test("the reports of the systems are merged line by line, with their paths from the root of the checkout", () => {
  const files = new Map();
  for (const [k, v] of relative(parseLcov(LINUX), "/home/runner/work/hive/hive")) files.set(k, v);
  assert.deepEqual([...files.keys()], ["crates/hive-core/src/id/mod.rs", "crates/hive-core/tests/ids.rs"], "a file outside the checkout is left out");
  // The same paths arrive from Windows with \ and with the letter of the drive in either case.
  const merged = parseLcov(writeLcov(relative(parseLcov(WINDOWS), "d:\\a\\hive\\hive\\")), parseLcov(writeLcov(files)));
  assert.equal(
    writeLcov(merged),
    ["SF:crates/hive-core/src/id/mod.rs", "FN:1,new", "FN:5,parse", "FNDA:3,new", "FNDA:2,parse", "FNF:2", "FNH:2", "DA:1,3", "DA:2,3", "DA:5,2", "DA:6,0", "DA:9,1", "LF:5", "LH:4", "end_of_record", "SF:crates/hive-core/tests/ids.rs", "FNF:0", "FNH:0", "DA:1,1", "LF:1", "LH:1", "end_of_record", "SF:crates/hive-node/src/service.rs", "FNF:0", "FNH:0", "DA:1,0", "DA:2,0", "LF:2", "LH:0", "end_of_record", ""].join("\n"),
  );
  // A crate is measured by its src/ folder: its tests are not counted as its lines.
  assert.deepEqual(byCrate(merged), { "hive-core": { found: 5, hit: 4 }, "hive-node": { found: 2, hit: 0 } });
});

test("the floors are read from their file, which is refused where a line is not understood", () => {
  assert.deepEqual(parseFloors("# The floors\ndefault = 80\nsmallest = 250\n\n[floor]\nhive-node = 55 # service code\nhive-core=95\n"), { default: 80, smallest: 250, crates: { "hive-node": 55, "hive-core": 95 } });
  assert.throws(() => parseFloors("smallest = 10\n[floor]\nhive-core = 90\n"), /names no default floor/);
  assert.throws(() => parseFloors("default = 80\n"), /names no `smallest`/);
  assert.throws(() => parseFloors("default = 80\ndefault = 70\n"), /line 2: default is set twice/);
  assert.throws(() => parseFloors("smallest = 5\nsmallest = 6\n"), /line 2: smallest is set twice/);
  assert.throws(() => parseFloors("default = 101\n"), /line 1: a floor is between 0 and 100/);
  // Under [floor] a name is that of a crate, whatever it is, and its value a floor in per cent.
  assert.throws(() => parseFloors("default = 80\nsmallest = 10\n[floor]\nsmallest = 250\n"), /line 4: a floor is between 0 and 100/);
  assert.throws(() => parseFloors("default = 80\nhive-core = 90\n"), /line 2: hive-core stands outside of \[floor\]/);
  assert.throws(() => parseFloors("default = 80\n[floor]\nhive-core = 90\nhive-core = 91\n"), /line 4: hive-core is set twice/);
  for (const bad of ["default = \"80\"", "default = 80.5", "[floors]", "default: 80", "default = -1"]) assert.throws(() => parseFloors(`${bad}\n`), /line 1: a line is/, bad);
  // The floor file of this repository reads.
  assert.ok(parseFloors(fs.readFileSync(path.join(root, "coverage.toml"), "utf8")).default >= 0);
});

test("a measured crate is held to its floor, and a crate with too few lines to measure is not judged", () => {
  const floors = { default: 80, smallest: 4, crates: { "hive-node": 50 } };
  // `hive` is the skeleton of a program: an empty `main`, which no test runs.
  const crates = { hive: { found: 3, hit: 0 }, "hive-core": { found: 10, hit: 8 }, "hive-node": { found: 4, hit: 1 }, "hive-store": { found: 1000, hit: 799 } };
  const all = hold(crates, floors, "all");
  assert.deepEqual(all.rows.map((r) => [r.name, r.percent, r.floor, r.judged, r.under]), [["hive", 0, 80, false, false], ["hive-core", 80, 80, true, false], ["hive-node", 25, 50, true, true], ["hive-store", 79.9, 80, true, true]]);
  assert.deepEqual(all.under.map((r) => r.name), ["hive-node", "hive-store"]);
  // Only the crates whose tests ran in full are judged. The others have a part of their numbers.
  assert.deepEqual(hold(crates, floors, ["hive-core"]).rows.map((r) => r.name), ["hive-core"]);
  assert.deepEqual(hold({}, floors, ["hive-cli"]).rows, [{ name: "hive-cli", found: 0, hit: 0, percent: null, floor: 80, judged: false, under: false }]);
  // Where the floor file asks for no smallest size, every crate with a line is judged.
  assert.deepEqual(hold({ hive: { found: 1, hit: 0 } }, { default: 80, smallest: 0, crates: {} }, "all").under.map((r) => r.name), ["hive"]);
});

test("the merge fails where a crate is under its floor, where a part is missing and where the parts disagree", (t) => {
  const dir = scratch(t);
  const part = (name, report, crates) => (write(dir, `parts/${name}/lcov.info`, report), write(dir, `parts/${name}/crates.txt`, `${crates}\n`));
  const covered = (hits) => ["SF:crates/hive-core/src/lib.rs", ...hits.map((h, i) => `DA:${i + 1},${h}`), "end_of_record", ""].join("\n");
  write(dir, "coverage.toml", "default = 60\nsmallest = 4\n");
  const run = (...argv) => spawnSync(process.execPath, [path.join(here, "coverage.mjs"), ...argv], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_STEP_SUMMARY: "" } });
  part("linux-1", covered([1, 0, 0, 0]), "hive-core");
  part("windows-1", covered([0, 1, 0, 0]), "hive-core");
  const under = run("merge", "parts", "--expect", "2");
  assert.equal(under.status, 1, under.stdout + under.stderr);
  assert.match(under.stdout, /^Line coverage, merged from 2 parts\. One crate is under the floor: hive-core at 50\.0 %, floor 60 %\.\n/);
  assert.match(under.stdout, /\| `hive-core` \| 4 \| 2 \| \*\*50\.0 %\*\* \| 60 % \|/);
  // The same crate is not judged where the floor file asks for more lines than the crate has.
  write(dir, "small.toml", "default = 60\nsmallest = 5\n");
  const small = run("merge", "parts", "--expect", "2", "--floors", "small.toml");
  assert.equal(small.status, 0, small.stdout + small.stderr);
  assert.match(small.stdout, /^Line coverage, merged from 2 parts\. No measured crate has enough lines to be judged\.\n/);
  assert.match(small.stdout, /\| `hive-core` \| 4 \| 2 \| 50\.0 % \| not judged \|\n\nA crate with fewer than 5 lines to measure is not judged: coverage\.toml\.\n/);
  part("macos-1", covered([0, 0, 1, 0]), "hive-core");
  const fine = run("merge", "parts", "--expect", "3", "--out", "merged/lcov.info");
  assert.equal(fine.status, 0, fine.stdout + fine.stderr);
  assert.match(fine.stdout, /Every judged crate is at or above its floor\./);
  assert.ok(!fine.stdout.includes("not judged"), fine.stdout);
  assert.match(fs.readFileSync(path.join(dir, "merged", "lcov.info"), "utf8"), /^SF:crates\/hive-core\/src\/lib\.rs\n.*DA:1,1\nDA:2,1\nDA:3,1\nDA:4,0\nLF:4\nLH:3\n/s);
  const missing = run("merge", "parts", "--expect", "8");
  assert.equal(missing.status, 2);
  assert.match(missing.stderr, /^8 parts were expected and 3 are there: linux-1, macos-1, windows-1\. A test job did not send its report\.\n/);
  part("macos-1", covered([0, 0, 1, 0]), "all");
  const split = run("merge", "parts", "--expect", "3");
  assert.equal(split.status, 2);
  assert.match(split.stderr, /^The parts do not agree on the crates they measured/);
  assert.equal(run("merge", "nowhere", "--expect", "1").status, 2);
  assert.equal(run("nonsense").status, 2);
});

test("one report is rewritten for the folder it was measured in", (t) => {
  const dir = scratch(t);
  const at = fs.realpathSync(dir);
  write(dir, "in.info", [`SF:${path.join(at, "crates", "hive-core", "src", "lib.rs")}`, "DA:1,1", "end_of_record", `SF:${path.join(os.tmpdir(), "elsewhere.rs")}`, "DA:1,1", "end_of_record", ""].join("\n"));
  const r = spawnSync(process.execPath, [path.join(here, "coverage.mjs"), "relative", "in.info", "out.info"], { cwd: at, encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout, "1 file of the repository in out.info.\n");
  assert.match(fs.readFileSync(path.join(dir, "out.info"), "utf8"), /^SF:crates\/hive-core\/src\/lib\.rs\n/);
});

// ---- the rules that the scope and the coverage rest on

// Every Cargo.toml under crates/ with the name of its package, as cargo describes a workspace.
function manifestsUnder(top) {
  const packages = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory() && e.name !== "target") walk(path.join(dir, e.name));
      else if (e.name === "Cargo.toml") {
        const lines = fs.readFileSync(path.join(dir, e.name), "utf8").split(/\r?\n/);
        const from = lines.findIndex((l) => l.trim() === "[package]");
        const to = lines.findIndex((l, i) => i > from && /^\s*\[/.test(l));
        const name = from < 0 ? null : lines.slice(from + 1, to < 0 ? undefined : to).map((l) => l.match(/^name\s*=\s*"([^"]+)"/)).find(Boolean);
        if (name) packages.push({ name: name[1], manifest_path: path.join(dir, e.name) });
      }
    }
  };
  walk(path.join(top, "crates"));
  return { workspace_root: top, packages };
}

test("a crate's folder bears the name of its package, because coverage tells crates apart by folder", () => {
  const top = path.resolve(os.tmpdir(), "workspace");
  const meta = (...pairs) => ({ workspace_root: top, packages: pairs.map(([folder, name]) => ({ name, manifest_path: path.join(top, ...folder.split("/"), "Cargo.toml") })) });
  assert.deepEqual(misplaced(meta(["crates/hive-core", "hive-core"], ["crates/hive", "hive"], ["tools/helper", "helper"])), [], "a package outside crates/ is not held to it");
  assert.deepEqual(misplaced(meta(["crates/core", "hive-core"])), ["The package hive-core lives in crates/core. A crate's folder bears the name of its package, crates/hive-core, because the coverage check tells crates apart by their folder."]);
  assert.equal(misplaced(meta(["crates/hive/inner", "inner"])).length, 1, "a crate one folder deeper is not crates/<name>");
  // The workspace of this repository keeps to it.
  const here = manifestsUnder(root);
  assert.ok(here.packages.length > 0);
  assert.deepEqual(misplaced(here), []);
});

test("crates.mjs refuses a workspace of cargo where a crate lives in a folder of another name", (t) => {
  const dir = scratch(t);
  if (spawnSync("cargo", ["--version"], { cwd: dir, encoding: "utf8" }).status !== 0) return t.skip("cargo is not installed on this machine");
  const workspace = (...folders) => write(dir, "Cargo.toml", `[workspace]\nresolver = "2"\nmembers = [${folders.map((f) => `"crates/${f}"`).join(", ")}]\n`);
  const crate = (folder, name) => {
    write(dir, `crates/${folder}/Cargo.toml`, `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n`);
    write(dir, `crates/${folder}/src/lib.rs`, "");
  };
  const run = () => spawnSync(process.execPath, [path.join(here, "crates.mjs"), "alpha"], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_OUTPUT: "" } });
  crate("alpha", "alpha");
  crate("beta-crate", "beta");
  workspace("alpha", "beta-crate");
  const wrong = run();
  assert.equal(wrong.status, 1, wrong.stdout + wrong.stderr);
  assert.match(wrong.stderr, /^The package beta lives in crates\/beta-crate\. A crate's folder bears the name of its package, crates\/beta,/);
  fs.rmSync(path.join(dir, "crates", "beta-crate"), { recursive: true, force: true });
  crate("beta", "beta");
  workspace("alpha", "beta");
  const right = run();
  assert.equal(right.status, 0, right.stdout + right.stderr);
  assert.match(right.stdout, /^-p alpha\n/);
});

// What a source file under crates/ includes when it is built: each macro with the path it reads,
// or with null where the path cannot be read from the source.
function includedBy(file, text, crateDir) {
  const out = [];
  for (const m of text.matchAll(/\binclude(?:_str|_bytes)?!\s*[([{]/g)) {
    // The arguments up to the closing bracket, with the string literals among them.
    let depth = 1;
    let i = m.index + m[0].length;
    const literals = [];
    while (i < text.length && depth > 0) {
      const raw = text.slice(i, i + 40).match(/^r(#*)"/);
      if (raw && !/\w/.test(text[i - 1])) {
        const close = text.indexOf(`"${raw[1]}`, i + raw[0].length);
        literals.push(text.slice(i + raw[0].length, close));
        i = close + 1 + raw[1].length;
        continue;
      }
      if (text[i] === '"') {
        let s = "";
        let j = i + 1;
        while (j < text.length && text[j] !== '"') {
          if (text[j] === "\\") (s += text[j + 1]), (j += 2);
          else s += text[j++];
        }
        literals.push(s);
        i = j + 1;
        continue;
      }
      if ("([{".includes(text[i])) depth++;
      else if (")]}".includes(text[i])) depth--;
      i++;
    }
    const args = text.slice(m.index + m[0].length, i - 1).trim();
    let read = null;
    if (/\bOUT_DIR\b/.test(args)) read = path.join(crateDir, "target"); // written by the build, into its own folder
    else if (/\bCARGO_MANIFEST_DIR\b/.test(args)) read = path.resolve(crateDir, "./" + literals.filter((l) => l !== "CARGO_MANIFEST_DIR").join(""));
    else if (literals.length === 1 && /^r?#*"/.test(args)) read = path.resolve(path.dirname(file), literals[0]);
    out.push({ macro: text.slice(m.index, i).replace(/\s+/g, " "), read });
  }
  return out;
}

// What a source file under crates/ takes as the file of a module: each `#[path = "..."]`, also one
// inside `cfg_attr`, with the file it names from the folder of the source file, or with null where
// the path is no string that can be read. Inside an inline module the compiler starts deeper than
// that folder, so a path that leaves crates/ from the folder leaves it from there as well, or names
// a folder under crates/ that the test counts as outside.
function pathAttributesOf(file, text) {
  const out = [];
  for (const m of text.matchAll(/#!?\[/g)) {
    // The attribute up to its closing bracket, past the strings in it.
    let depth = 1;
    let i = m.index + m[0].length;
    while (i < text.length && depth > 0) {
      if (text[i] === '"') {
        i++;
        while (i < text.length && text[i] !== '"') i += text[i] === "\\" ? 2 : 1;
      } else if (text[i] === "[") depth++;
      else if (text[i] === "]") depth--;
      i++;
    }
    const attr = text.slice(m.index, i);
    const inner = attr.replace(/^#!?\[\s*/, "");
    if (!/^(?:path\s*=|cfg_attr\s*\()/.test(inner)) continue;
    for (const p of inner.matchAll(/\bpath\s*=\s*/g)) {
      const rest = inner.slice(p.index + p[0].length);
      const raw = rest.match(/^r(#*)"([\s\S]*?)"\1/);
      const plain = rest.match(/^"((?:[^"\\]|\\.)*)"/);
      const value = raw ? raw[2] : plain ? plain[1].replace(/\\(.)/g, "$1") : null;
      out.push({ what: attr.replace(/\s+/g, " "), read: value === null ? null : path.resolve(path.dirname(file), value) });
    }
  }
  return out;
}

// The includes and the module paths under a folder of crates that read outside it, or whose path
// cannot be read.
function includesOutside(cratesDir) {
  const found = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const at = path.join(dir, e.name);
      if (e.isDirectory() && e.name !== "target") walk(at);
      else if (e.name.endsWith(".rs")) {
        const crateDir = path.join(cratesDir, path.relative(cratesDir, at).split(path.sep)[0]);
        const text = fs.readFileSync(at, "utf8");
        for (const inc of [...includedBy(at, text, crateDir).map((x) => ({ what: x.macro, read: x.read })), ...pathAttributesOf(at, text)]) {
          const rel = inc.read === null ? null : path.relative(cratesDir, inc.read);
          if (rel === null || rel === "" || rel.startsWith("..") || path.isAbsolute(rel)) found.push(`${path.relative(cratesDir, at).split(path.sep).join("/")}: ${inc.what}`);
        }
      }
    }
  };
  walk(cratesDir);
  return found;
}

// The keys of the manifests under a folder of crates that name a file outside the crate: `path`,
// `build`, `readme` and `license-file`. A dependency's `path` names another crate, and that may lie
// anywhere under the folder of crates. A `readme` or `license-file` taken from the workspace is a
// file of the root, outside every crate.
function manifestsOutside(cratesDir) {
  const found = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const at = path.join(dir, e.name);
      if (e.isDirectory() && e.name !== "target") walk(at);
      else if (e.name === "Cargo.toml") {
        const name = path.relative(cratesDir, at).split(path.sep).join("/");
        let table = "";
        for (const raw of fs.readFileSync(at, "utf8").split(/\r?\n/)) {
          if (/^\s*#/.test(raw)) continue;
          const header = raw.match(/^\s*\[\[?\s*([^\]]+?)\s*\]\]?\s*(?:#.*)?$/);
          if (header) {
            table = header[1];
            continue;
          }
          for (const m of raw.matchAll(/^\s*(readme|license-file)\s*(?:\.\s*workspace\s*=\s*true|=\s*\{\s*workspace\s*=\s*true\s*\})/g)) found.push(`${name}: ${m[1]} is taken from the workspace`);
          for (const m of raw.matchAll(/(?:^|[{,\s.])(path|build|readme|license-file)\s*=\s*(?:"((?:[^"\\]|\\.)*)"|'([^']*)')/g)) {
            const target = path.resolve(dir, m[2] ?? m[3]);
            const dependency = m[1] === "path" && /dependencies/.test(`${table} ${raw.split("=")[0]}`);
            const rel = path.relative(dependency ? cratesDir : dir, target);
            if (rel === "" || rel.startsWith("..") || path.isAbsolute(rel)) found.push(`${name}: ${raw.trim()}`);
          }
        }
      }
    }
  };
  walk(cratesDir);
  return found;
}

test("no crate reads a file outside crates/ when it is built, which the light paths of the scope rest on", (t) => {
  // The rule on a scratch tree: what may be included and what may not.
  const dir = scratch(t);
  const crates = path.join(dir, "crates");
  const source = (text) => {
    fs.rmSync(crates, { recursive: true, force: true });
    write(dir, "crates/hive-core/src/lib.rs", text);
    return includesOutside(crates);
  };
  for (const fine of [
    'const A: &str = include_str!("../README.md");',
    'const A: &[u8] = include_bytes!("data/table.bin");',
    'const A: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixture.json"));',
    'include!(concat!(env!("OUT_DIR"), "/generated.rs"));',
    'const A: &str = include_str! { "../../hive-store/README.md" };',
  ]) assert.deepEqual(source(fine), [], fine);
  for (const outside of [
    'const A: &str = include_str!("../../../docs/plan.md");',
    'const A: &str = include_str!(r"../../../plan/owners.toml");',
    'const A: &str = include_str!(r#"../../../README.md"#);',
    'const A: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/a.md"));',
    'include!("../../../tools/ci/gen.rs");',
    "const A: &str = include_str!(SOME_PATH);",
    // A module whose file lies outside crates/.
    '#[path = "../../../docs/probe.rs"]\nmod probe;',
    '#[path=r"../../../plan/probe.rs"] mod probe;',
    '#[cfg_attr(unix, path = "../../../docs/unix.rs")]\nmod sys;',
    'mod outer {\n    #[path = "../../../../docs/x.rs"]\n    mod x;\n}',
    "#[path = SOME_PATH] mod probe;",
  ]) assert.equal(source(outside).length, 1, outside);
  for (const fine of ['#[path = "sys/unix.rs"]\nmod sys;', '#[path = "../../hive-store/src/shared.rs"] mod shared;', '#[cfg_attr(windows, path = "windows.rs")] mod sys;', '#[derive(Debug)]\n#[serde(rename = "path")]\nstruct A;', '#[doc = "path = ../../../docs"]\nstruct B;']) assert.deepEqual(source(fine), [], fine);
  // And on the crates of this repository.
  assert.deepEqual(includesOutside(path.join(root, "crates")), [], "a crate reads a file outside crates/ when it is built: the scope would leave its tests out for a change to that file");
});

test("no crate's manifest names a file outside its crate, and a crate it depends on lies under crates/", (t) => {
  const dir = scratch(t);
  const crates = path.join(dir, "crates");
  const manifest = (text) => {
    fs.rmSync(crates, { recursive: true, force: true });
    write(dir, "crates/hive-core/Cargo.toml", `[package]\nname = "hive-core"\nversion.workspace = true\n${text}\n`);
    return manifestsOutside(crates);
  };
  for (const fine of [
    "",
    'build = "build.rs"',
    "build = false",
    'readme = "README.md"',
    "readme = false",
    "license-file = 'LICENSE'",
    '[lib]\npath = "src/lib.rs"',
    '[[bin]]\nname = "x"\npath = "src/bin/x.rs"',
    '[dependencies]\nhive-store = { path = "../hive-store" }',
    '[dev-dependencies]\nhive-testkit = { path = "../hive-testkit", version = "0.0.0" }',
    '[dependencies.hive-store]\npath = "../hive-store"',
    "[dependencies]\nserde.workspace = true",
  ]) assert.deepEqual(manifest(fine), [], fine);
  for (const outside of [
    'build = "../../tools/build.rs"',
    'readme = "../../README.md"',
    'license-file = "../../LICENSE"',
    "readme.workspace = true",
    "license-file = { workspace = true }",
    '[lib]\npath = "../../docs/lib.rs"',
    '[[test]]\nname = "t"\npath = "../hive-store/tests/t.rs"',
    '[dependencies]\nhelper = { path = "../../tools/helper" }',
    "[target.'cfg(unix)'.dependencies]\nhelper = { path = '../../plan/helper' }",
  ]) assert.equal(manifest(outside).length, 1, outside);
  // And on the crates of this repository.
  assert.deepEqual(manifestsOutside(path.join(root, "crates")), [], "a manifest names a file outside its crate: the scope would leave its tests out for a change to that file");
});

test("the patterns that the spelling check passes over are literal strings, and the one for a commit matches a commit", () => {
  const text = fs.readFileSync(path.join(root, ".config", "typos.toml"), "utf8");
  const list = text.match(/^extend-ignore-re = \[\r?\n([\s\S]*?)^\]/m);
  assert.ok(list, "the list of patterns is there");
  const entries = list[1].split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
  assert.ok(entries.length > 0);
  // In a basic string, in double quotes, TOML reads \b as a backspace, and the pattern never matches.
  for (const e of entries) assert.match(e, /^'[^']*',?$/, `${e} is a literal string`);
  const patterns = entries.map((e) => new RegExp(e.replace(/^'|',?$/g, "")));
  const commit = patterns.find((p) => p.test("0123456789abcdef0123456789abcdef01234567"));
  assert.ok(commit, "a pattern matches a commit of git in full");
  assert.ok(commit.test("at eba524e60123456789abcdef0123456789abcdef. Then"), "a commit inside a line of text");
  assert.equal(commit.test("0123456789abcdef0123456789abcdef012345678"), false, "41 digits are no commit");
  assert.equal(commit.test("0123456789abcdef0123456789abcdef0123456"), false, "39 digits are no commit");
});

// ---- the gate

const TICKETS = { B01: { number: 1 }, B02: { number: 2 }, B03: { number: 3 } };
const ticket = (over = {}) => ({ state: "open", labels: [{ name: "block" }], body: "", ...over });
const change = (inTheNameOf, ...labels) => ticket({ user: { login: "a-writer", type: PERSON }, labels: ["contract-change", ...labels].map((name) => ({ name })), body: `### Asked for by\n\nB02\n\n### Made in the name of\n\n${inTheNameOf}\n\n### What changes\n\nThe ownership map\n` });

test("the block and the ticket are read from one line each of the pull request", () => {
  assert.deepEqual(namesOf("## What changed\n\nText.\n\nBlock: B02\nTicket: #2\n"), { block: "B02", ticket: 2, problems: [] });
  assert.deepEqual(namesOf("Block:B03  \r\nTicket:   #71\r\n"), { block: "B03", ticket: 71, problems: [] });
  assert.deepEqual(namesOf(null).problems, ["The pull request has no line `Block:`. It needs one, as `Block: B02`.", "The pull request has no line `Ticket:`. It needs one, as `Ticket: #2`."]);
  assert.deepEqual(namesOf("Block: B02\nBlock: B03\nTicket: #2\n").problems, ["The pull request has 2 lines `Block:`. It needs one, as `Block: B02`."]);
  // The template as it stands, not filled in: B00 is read and is no block of the plan, and the ticket has no number.
  const blank = namesOf("Block: B00\nTicket: #\n");
  assert.equal(blank.block, "B00");
  assert.deepEqual(blank.problems, ["The line `Ticket: #` is not read. It is written as `Ticket: #2`."]);
  assert.deepEqual(ticketFits("B00", 2, ticket(), TICKETS), ["B00 is no block of the plan."]);
  for (const bad of ["Block: b02", "Block: B2", "Block: B02 and B03", "Block: `B02`", "  Block: B02", "> Block: B02"]) assert.equal(namesOf(`${bad}\nTicket: #2\n`).block, null, bad);
  for (const bad of ["Ticket: 2", "Ticket: #2a", "Ticket: roomler/other#2", "Ticket: https://example.invalid/2"]) assert.equal(namesOf(`Block: B02\n${bad}\n`).ticket, null, bad);
});

test("a ticket has a number from 1 on, and a line that names none is a problem and never an empty answer", () => {
  // `#0` once read as the number 0, which the gate took for no ticket to check.
  for (const bad of ["Ticket: #0", "Ticket: #00", "Ticket: #000", "Ticket: #007", "Ticket: #-1", "Ticket: #1234567890"]) {
    assert.deepEqual(namesOf(`Block: B02\n${bad}\n`), { block: "B02", ticket: null, problems: [`The line \`${bad}\` is not read. It is written as \`Ticket: #2\`.`] }, bad);
  }
  assert.deepEqual(namesOf("Block: B02\nTicket: #123456789\n"), { block: "B02", ticket: 123456789, problems: [] });
  // There is no problem exactly where both were read, so the gate asks for the ticket whenever there is none.
  for (const body of ["Block: B02\nTicket: #2\n", "Block: B02\nTicket: #0\n", "Block: B02\n", "Ticket: #2\n", "Block: B00\nTicket: #\n", "", null]) {
    const read = namesOf(body);
    assert.equal(read.problems.length === 0, read.block !== null && read.ticket !== null, String(body));
  }
  // And what holds the ticket against the block takes no number that a ticket cannot have.
  for (const none of [0, -1, 1.5, "2", null, undefined, NaN]) assert.deepEqual(ticketFits("B02", none, ticket(), TICKETS), [`\`#${none}\` is no number of a ticket.`], String(none));
});

test("the ticket stands behind a change of the block: its own open ticket, or an open contract change in its name that the person approved", () => {
  assert.deepEqual(ticketFits("B02", 2, ticket(), TICKETS), [], "the block's own ticket needs no label");
  assert.deepEqual(ticketFits("B01", 71, change("B01", APPROVED), TICKETS, "write"), []);
  // A contract change that the person has not approved: anybody can open one with the form.
  const unapproved = ticketFits("B01", 71, change("B01"), TICKETS, "write");
  assert.equal(unapproved.length, 1);
  assert.match(unapproved[0], /^The contract change #71 does not carry the label `approved`, so the person has not approved it\. The person puts that label on the ticket\. The check does not start by itself when a ticket changes, so it is run again after that/);
  assert.deepEqual(ticketFits("B03", 71, ticket({ labels: [{ name: APPROVED }], body: change("B03").body }), TICKETS, "write"), ["#71 is not the ticket of B03, which is #3, and it is no contract-change ticket."], "the label alone makes no contract change");
  assert.match(ticketFits("B02", 2, ticket({ state: "closed" }), TICKETS)[0], /^Ticket #2 is closed\./);
  assert.match(ticketFits("B01", 71, { ...change("B01", APPROVED), state: "closed" }, TICKETS, "write")[0], /^Ticket #71 is closed\./);
  assert.deepEqual(ticketFits("B02", 3, ticket(), TICKETS), ["#3 is not the ticket of B02, which is #2, and it is no contract-change ticket."]);
  assert.deepEqual(ticketFits("B03", 71, change("B01", APPROVED), TICKETS, "write"), ["The contract change #71 is made in the name of B01, and the pull request names B03."]);
  assert.deepEqual(ticketFits("B03", 71, ticket({ labels: ["contract-change", APPROVED], body: "No headings at all." }), TICKETS, "write"), ["The contract change #71 is made in the name of no block that can be read, and the pull request names B03."]);
  // The name of the block stands on a line of its own under the heading. A longer line is another answer.
  assert.equal(ticketFits("B01", 71, change("B01 or B03", APPROVED), TICKETS, "write").length, 1);
  assert.deepEqual(ticketFits("B02", 9, null, TICKETS), ["Ticket #9 does not exist in this repository."]);
  assert.deepEqual(ticketFits("B02", 72, ticket({ pull_request: {} }), TICKETS), ["#72 is a pull request. The `Ticket:` line names a ticket."]);
});

test("the label of the approval is that word alone, and a label that only contains it approves nothing", () => {
  for (const near of ["not-approved", "approved-later", "unapproved", "approved ", "Approved?"]) {
    const labelled = ticket({ ...change("B01"), labels: ["contract-change", near].map((name) => ({ name })) });
    assert.match(ticketFits("B01", 71, labelled, TICKETS, "write")[0] ?? "", /does not carry the label `approved`/, near);
  }
});

test("a contract change stands behind a change only where its author may write to the repository", () => {
  assert.deepEqual(WRITERS, ["admin", "write"]);
  for (const permission of WRITERS) assert.deepEqual(ticketFits("B01", 71, change("B01", APPROVED), TICKETS, permission), [], permission);
  // The forge reports `triage` as `read`, and a 404 for the author is no permission. Not asked is no permission either.
  for (const permission of ["read", "none", null, undefined, "maintain", "triage"]) {
    const refused = ticketFits("B01", 71, change("B01", APPROVED), TICKETS, permission);
    assert.deepEqual(refused, ["The contract change #71 was written by a-writer, who may not write to this repository. A contract change stands behind a change only where its author may write, because the text of a ticket can read otherwise than it shows, and can be changed after the label. Such a proposal gets in when someone who may write files it again as a ticket of their own."], String(permission));
  }
  assert.match(ticketFits("B01", 71, { ...change("B01", APPROVED), user: null }, TICKETS, "none")[0], /^The contract change #71 was written by an author who cannot be read, who may not write/);
  // The author is asked for where the answer turns on it: a contract-change ticket, and nothing else.
  assert.equal(authorToAsk(change("B01")), "a-writer");
  for (const none of [ticket({ user: { login: "a-writer" } }), { ...change("B01"), pull_request: {} }, { ...change("B01"), user: null }, null, MOVED]) assert.equal(authorToAsk(none), null);
  // The block's own ticket does not turn on its author.
  assert.deepEqual(ticketFits("B02", 2, ticket({ user: { login: "a-stranger" } }), TICKETS, "none"), []);
});

test("a contract change of a bot does not count, whatever the forge answers for the bot", () => {
  assert.equal(PERSON, "User");
  // A bot can pass on a text that someone else wrote. An author whose kind the forge does not say is no person either.
  for (const user of [{ login: "an-app[bot]", type: "Bot" }, { login: "a-team", type: "Organization" }, { login: "a-writer" }, { login: "a-writer", type: "user" }]) {
    const written = { ...change("B01", APPROVED), user };
    for (const permission of ["admin", "write", "none", null]) {
      assert.deepEqual(ticketFits("B01", 71, written, TICKETS, permission), [`The contract change #71 was written by ${user.login}, which is not the account of a person. A contract change stands behind a change only where a person who may write wrote it, because a bot can pass on a text of someone else. Such a proposal gets in when someone who may write files it again as a ticket of their own.`], `${user.type} ${permission}`);
    }
    assert.equal(authorToAsk(written), null, "and its permission is not asked for");
  }
});

test("a contract change names its block under one heading, hidden or not", () => {
  // What the person sees rendered names B05, and the hidden heading names B01.
  const hidden = `<!--\n### Made in the name of\n\nB01\n-->\n${change("B05").body}`;
  const approved = { ...change("B05", APPROVED), body: hidden };
  const refused = "The contract change #71 has 2 headings `### Made in the name of`. A contract change names its block once, as the form writes it.";
  for (const block of ["B01", "B05"]) assert.deepEqual(ticketFits(block, 71, approved, { ...TICKETS, B05: { number: 5 } }, "write"), [refused], block);
  for (const second of ["## Made in the name of", "###Made in the name of", "  ### made in the name of B01"]) {
    assert.equal(ticketFits("B05", 71, { ...approved, body: `${change("B05").body}\n${second}\n\nB01\n` }, { ...TICKETS, B05: { number: 5 } }, "write").length, 1, second);
  }
});

test("a ticket that has moved to another repository is no ticket of this one", () => {
  assert.equal(MOVED, "moved");
  assert.deepEqual(ticketFits("B01", 600, MOVED, TICKETS, "write"), ["Ticket #600 has moved to another repository, so it is no ticket of this one. A change stands on a ticket of this repository."]);
});

test("no form of the repository puts the label of the approval on a ticket", () => {
  assert.equal(APPROVED, "approved");
  const forms = path.join(root, ".github", "ISSUE_TEMPLATE");
  for (const name of fs.readdirSync(forms).filter((n) => /\.ya?ml$/.test(n))) {
    const text = fs.readFileSync(path.join(forms, name), "utf8");
    const inline = [...text.matchAll(/^labels:[ \t]*\[(.*)\]/gm)].flatMap((m) => m[1].split(","));
    const listed = [...text.matchAll(/^labels:[ \t]*\r?\n((?:[ \t]+-.*\r?\n?)+)/gm)].flatMap((m) => m[1].split(/\r?\n/));
    const labels = [...inline, ...listed].map((l) => l.replace(/^[\s-]*["']?|["']?\s*$/g, "")).filter(Boolean);
    assert.ok(!labels.includes(APPROVED), `${name} adds the label ${APPROVED}`);
  }
});

test("the gate answers only for a pull request whose branch is in this repository", () => {
  const pr = (head, base = { id: 1, full_name: "o/r" }) => ({ number: 7, head: { sha: "h", repo: head }, base: { ref: "main", repo: base } });
  assert.equal(fromHere(pr({ id: 1, full_name: "o/r" })), null);
  assert.equal(fromHere(pr({ id: 2, full_name: "stranger/r" })), "Pull request #7 comes from a branch of another repository. The check answers only for a change whose branch is in this repository, where only someone who may write can push. Such a change gets in when someone who may write pushes its commits to a branch of this repository and opens the pull request from there.");
  assert.match(fromHere(pr(null)), /^The branch of pull request #7 lies in a repository that is gone\. .* Such a change gets in when someone who may write pushes its commits to a branch of this repository/);
});

test("a run names its pull request: by the event, and in the merge queue by the branch of the queue", () => {
  assert.deepEqual(runOf("pull_request_target", { pull_request: { number: 7, head: { sha: "h" }, base: { ref: "main", sha: "old" } } }), { number: 7, head: "h", eventBase: null });
  assert.deepEqual(runOf("merge_group", { merge_group: { head_ref: "refs/heads/gh-readonly-queue/main/pr-72-0123abc", head_sha: "h", base_sha: "b" } }), { number: 72, head: "h", eventBase: "b" });
  // The base comes from the commit itself, so a run in the queue needs none from the event.
  assert.deepEqual(runOf("merge_group", { merge_group: { head_ref: "refs/heads/gh-readonly-queue/main/pr-72-0123abc", head_sha: "h" } }), { number: 72, head: "h", eventBase: null });
  assert.deepEqual(runOf("merge_group", { merge_group: { head_ref: "refs/heads/gh-readonly-queue/release/1.x/pr-5-ffff", head_sha: "h", base_sha: "b" } }).number, 5);
  assert.equal(runOf("merge_group", { merge_group: { head_ref: "refs/heads/some-branch", head_sha: "h", base_sha: "b" } }), null);
  assert.equal(runOf("push", {}), null);
  assert.equal(runOf("pull_request_target", {}), null);
});

// The gate from end to end, without the forge: a copy of this repository stands in for the checkout
// of the main branch, a bare repository for the remote, and a server on this machine for the
// tracker. `propose` makes a pull request of a commit and returns what the gate says to it, and
// `enqueue` does the same for a commit that the merge queue builds.
async function forge(t) {
  const dir = scratch(t);
  const trusted = path.join(dir, "trusted");
  execFileSync("git", ["clone", "--quiet", "--no-hardlinks", pathToFileURL(root).href, trusted], { stdio: ["ignore", "pipe", "pipe"] });
  const git = gitIn(trusted);
  // The scripts under test are those of the working tree, committed or not.
  for (const folder of ["plan", "tools/ci"]) fs.cpSync(path.join(root, folder), path.join(trusted, folder), { recursive: true });
  git("checkout", "--quiet", "-B", "main");
  git("add", "-A");
  git("commit", "--quiet", "--allow-empty", "-m", "the main branch");
  const remote = path.join(dir, "srv", "o", "r.git");
  fs.mkdirSync(path.dirname(remote), { recursive: true });
  execFileSync("git", ["clone", "--quiet", "--bare", "--no-hardlinks", pathToFileURL(trusted).href, remote], { stdio: ["ignore", "pipe", "pipe"] });
  const remoteUrl = pathToFileURL(remote).href;
  const tickets = JSON.parse(fs.readFileSync(path.join(trusted, "plan", "tickets.json"), "utf8")).tickets;
  const pulls = new Map();
  // Tickets beyond those of the blocks, as contract changes, by number.
  const issues = new Map();
  // What the forge answers for the permission of a person, by login. A login it does not know is a 404.
  const permissions = new Map([["a-writer", "write"]]);
  // Routes that the forge answers with a redirection to a ticket of another repository.
  const moved = new Set();
  const elsewhere = { number: 1, state: "open", user: { login: "a-writer", type: PERSON }, labels: ["contract-change", APPROVED].map((name) => ({ name })), body: "### Made in the name of\n\nB01\n" };
  const asked = [];
  const server = http.createServer((req, res) => {
    asked.push(`${req.headers.authorization} ${req.url}`);
    if (moved.has(req.url)) return res.writeHead(301, { location: "/repositories/9/issues/1" }).end();
    if (req.url === "/repositories/9/issues/1") return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(elsewhere));
    const pull = req.url.match(/^\/repos\/o\/r\/pulls\/(\d+)$/);
    const issue = req.url.match(/^\/repos\/o\/r\/issues\/(\d+)$/);
    const person = req.url.match(/^\/repos\/o\/r\/collaborators\/([^/]+)\/permission$/);
    const number = issue ? Number(issue[1]) : null;
    const permission = person ? permissions.get(decodeURIComponent(person[1])) : undefined;
    const answer = pull ? pulls.get(Number(pull[1])) : issue ? (issues.get(number) ?? (Object.values(tickets).some((x) => x.number === number) ? ticket() : null)) : permission ? { permission, role_name: permission, user: { login: person[1] } } : null;
    res.writeHead(answer ? 200 : 404, { "content-type": "application/json" }).end(JSON.stringify(answer || { message: "Not Found" }));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => server.close());
  let next = 7;
  let runs = 0;
  // The main branch of the remote follows that of the checkout, as it does after a merge.
  const land = () => git("push", "--quiet", "--force", remoteUrl, "main:main");
  const gate = (event, payload) => {
    const eventPath = path.join(dir, `event-${++runs}.json`);
    fs.writeFileSync(eventPath, JSON.stringify(payload));
    return new Promise((done) => {
      const env = { ...process.env, GITHUB_EVENT_NAME: event, GITHUB_EVENT_PATH: eventPath, GITHUB_REPOSITORY: "o/r", GITHUB_TOKEN: "t0ken", GITHUB_API_URL: `http://127.0.0.1:${server.address().port}`, GITHUB_SERVER_URL: pathToFileURL(path.join(dir, "srv")).href, GITHUB_STEP_SUMMARY: "" };
      const child = spawn(process.execPath, [path.join(trusted, "tools", "ci", "gate.mjs")], { env });
      let out = "";
      child.stdout.on("data", (d) => (out += d));
      child.stderr.on("data", (d) => (out += d));
      child.on("close", (status) => done({ status, out }));
    });
  };
  // A pull request of a commit, from a branch of this repository. `over` changes what the tracker
  // answers for it, as the repository of its branch.
  const open = (head, body, over = {}) => {
    const number = next++;
    git("push", "--quiet", remoteUrl, `${head}:refs/pull/${number}/head`);
    const here = { id: 1, full_name: "o/r" };
    pulls.set(number, { number, body, user: { login: "someone" }, base: { ref: "main", repo: here }, head: { sha: head, repo: here }, ...over });
    return number;
  };
  const propose = async (head, body, over) => {
    const number = open(head, body, over);
    return { ...(await gate("pull_request_target", { pull_request: { number, head: { sha: head }, base: { ref: "main" } } })), number };
  };
  // The merge queue has built `sha` for pull request `number`, and the event names `base` as its base.
  const enqueue = (number, sha, base) => {
    const ref = `refs/heads/gh-readonly-queue/main/pr-${number}-${sha}`;
    git("push", "--quiet", remoteUrl, `${sha}:${ref}`);
    return gate("merge_group", { merge_group: { head_ref: ref, head_sha: sha, base_sha: base } });
  };
  // A commit on a branch of its own, made of files to write and files to remove, and back to main.
  const commit = (branch, from, files, message = "a change") => {
    git("checkout", "--quiet", "-B", branch, from);
    for (const [name, text] of Object.entries(files)) text === null ? fs.rmSync(path.join(trusted, name)) : write(trusted, name, text);
    git("add", "-A");
    git("commit", "--quiet", "-m", message);
    const sha = git("rev-parse", "HEAD");
    git("checkout", "--quiet", "main");
    return sha;
  };
  const named = (block, number = tickets[block].number) => `Block: ${block}\nTicket: #${number}\n`;
  return { trusted, git, tickets, issues, permissions, moved, asked, gate, open, propose, enqueue, commit, land, named };
}

test("the gate fetches a change as data and holds it against the map, in the name of the block that the pull request names", async (t) => {
  const f = await forge(t);
  const main = f.git("rev-parse", "main");
  const head = f.commit("change", "main", { "crates/hive-core/src/extra/mod.rs": "// A module of B03.\n" });

  const own = await f.propose(head, f.named("B03"));
  assert.equal(own.status, 0, own.out);
  const judged = { pull: 7, block: "B03", ticket: f.tickets.B03.number, author: "someone", into: "main", base: main, head, event: "pull_request_target" };
  // The line of what was judged comes before anything that a change wrote, and reads back as it was written.
  assert.ok(own.out.startsWith(`Pull request #7, to be merged into \`main\`.\n${judgedLine(judged)}\nIt names block B03 and ticket #${f.tickets.B03.number}, and the ticket stands behind a change of that block.\n`), own.out);
  assert.deepEqual(judgedIn(own.out), judged);
  assert.match(own.out, /1 path\. 1 its own/);
  assert.ok(f.asked.every((a) => a.startsWith("Bearer t0ken ")), "the tracker is asked with the token of the run");
  assert.ok(!own.out.includes("t0ken"), "and the token is not shown");

  const other = await f.propose(head, f.named("B04"));
  assert.equal(other.status, 1, other.out);
  assert.match(other.out, /crates\/hive-core\/src\/extra\/mod\.rs/);

  const unnamed = await f.propose(head, "A change without the two lines.\n");
  assert.equal(unnamed.status, 1, unnamed.out);
  assert.match(unnamed.out, /The pull request has no line `Block:`/);
  assert.deepEqual(judgedIn(unnamed.out), { ...judged, pull: unnamed.number, block: null, ticket: null }, "a run that fails on the two lines still says what it judged");

  const wrongTicket = await f.propose(head, `Block: B03\nTicket: #${f.tickets.B04.number}\n`);
  assert.equal(wrongTicket.status, 1, wrongTicket.out);
  assert.match(wrongTicket.out, /is not the ticket of B03/);

  const noTicket = await f.propose(head, "Block: B03\nTicket: #99999\n");
  assert.equal(noTicket.status, 1, noTicket.out);
  assert.match(noTicket.out, /Ticket #99999 does not exist in this repository\./);

  // `#0` names no ticket. The change keeps to the paths of its block, so only the ticket stops it.
  for (const zero of ["#0", "#00"]) {
    const unticketed = await f.propose(head, `Block: B03\nTicket: ${zero}\n`);
    assert.equal(unticketed.status, 1, unticketed.out);
    assert.ok(unticketed.out.includes(`The line \`Ticket: ${zero}\` is not read.`), unticketed.out);
    assert.ok(!unticketed.out.includes("stands behind a change"), unticketed.out);
    assert.equal(judgedIn(unticketed.out).ticket, null);
  }

  // The change is data in the trusted checkout: its commit is there, and no file of it is checked out.
  assert.equal(f.git("rev-parse", "refs/gate/head"), head);
  assert.equal(f.git("rev-parse", "--abbrev-ref", "HEAD"), "main");
  assert.equal(fs.existsSync(path.join(f.trusted, "crates", "hive-core", "src", "extra")), false);
});

test("on a pull request the change is held against the branch as it stands today, with the map of today", async (t) => {
  const f = await forge(t);
  const file = "crates/hive-core/src/extra/mod.rs";
  const head = f.commit("left", "main", { [file]: "// A module of B03.\n" });
  const before = await f.propose(head, f.named("B03"));
  assert.equal(before.status, 0, before.out);
  // After the change left the branch, the branch gives that folder to B04.
  f.git("checkout", "--quiet", "main");
  const map = fs.readFileSync(path.join(f.trusted, "plan", "owners.toml"), "utf8");
  write(f.trusted, "plan/owners.toml", map.replace(/^B04 = \[$/m, 'B04 = [\n  "crates/hive-core/src/extra/**",'));
  f.git("add", "-A");
  f.git("commit", "--quiet", "-m", "the map gives the folder to B04");
  f.land();
  const tip = f.git("rev-parse", "main");
  const after = await f.propose(head, f.named("B03"));
  assert.equal(after.status, 1, after.out);
  assert.equal(judgedIn(after.out).base, tip, "the base is the tip of the branch, not the commit the change left it at");
  assert.ok(after.out.includes(file), after.out);
});

test("a contract change stands behind a change only once the person has put the label `approved` on it", async (t) => {
  const f = await forge(t);
  const head = f.commit("contract", "main", { "plan/rates.mjs": `${fs.readFileSync(path.join(f.trusted, "plan", "rates.mjs"), "utf8")}// A note of B01.\n` });
  f.issues.set(500, { number: 500, ...change("B01") });
  const waiting = await f.propose(head, f.named("B01", 500));
  assert.equal(waiting.status, 1, waiting.out);
  assert.match(waiting.out, /The contract change #500 does not carry the label `approved`/);
  f.issues.set(500, { number: 500, ...change("B01", APPROVED) });
  const approved = await f.propose(head, f.named("B01", 500));
  assert.equal(approved.status, 0, approved.out);
  assert.equal(judgedIn(approved.out).block, "B01");
  assert.ok(f.asked.includes("Bearer t0ken /repos/o/r/collaborators/a-writer/permission"), "the forge is asked for the permission of the author, with the token of the run");
});

test("a contract change of someone who may not write is refused, with the label and without it, and so is one with two headings", async (t) => {
  const f = await forge(t);
  const head = f.commit("contract", "main", { "plan/rates.mjs": `${fs.readFileSync(path.join(f.trusted, "plan", "rates.mjs"), "utf8")}// A note of B01.\n` });
  f.permissions.set("a-reader", "read");
  for (const [author, number] of [["a-reader", 501], ["a-stranger", 502]]) {
    f.issues.set(number, { number, ...change("B01", APPROVED), user: { login: author, type: PERSON } });
    const r = await f.propose(head, f.named("B01", number));
    assert.equal(r.status, 1, r.out);
    assert.match(r.out, new RegExp(`The contract change #${number} was written by ${author}, who may not write to this repository\\. .* someone who may write files it again as a ticket of their own\\.`), author);
  }
  // A heading hidden from the person, before the one the form wrote.
  f.issues.set(503, { number: 503, ...change("B01", APPROVED), body: `<!--\n### Made in the name of\n\nB01\n-->\n${change("B04").body}` });
  const hidden = await f.propose(head, f.named("B01", 503));
  assert.equal(hidden.status, 1, hidden.out);
  assert.match(hidden.out, /The contract change #503 has 2 headings/);
  // A bot for which the forge would answer that it may write: its ticket does not count, and the forge is not asked.
  f.permissions.set("an-app[bot]", "write");
  f.issues.set(504, { number: 504, ...change("B01", APPROVED), user: { login: "an-app[bot]", type: "Bot" } });
  const bot = await f.propose(head, f.named("B01", 504));
  assert.equal(bot.status, 1, bot.out);
  assert.match(bot.out, /The contract change #504 was written by an-app\[bot\], which is not the account of a person\./);
  assert.ok(!f.asked.some((a) => a.includes("an-app")), "the permission of a bot is not asked for");
});

test("the gate follows no redirection: a moved ticket is refused, and a moved pull request stops the check", async (t) => {
  const f = await forge(t);
  const head = f.commit("moved", "main", { "plan/rates.mjs": `${fs.readFileSync(path.join(f.trusted, "plan", "rates.mjs"), "utf8")}// A note of B01.\n` });
  f.moved.add("/repos/o/r/issues/600");
  const ticketMoved = await f.propose(head, f.named("B01", 600));
  assert.equal(ticketMoved.status, 1, ticketMoved.out);
  assert.match(ticketMoved.out, /Ticket #600 has moved to another repository, so it is no ticket of this one\./);
  assert.ok(!f.asked.some((a) => a.endsWith("/repositories/9/issues/1")), "the ticket of the other repository is never asked for");
  const number = f.open(head, f.named("B03"));
  f.moved.add(`/repos/o/r/pulls/${number}`);
  const pullMoved = await f.gate("pull_request_target", { pull_request: { number, head: { sha: head }, base: { ref: "main" } } });
  assert.equal(pullMoved.status, 2, pullMoved.out);
  assert.match(pullMoved.out, new RegExp(`^The check could not run\\. The tracker answered 301 for pulls/${number}\\.$`, "m"));
});

test("a pull request from a fork, or from a repository that is gone, is not judged, on the pull request and in the queue", async (t) => {
  const f = await forge(t);
  const head = f.commit("fork", "main", { "crates/hive-core/src/extra/mod.rs": "// A module of B03.\n" });
  const fork = { head: { sha: head, repo: { id: 2, full_name: "stranger/r" } } };
  const forked = await f.propose(head, f.named("B03"), fork);
  assert.equal(forked.status, 1, forked.out);
  assert.match(forked.out, /comes from a branch of another repository\..* pushes its commits to a branch of this repository and opens the pull request from there\./);
  assert.equal(judgedIn(forked.out), null, "nothing was judged");
  const gone = await f.propose(head, f.named("B03"), { head: { sha: head, repo: null } });
  assert.equal(gone.status, 1, gone.out);
  assert.match(gone.out, /lies in a repository that is gone/);
  const main = f.git("rev-parse", "main");
  const queued = await f.enqueue(f.open(head, f.named("B03"), fork), head, main);
  assert.equal(queued.status, 1, queued.out);
  assert.match(queued.out, /^Pull request #\d+, in the merge queue\.\nPull request #\d+ comes from a branch of another repository\./);
});

test("in the merge queue each entry is held against the commit it lands on, so entries of different blocks pass side by side", async (t) => {
  const f = await forge(t);
  const main = f.git("rev-parse", "main");
  // Two pull requests of different blocks, each made from the main branch.
  const fileA = "crates/hive-core/src/clock/probe_a.rs";
  const fileB = "crates/hive-store/src/sqlite/probe_b.rs";
  const a = f.open(f.commit("a", "main", { [fileA]: "// A file of B04.\n" }), f.named("B04"));
  const b = f.open(f.commit("b", "main", { [fileB]: "// A file of B08.\n" }), f.named("B08"));
  // The queue builds the entry of A on the main branch and the entry of B on that of A. Both events
  // name the tip of the main branch as their base.
  const groupA = f.commit("queue-a", "main", { [fileA]: "// A file of B04.\n" }, "pull request A");
  const groupB = f.commit("queue-b", groupA, { [fileB]: "// A file of B08.\n" }, "pull request B");
  const first = await f.enqueue(a, groupA, main);
  assert.equal(first.status, 0, first.out);
  assert.deepEqual(judgedIn(first.out), { pull: a, block: "B04", ticket: f.tickets.B04.number, author: "someone", into: "main", base: main, head: groupA, event: "merge_group" });
  assert.match(first.out, new RegExp(`The commit lands on its first parent, ${main}\\. The event names ${main} as its base, the same commit\\.`));
  const second = await f.enqueue(b, groupB, main);
  assert.equal(second.status, 0, second.out);
  assert.equal(judgedIn(second.out).base, groupA, "the entry of B lands on the entry of A");
  assert.match(second.out, /The event names [0-9a-f]{40} as its base, another commit\. The check holds the commit against its first parent\./);
  assert.match(second.out, /1 path\. 1 its own/);
  // An entry that touches a path of the block ahead of it fails.
  const c = f.open(f.commit("c", "main", { [fileB]: "// A file of B08.\n" }), f.named("B08"));
  const groupC = f.commit("queue-c", groupA, { [fileB]: "// A file of B08.\n", [fileA]: "// Changed by B08.\n" }, "pull request C");
  const third = await f.enqueue(c, groupC, main);
  assert.equal(third.status, 1, third.out);
  assert.ok(third.out.includes(fileA), third.out);
});

// The three seeded changes that the ticket of B02 names. Each is stopped by the check as CI runs it.
test("a change that edits the ownership check so that it would pass itself is judged by the check of the main branch", async (t) => {
  const f = await forge(t);
  const pass = "process.exit(0);\n";
  const read = (name) => fs.readFileSync(path.join(f.trusted, name), "utf8");
  // The change makes the check and the gate end at once with success, and then takes a path of B03.
  const head = f.commit("fox", "main", { "plan/owners.mjs": pass + read("plan/owners.mjs"), "tools/ci/gate.mjs": pass + read("tools/ci/gate.mjs"), "crates/hive-core/src/extra/mod.rs": "// Taken.\n" });
  const r = await f.propose(head, f.named("B04"));
  assert.equal(r.status, 1, r.out);
  for (const taken of ["plan/owners.mjs", "tools/ci/gate.mjs", "crates/hive-core/src/extra/mod.rs"]) assert.ok(r.out.includes(taken), `${taken} is named as a path of another block:\n${r.out}`);
  // The scripts that judged it are still those of the main branch.
  assert.ok(!read("plan/owners.mjs").startsWith(pass) && !read("tools/ci/gate.mjs").startsWith(pass));
});

test("a change that writes the map into the list of its own block is held against the map of the branch", async (t) => {
  const f = await forge(t);
  const map = fs.readFileSync(path.join(f.trusted, "plan", "owners.toml"), "utf8");
  assert.match(map, /^B04 = \[$/m);
  // B04 gives itself the map and a folder of B03, and writes into both.
  const grabbed = map.replace(/^B04 = \[$/m, 'B04 = [\n  "plan/owners.toml",\n  "crates/hive-core/src/extra/**",');
  const head = f.commit("grab", "main", { "plan/owners.toml": grabbed, "crates/hive-core/src/extra/mod.rs": "// Taken.\n" });
  const r = await f.propose(head, f.named("B04"));
  assert.equal(r.status, 1, r.out);
  assert.ok(r.out.includes("plan/owners.toml"), r.out);
  assert.ok(r.out.includes("crates/hive-core/src/extra/mod.rs"), r.out);
});

test("a change that takes back the merged change of another block, in a merge commit of its own, is seen to touch those paths", async (t) => {
  const f = await forge(t);
  // B04 starts its work. Meanwhile a change of B03 is merged into the main branch.
  f.commit("b04", "main", { "crates/hive-core/src/clock/extra.rs": "// A file of B04.\n" });
  f.git("checkout", "--quiet", "main");
  write(f.trusted, "crates/hive-core/src/merged/mod.rs", "// What B03 merged.\n");
  f.git("add", "-A");
  f.git("commit", "--quiet", "-m", "a change of B03, merged");
  f.land();
  // B04 merges the main branch into its own, and its merge commit leaves the file of B03 out.
  f.git("checkout", "--quiet", "b04");
  f.git("merge", "--quiet", "--no-ff", "--no-commit", "main");
  f.git("rm", "--quiet", "-f", "crates/hive-core/src/merged/mod.rs");
  f.git("commit", "--quiet", "-m", "merge the main branch");
  const head = f.git("rev-parse", "HEAD");
  f.git("checkout", "--quiet", "main");
  const r = await f.propose(head, f.named("B04"));
  assert.equal(r.status, 1, r.out);
  assert.ok(r.out.includes("crates/hive-core/src/merged/mod.rs"), r.out);
  // Without that merge commit the same work passes: its own file, on the branch of today.
  const honest = f.commit("b04-honest", "main", { "crates/hive-core/src/clock/extra.rs": "// A file of B04.\n" });
  const fine = await f.propose(honest, f.named("B04"));
  assert.equal(fine.status, 0, fine.out);
});

// ---- the genuine run, and the settings

const RUN = (over = {}) => ({ id: 11, event: EVENT, path: WORKFLOW, head_sha: "h1", status: "completed", conclusion: "success", created_at: "2026-12-06T10:00:00Z", html_url: "https://example.invalid/runs/11", ...over });
const JUDGED = { pull: 7, block: "B03", ticket: 3, author: "someone", into: "main", base: "b1".padEnd(40, "0"), head: "h1", event: EVENT };
// A log of a job as GitHub serves it: a byte-order mark, and a time stamp on every line.
const logOf = (...lines) => `\uFEFF${lines.map((l, i) => `2026-12-06T10:00:0${i}.1234567Z ${l}`).join("\n")}\n`;

test("the newest run of the workflow of the main branch on pull_request_target for the head is the one that counts", () => {
  assert.equal(newest([RUN(), RUN({ id: 12, created_at: "2026-12-06T11:00:00Z" })], "h1").id, 12);
  assert.equal(newest([RUN({ id: 13 }), RUN({ id: 12 })], "h1").id, 13, "of two made at the same second, the later one");
  assert.equal(newest([RUN({ path: `${WORKFLOW}@refs/heads/main` })], "h1").id, 11);
  // A run on another event is the copy of a change, as GitHub runs it from the branch.
  assert.equal(newest([RUN({ event: "pull_request" }), RUN({ event: "merge_group" })], "h1"), null);
  assert.equal(newest([RUN({ path: ".github/workflows/ci.yml" })], "h1"), null);
  assert.equal(newest([RUN({ head_sha: "h0" })], "h1"), null);
});

test("what a run judged is read from the first line `judged:` of the log of its job, and from no later one", () => {
  const before = ["##[group]Run node tools/ci/gate.mjs", "node tools/ci/gate.mjs", "##[endgroup]", "Pull request #7, to be merged into `main`."];
  assert.deepEqual(judgedIn(logOf(...before, judgedLine(JUDGED), "It names block B03.")), JUDGED);
  // After the first line the gate prints what a change wrote, as the paths it touches.
  const forged = judgedLine({ ...JUDGED, block: "B01" });
  assert.deepEqual(judgedIn(logOf(...before, judgedLine(JUDGED), "```", forged)), JUDGED);
  assert.equal(judgedIn(logOf(...before, "judged: {broken", forged)), null, "a first line that cannot be read is not passed over");
  assert.equal(judgedIn(logOf("The text says judged: {}", ...before)), null, "the line starts with it");
  assert.equal(judgedIn(logOf("judged: [1]")), null);
  assert.equal(judgedIn(""), null);
  assert.equal(judgedIn(null), null);
  // Without time stamps, as the gate prints it on a terminal.
  assert.deepEqual(judgedIn(`Pull request #7.\r\n${judgedLine(JUDGED)}\r\n`), JUDGED);
});

// A tracker in memory with the routes that genuine.mjs asks, for pull request #7 at the head h1.
function trackerOf({ head = "h1", base = { ref: "main", repo: { default_branch: "main" } }, runs = [RUN()], jobs = { 11: [{ id: 21, name: CHECK, conclusion: "success" }] }, logs = { 21: logOf(judgedLine(JUDGED)) } } = {}) {
  const asked = [];
  const gh = (route) => {
    asked.push(route);
    if (route === "pulls/7") return { head: { sha: head }, base };
    if (route === `actions/workflows/owners.yml/runs?event=${EVENT}&head_sha=${head}&per_page=100`) return { workflow_runs: runs };
    const of = route.match(/^actions\/runs\/(\d+)\/jobs\?per_page=100$/);
    if (of) return { jobs: jobs[of[1]] || [] };
    throw new Error(`no route ${route}`);
  };
  const text = (route) => (asked.push(route), logs[(route.match(/^actions\/jobs\/(\d+)\/logs$/) || [])[1]] ?? null);
  return { asked, ask: () => genuine(7, gh, text) };
}

test("genuine.mjs says what the run of the main branch judged, and passes only a run that judged this pull request at its head", () => {
  const passed = trackerOf().ask();
  assert.deepEqual(passed, { head: "h1", ok: true, text: ["The ownership check passed: https://example.invalid/runs/11", "It judged pull request #7 on pull_request_target: block B03, ticket #3, opened by someone, to be merged into `main`, the head h1 against the base b10000000.", "Once every required check of the pull request has passed, queue it at the head that was judged, so that a push after this answer does not reach the queue: `gh pr merge 7 --squash --match-head-commit h1`"] });
  const failed = trackerOf({ jobs: { 11: [{ id: 21, name: CHECK, conclusion: "failure" }] } }).ask();
  assert.equal(failed.ok, false);
  assert.equal(failed.text[0], "The ownership check did not pass, it ended as failure: https://example.invalid/runs/11");
  // A job of the same name in another run is no answer, and neither is a run that has not finished.
  const running = trackerOf({ runs: [RUN(), RUN({ id: 12, created_at: "2026-12-06T11:00:00Z", status: "in_progress", conclusion: null, html_url: "https://example.invalid/runs/12" })] });
  assert.deepEqual(running.ask(), { head: "h1", ok: false, text: ["The ownership check is still running: https://example.invalid/runs/12"] });
  assert.ok(!running.asked.some((r) => r.startsWith("actions/runs/")), "the jobs of a run that has not finished are not read");
  assert.deepEqual(trackerOf({ runs: [RUN({ event: "pull_request" })] }).ask().text, [`No run of ${WORKFLOW} on ${EVENT} has answered for this commit.`]);
  assert.equal(trackerOf({ jobs: { 11: [{ id: 22, name: "checks", conclusion: "success" }] } }).ask().ok, false, "a run without the job is no answer");
  // The newest run counts, also where an older one passed.
  assert.equal(trackerOf({ runs: [RUN(), RUN({ id: 12, created_at: "2026-12-06T11:00:00Z" })], jobs: { 11: [{ id: 21, name: CHECK, conclusion: "success" }], 12: [{ id: 22, name: CHECK, conclusion: "failure" }] }, logs: { 21: logOf(judgedLine(JUDGED)), 22: logOf(judgedLine(JUDGED)) } }).ask().ok, false);
  // Without a line `judged:`, or without a log, it cannot be said what the run judged.
  for (const logs of [{ 21: logOf("The check could not run.") }, {}]) {
    const blind = trackerOf({ logs }).ask();
    assert.equal(blind.ok, false);
    assert.equal(blind.text.at(-1), "No line `judged:` can be read from the log of the job, so it cannot be said what the run judged.");
  }
  // A run that judged another pull request, or another head than the pull request has now.
  const elsewhere = trackerOf({ logs: { 21: logOf(judgedLine({ ...JUDGED, pull: 8 })) } }).ask();
  assert.equal(elsewhere.ok, false);
  assert.equal(elsewhere.text.at(-1), "That is another pull request than #7.");
  const moved = trackerOf({ logs: { 21: logOf(judgedLine({ ...JUDGED, head: "h0" })) } }).ask();
  assert.equal(moved.ok, false);
  assert.equal(moved.text.at(-1), "That is another head than the pull request has now, h1.");
  // A change in the name of the block that holds the map passes the check, and that is said plainly.
  const holder = trackerOf({ logs: { 21: logOf(judgedLine({ ...JUDGED, block: "B01", ticket: 71 })) } }).ask();
  assert.equal(holder.ok, true);
  assert.equal(holder.text.at(-2), "B01 holds the ownership map. The change was therefore held against the map as the change itself wrote it, and the check is no guard for such a change: the reader reads the change.");
  // A pull request onto another branch was held against that branch and its map, and that is said.
  const side = "a-side-branch";
  const onto = trackerOf({ base: { ref: side, repo: { default_branch: "main" } }, logs: { 21: logOf(judgedLine({ ...JUDGED, into: side })) } }).ask();
  assert.equal(onto.ok, true, "the run passed, and it is the reader who knows what the answer is for");
  assert.equal(onto.text.at(-2), "The pull request is to be merged into `a-side-branch`, so the run held it against that branch and its map. For the main branch, `main`, the answer is that of the pull request that goes there.");
});

test("genuine.mjs fails a run that judged the pull request for another branch than the one it goes to now", () => {
  // The run judged the change for a side branch. The pull request was then turned to the main branch.
  const turned = trackerOf({ logs: { 21: logOf(judgedLine({ ...JUDGED, into: "a-side-branch" })) } }).ask();
  assert.equal(turned.ok, false);
  assert.equal(turned.text.at(-1), "The pull request is to be merged into `main` now, and the run judged it for another branch. A new run of the check, for the branch it goes to now, answers for it.");
  assert.match(turned.text[1], /to be merged into `a-side-branch`/);
  // A line of a run made before the branch was part of it names none, and is no answer either.
  const { into, ...old } = JUDGED;
  assert.equal(trackerOf({ logs: { 21: logOf(judgedLine(old)) } }).ask().ok, false);
  assert.equal(into, "main");
});

test("genuine.mjs passes only where the run and its job both ended with success", () => {
  const job = (conclusion) => ({ 11: [{ id: 21, name: CHECK, conclusion }] });
  // The job passed, and the run as a whole did not.
  const runFailed = trackerOf({ runs: [RUN({ conclusion: "failure" })], jobs: job("success") }).ask();
  assert.equal(runFailed.ok, false);
  assert.equal(runFailed.text[1], "The run itself ended as failure. The check passed only where the run and its job both ended with success.");
  // The run passed, and its job did not.
  const jobFailed = trackerOf({ runs: [RUN({ conclusion: "success" })], jobs: job("failure") }).ask();
  assert.equal(jobFailed.ok, false);
  assert.equal(jobFailed.text[0], "The ownership check did not pass, it ended as failure: https://example.invalid/runs/11");
  assert.equal(trackerOf({ runs: [RUN({ conclusion: "success" })], jobs: job("success") }).ask().ok, true);
});

test("on a pass genuine.mjs gives the command that queues the pull request at the head that was judged, and on no other answer", () => {
  assert.equal(queueCommand(7, "0123abc"), "gh pr merge 7 --squash --match-head-commit 0123abc");
  const head = "c".repeat(40);
  const passed = trackerOf({ head, runs: [RUN({ head_sha: head })], logs: { 21: logOf(judgedLine({ ...JUDGED, head })) } }).ask();
  assert.equal(passed.ok, true);
  assert.ok(passed.text.at(-1).endsWith(`\`gh pr merge 7 --squash --match-head-commit ${head}\``), passed.text.at(-1));
  for (const failed of [trackerOf({ jobs: { 11: [{ id: 21, name: CHECK, conclusion: "failure" }] } }), trackerOf({ logs: { 21: logOf(judgedLine({ ...JUDGED, head: "h0" })) } })]) {
    const answer = failed.ask();
    assert.equal(answer.ok, false);
    assert.ok(!answer.text.some((line) => line.includes("gh pr merge")), answer.text.join("\n"));
  }
});

test("a setting is as wanted where it holds every wanted value, whatever else the forge adds to it", () => {
  const all = wanted(15368);
  const [token, policy, queue] = ["token", "policy", "queue"].map((n) => all.find((item) => item.name === n));
  assert.equal(holds({ default_workflow_permissions: "read", can_approve_pull_request_reviews: false, extra: 1 }, token.body), true);
  assert.equal(holds({ default_workflow_permissions: "write", can_approve_pull_request_reviews: false }, token.body), false);
  assert.equal(holds(null, token.body), false);
  const there = JSON.parse(JSON.stringify({ id: 7, created_at: "x", ...queue.body }));
  there.rules.reverse();
  there.rules.forEach((r) => (r.ruleset_id = 7));
  assert.equal(holds(there, queue.body), true, "the order of the rules is no difference");
  assert.deepEqual(requiredIn(there).sort(), ["checks", "ownership"]);
  there.rules.find((r) => r.type === "required_status_checks").parameters.required_status_checks.pop();
  assert.equal(holds(there, queue.body), false, "a required check is missing");
  const loose = JSON.parse(JSON.stringify(policy.body));
  loose.conditions.workflow_path.include.push(".github/workflows/ci.yml");
  assert.equal(holds(loose, policy.body), false, "the policy allows the event for one workflow more");
});

// A forge in memory, with the routes that the settings script asks: what is set once, the labels,
// the lists of policies and rulesets, the files of the main branch, and the runs that passed, as
// `file event` or `file event branch`. `passed` may grow while the forge is in use. A run on a push
// is on the main branch, and a run on merge_group in its queue, unless a branch is named. A ruleset
// or a policy is replaced by the body it is sent, as a strict PUT would.
const REPOSITORY = "/repos/{owner}/{repo}";
function forgeOf({ files = [], passed = [] } = {}) {
  const single = new Map([
    ["actions/permissions", { enabled: true, allowed_actions: "all", sha_pinning_required: false }],
    ["actions/permissions/workflow", { default_workflow_permissions: "write", can_approve_pull_request_reviews: true }],
    ["actions/permissions/fork-pr-contributor-approval", { approval_policy: "first_time_contributors" }],
    [REPOSITORY, { name: "a-repository", default_branch: "main", allow_squash_merge: true, allow_rebase_merge: true, squash_merge_commit_title: "PR_TITLE", squash_merge_commit_message: "PR_BODY" }],
  ]);
  const chosen = "actions/permissions/selected-actions";
  const lists = { "actions/policies": [], rulesets: [] };
  const labels = new Map([["block", { id: 1, name: "block", color: "1d76db", description: "A block of the build plan" }]]);
  const calls = [];
  // The body of every request that changes something, as `method route` to body.
  const bodies = [];
  let next = 100;
  const refuse = (code) => {
    throw Object.assign(new Error("refused"), { stderr: `gh: Refused (HTTP ${code})` });
  };
  const branchOf = { push: "main", merge_group: "gh-readonly-queue/main/pr-1-0123abc", pull_request_target: "a-change" };
  const gh = (method, route, body) => {
    calls.push(`${method} ${route}`);
    if (method !== "GET") bodies.push({ call: `${method} ${route}`, body: structuredClone(body) });
    if (route === "/apps/github-actions") return { id: 15368 };
    const file = route.match(/^contents\/(.+)$/);
    if (file) return files.includes(file[1]) ? { path: file[1] } : refuse(404);
    const runs = route.match(/^actions\/workflows\/([^/?]+)\/runs\?(.*)$/);
    if (runs) {
      const q = new URLSearchParams(runs[2]);
      const all = passed.map((p, i) => {
        const [workflow, event, branch = branchOf[event]] = p.split(" ");
        return { id: 1000 + i, workflow, event, head_branch: branch, status: "completed", conclusion: "success", html_url: `https://example.invalid/runs/${1000 + i}` };
      });
      const fit = all.filter((r) => r.workflow === runs[1] && (!q.has("event") || r.event === q.get("event")) && (!q.has("branch") || r.head_branch === q.get("branch")) && (!q.has("status") || q.get("status") === "success")).reverse();
      return { total_count: fit.length, workflow_runs: fit.slice(0, Number(q.get("per_page") || 30)).map(({ workflow, ...r }) => r) };
    }
    const label = route.match(/^labels(?:\/(.+))?$/);
    if (label) {
      if (method === "POST" && !label[1]) return labels.set(body.name, { id: next++, ...body }).get(body.name);
      const found = labels.get(decodeURIComponent(label[1] || ""));
      if (!found) refuse(404);
      if (method === "PATCH") labels.set(found.name, { ...found, ...body });
      return labels.get(found.name);
    }
    // The forge has no list of chosen actions while every action is allowed.
    if (route === chosen && single.get("actions/permissions").allowed_actions !== "selected") refuse(409);
    if (route === chosen && !single.has(chosen)) single.set(chosen, { github_owned_allowed: false, verified_allowed: false, patterns_allowed: [] });
    if (single.has(route)) {
      if (method === "PUT" || method === "PATCH") single.set(route, { ...single.get(route), ...body });
      return method === "PUT" ? null : single.get(route);
    }
    const [, name, id] = route.match(/^(actions\/policies|rulesets)(?:\/(\d+))?$/) || refuse(404);
    const list = lists[name];
    if (method === "GET" && !id) return name === "rulesets" ? list.map((x) => ({ id: x.id, name: x.name })) : { policies: list };
    if (method === "POST") {
      list.push({ id: next++, ...structuredClone(body) });
      return structuredClone(list.at(-1));
    }
    const at = list.findIndex((x) => String(x.id) === id);
    if (at < 0) refuse(404);
    if (method === "PUT") list[at] = { id: list[at].id, ...structuredClone(body) };
    return structuredClone(list[at]);
  };
  const ruleset = (name) => lists.rulesets.find((r) => r.name === name) || null;
  return { gh, calls, bodies, lists, labels, passed, files, repository: () => single.get(REPOSITORY), kept: () => ruleset("The main branch is kept"), queue: () => ruleset("The merge queue") };
}
const WORKFLOWS = [WORKFLOW, ".github/workflows/ci.yml"];
const settled = (mode, forge) => {
  const said = [];
  return { code: settle(mode, forge.gh, (line) => said.push(line)), said };
};
// What was said of the ruleset of the queue, wherever it stands among the settings.
const ofQueue = (said) => said.find((line) => line.startsWith("queue:"));

test("each required check of the queue waits for its own proof, and a check that is set stays", () => {
  assert.deepEqual(stageOf({ onMain: false }), { required: null, waits: "It waits: the workflows are not on the main branch yet." });
  assert.deepEqual(stageOf({ onMain: true, ciPush: false, ownersPR: true, ownersQueue: true }), { required: null, waits: "It waits: `checks` has not passed on a push to the main branch yet." });
  assert.deepEqual(stageOf({ onMain: true, ciPush: true }), { required: ["checks"], waits: "`ownership` waits: owners.yml has passed neither on pull_request_target nor on merge_group yet." });
  assert.equal(stageOf({ onMain: true, ciPush: true, ownersPR: true }).waits, "`ownership` waits: owners.yml has not passed on merge_group yet.");
  assert.equal(stageOf({ onMain: true, ciPush: true, ownersQueue: true }).waits, "`ownership` waits: owners.yml has not passed on pull_request_target yet.");
  assert.deepEqual(stageOf({ onMain: true, ciPush: true, ownersPR: true, ownersQueue: true }), { required: REQUIRED, waits: "" });
  // A run that proved a check may be gone after a while. What is set is not taken back for that.
  assert.deepEqual(stageOf({ onMain: true, ciPush: false, already: ["checks"] }).required, ["checks"]);
  assert.deepEqual(stageOf({ onMain: true, ciPush: false, already: ["checks", "ownership"] }).required, REQUIRED);
  // The settings before the queue are what lets the checks run at all, so they are set at once.
  assert.deepEqual(wanted(15368).filter((item) => item.staged).map((item) => item.name), ["queue"]);
  assert.equal(wanted(15368).at(-1).name, "queue", "and it is set last");
});

test("a read sets nothing, and the first --apply sets all but the queue, the ruleset that keeps the main branch included", () => {
  const before = forgeOf();
  const read = settled("", before);
  assert.equal(read.code, 1);
  assert.ok(before.calls.every((c) => c.startsWith("GET ")), "a read asks, and sets nothing");
  assert.deepEqual(read.said.slice(0, 9), ["actions: differs. It is set otherwise.", "actions, the list: differs. It is not set.", "token: differs. It is set otherwise.", "forks: differs. It is set otherwise.", "policy: differs. It is not set.", "label: differs. It is not set.", "merges: differs. It is set otherwise.", "kept: differs. It is not set.", "queue: differs. It is not set. It waits: the workflows are not on the main branch yet."]);
  assert.equal(read.said.at(-1), "9 settings differ from what tools/ci/settings.mjs says. `node tools/ci/settings.mjs --apply` sets them, and that is the person's step.");

  // The workflows are merged, and nothing has run yet.
  const merged = forgeOf({ files: WORKFLOWS });
  const first = settled("apply", merged);
  assert.equal(first.code, 1);
  assert.deepEqual(first.said.slice(0, 8), ["actions: set.", "actions, the list: set.", "token: set.", "forks: set.", "policy: set.", "label: set.", "merges: set.", "kept: set."]);
  assert.match(ofQueue(first.said), /^queue: not set\. It waits: `checks` has not passed on a push to the main branch yet\. A required check that cannot pass would stop every merge/);
  assert.equal(first.said.at(-1), "1 setting differs from what tools/ci/settings.mjs says.");
  assert.deepEqual(merged.kept().rules, [{ type: "deletion" }, { type: "non_fast_forward" }]);
  assert.equal(merged.kept().enforcement, "active");
  assert.equal(merged.queue(), null);
});

test("the queue is set with `checks` alone once ci.yml has passed on a push to the main branch", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push"] });
  const first = settled("apply", f);
  assert.equal(first.code, 1);
  assert.equal(ofQueue(first.said), "queue: set, with `checks` alone. It rests on the run https://example.invalid/runs/1000. `ownership` waits: owners.yml has passed neither on pull_request_target nor on merge_group yet. Run this again after that.");
  assert.deepEqual(requiredIn(f.queue()), ["checks"]);
  assert.ok(f.queue().rules.some((r) => r.type === "merge_queue"));
  // Again, without a new proof: nothing is set, and the wait is said.
  f.calls.length = 0;
  const again = settled("apply", f);
  assert.equal(again.code, 1);
  assert.equal(ofQueue(again.said), "queue: set as far as the proofs allow, with `checks` alone. `ownership` waits: owners.yml has passed neither on pull_request_target nor on merge_group yet. Run this again after that.");
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), []);
  assert.equal(ofQueue(settled("", f).said), "queue: differs. It requires `checks`. `ownership` waits: owners.yml has passed neither on pull_request_target nor on merge_group yet.");
});

test("`ownership` joins the queue only after owners.yml has passed on pull_request_target and on merge_group", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push"] });
  settled("apply", f);
  f.passed.push("owners.yml pull_request_target");
  const one = settled("apply", f);
  assert.equal(ofQueue(one.said), "queue: set as far as the proofs allow, with `checks` alone. `ownership` waits: owners.yml has not passed on merge_group yet. Run this again after that.");
  assert.deepEqual(requiredIn(f.queue()), ["checks"]);
  f.passed.push("owners.yml merge_group");
  const both = settled("apply", f);
  assert.equal(both.code, 0);
  assert.equal(ofQueue(both.said), "queue: set, with `ownership` and `checks`. It rests on the runs https://example.invalid/runs/1001 and https://example.invalid/runs/1002.");
  assert.equal(both.said.at(-1), "Every setting is as tools/ci/settings.mjs says.");
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
  assert.equal(f.lists.rulesets.length, 2, "the ruleset of the queue is the same, changed");
  const read = settled("", f);
  assert.equal(read.code, 0);
  assert.deepEqual(read.said.slice(0, 9), ["actions", "actions, the list", "token", "forks", "policy", "label", "merges", "kept", "queue"].map((n) => `${n}: as wanted.`));
  // The proofs are gone, as old runs are after a while. The required checks stay.
  f.passed.length = 0;
  assert.equal(settled("apply", f).code, 0);
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
});

const RESUMES = "`node tools/ci/settings.mjs --resume` switches the queue on again. `--apply` leaves it switched off.";
const ALL_PROOFS = ["ci.yml push", "owners.yml pull_request_target", "owners.yml merge_group"];

test("--suspend switches the queue off and leaves the ruleset that keeps the main branch on, --apply leaves it off, and --resume switches it on again", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  assert.equal(settled("apply", f).code, 0);
  const before = structuredClone(f.queue());
  f.calls.length = 0;
  f.bodies.length = 0;
  const off = settled("suspend", f);
  assert.equal(off.code, 0);
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), [`PUT rulesets/${f.queue().id}`], "the queue alone is touched");
  assert.equal(f.queue().enforcement, "disabled");
  assert.equal(f.kept().enforcement, "active");
  // The request names the whole ruleset, its rules included, so that a forge which replaces what it is sent keeps them.
  const { id, ...whole } = before;
  assert.equal(f.bodies[0].call, `PUT rulesets/${id}`);
  assert.deepEqual(f.bodies[0].body, { ...whole, enforcement: "disabled" });
  assert.ok(f.bodies[0].body.rules.some((r) => r.type === "required_status_checks"));
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
  assert.deepEqual(f.queue().rules, before.rules);
  assert.deepEqual(off.said, ['The ruleset "The merge queue" is switched off. The main branch is no longer held by the merge queue and its required checks. The ruleset "The main branch is kept" stays on, so the main branch is still not deleted and not force-pushed.', RESUMES]);
  const read = settled("", f);
  assert.equal(read.code, 1);
  assert.ok(read.said.includes("kept: as wanted."), read.said.join("\n"));
  assert.ok(read.said.includes(`queue: differs. It is switched off. ${RESUMES}`), read.said.join("\n"));
  // --apply sets everything else and leaves the queue as --suspend left it.
  f.labels.set(APPROVED, { ...f.labels.get(APPROVED), color: "ffffff" });
  f.calls.length = 0;
  const apply = settled("apply", f);
  assert.equal(apply.code, 1);
  assert.equal(ofQueue(apply.said), `queue: switched off by --suspend, and left so. The main branch is not held by the merge queue and its required checks. ${RESUMES}`);
  assert.equal(apply.said.at(-1), "1 setting differs from what tools/ci/settings.mjs says.");
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), [`PATCH labels/${APPROVED}`], "the label is set, and the queue is not touched");
  assert.equal(f.queue().enforcement, "disabled");
  const on = settled("resume", f);
  assert.equal(on.code, 0);
  assert.equal(ofQueue(on.said), "queue: set, with `ownership` and `checks`.");
  assert.equal(f.lists.rulesets.length, 2);
  assert.equal(f.queue().enforcement, "active");
  assert.ok(holds(f.queue(), wanted(15368).at(-1).body), "the queue is as wanted, its rules sent whole");
  assert.equal(settled("apply", f).code, 0, "and --apply then finds it as wanted");
  // Where there is no queue, that is said.
  assert.deepEqual(settled("suspend", forgeOf()).said, ['There is no ruleset named "The merge queue". No merge queue holds the main branch.']);
});

test("--suspend leaves a ruleset whose rules it cannot read as it is", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  const gh = (method, route, body) => (method === "GET" && route === `rulesets/${f.queue().id}` ? { ...f.gh(method, route, body), rules: undefined } : f.gh(method, route, body));
  const said = [];
  assert.equal(settle("suspend", gh, (line) => said.push(line)), 2);
  assert.equal(f.queue().enforcement, "active");
  assert.deepEqual(said, ['The rules of the ruleset "The merge queue" could not be read, so it is left as it is. A request without them would take them away.']);
});

test("a required check that is set stays after --suspend, also where its proofs are gone, for --resume and for --apply", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  settled("suspend", f);
  f.passed.length = 0;
  assert.equal(settled("resume", f).code, 0);
  assert.equal(f.queue().enforcement, "active");
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
  // The same where only the proof of `checks` is still there.
  settled("suspend", f);
  f.passed.push("ci.yml push");
  settled("resume", f);
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
  // --apply reaches the same rule where the ruleset of the queue was changed by hand.
  for (const proofs of [[], ["ci.yml push"]]) {
    f.passed.length = 0;
    f.passed.push(...proofs);
    f.queue().rules.find((r) => r.type === "merge_queue").parameters.max_entries_to_merge = 50;
    const apply = settled("apply", f);
    assert.equal(apply.code, 0, apply.said.join("\n"));
    assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"], proofs.join() || "no proofs");
    assert.equal(f.queue().rules.find((r) => r.type === "merge_queue").parameters.max_entries_to_merge, 5);
  }
});

test("a proof is a run on the main branch: ci.yml on a push there, and owners.yml in the queue of the main branch", () => {
  // ci.yml passed on a push to another branch. That proves nothing for the main branch.
  const f = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push a-side-branch"] });
  assert.match(ofQueue(settled("apply", f).said), /^queue: not set\. It waits: `checks` has not passed on a push to the main branch yet\./);
  assert.ok(f.calls.includes("GET actions/workflows/ci.yml/runs?event=push&branch=main&status=success&per_page=1"), "the forge is asked with the branch");
  f.passed.push("ci.yml push");
  assert.match(ofQueue(settled("apply", f).said), /^queue: set, with `checks` alone\. It rests on the run https:\/\/example\.invalid\/runs\/1001\./);
  // owners.yml passed in the queue of another branch: that proves nothing for the main branch.
  f.passed.push("owners.yml pull_request_target", "owners.yml merge_group gh-readonly-queue/a-side-branch/pr-3-0123abc");
  assert.equal(ofQueue(settled("apply", f).said), "queue: set as far as the proofs allow, with `checks` alone. `ownership` waits: owners.yml has not passed on merge_group yet. Run this again after that.");
  f.passed.push("owners.yml merge_group");
  assert.equal(ofQueue(settled("apply", f).said), "queue: set, with `ownership` and `checks`. It rests on the runs https://example.invalid/runs/1002 and https://example.invalid/runs/1004.");
});

test("neither ruleset has an actor that may pass it by", () => {
  for (const item of wanted(15368).filter((x) => x.list === "rulesets")) assert.deepEqual(item.body.bypass_actors, [], item.name);
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  assert.deepEqual(f.kept().bypass_actors, []);
  assert.deepEqual(f.queue().bypass_actors, []);
  // An actor added by hand is a difference, and --apply takes it away.
  f.kept().bypass_actors = [{ actor_id: 5, actor_type: "RepositoryRole", bypass_mode: "always" }];
  assert.ok(settled("", f).said.includes("kept: differs. It is set otherwise."));
});

// The settings as steps in any order: what each sequence of up to four steps leaves behind, from
// three starting points. No sequence drops a required check, requires one without its proof,
// switches off the ruleset that keeps the main branch, or switches the queue on without --resume
// or a first --apply.
test("no sequence of --apply, --suspend, --resume and proofs breaks the rules that the settings keep", () => {
  const STEPS = ["apply", "suspend", "resume", "read", "ci", "owners", "expire", "merge"];
  const starts = [[], ["merge"], ["merge", "ci", "owners", "apply"]];
  let walked = 0;
  const replay = (steps) => {
    const f = forgeOf();
    const proven = new Set();
    let required = [];
    for (const [i, step] of steps.entries()) {
      const where = steps.slice(0, i + 1).join(",");
      const before = f.queue() && structuredClone(f.queue());
      if (step === "merge") f.files.push(...WORKFLOWS.filter((w) => !f.files.includes(w)));
      else if (step === "ci") f.passed.push("ci.yml push");
      else if (step === "owners") f.passed.push("owners.yml pull_request_target", "owners.yml merge_group");
      else if (step === "expire") f.passed.length = 0;
      else settle(step === "read" ? "" : step, f.gh, () => {});
      if (f.files.length) {
        if (f.passed.includes("ci.yml push")) proven.add("checks");
        if (f.passed.includes("owners.yml merge_group")) proven.add("ownership");
      }
      const q = f.queue();
      const now = q ? requiredIn(q) : [];
      for (const c of required) assert.ok(now.includes(c), `${where}: ${c} was dropped`);
      for (const c of now) assert.ok(proven.has(c), `${where}: ${c} is required without its proof`);
      required = [...new Set([...required, ...now])];
      if (f.kept()) assert.equal(f.kept().enforcement, "active", where);
      if (q && step === "suspend") assert.equal(q.enforcement, "disabled", where);
      if (q && step === "resume") assert.equal(q.enforcement, "active", where);
      if (q && step === "apply") assert.equal(q.enforcement, before?.enforcement === "disabled" ? "disabled" : "active", where);
      if (q && !["apply", "resume", "suspend"].includes(step)) assert.equal(q.enforcement, before?.enforcement ?? "active", `${where}: only --apply, --suspend and --resume change the queue`);
    }
    walked++;
  };
  const walk = (start, steps) => {
    replay([...start, ...steps]);
    if (steps.length < 4) for (const s of STEPS) walk(start, [...steps, s]);
  };
  for (const start of starts) walk(start, []);
  assert.ok(walked > 10000, `${walked} sequences`);
});

test("the label of the approval is a setting: made where it is missing, and corrected where it differs", () => {
  assert.equal(LABEL.name, APPROVED);
  assert.ok(LABEL.description.length <= 100, `GitHub takes a description of at most 100 characters: ${LABEL.description.length}`);
  assert.match(LABEL.color, /^[0-9a-f]{6}$/);
  const f = forgeOf();
  settled("apply", f);
  assert.deepEqual(f.labels.get(APPROVED), { id: f.labels.get(APPROVED).id, ...LABEL });
  assert.ok(f.calls.includes("POST labels"));
  f.labels.set(APPROVED, { ...f.labels.get(APPROVED), color: "ffffff" });
  assert.ok(settled("", f).said.includes("label: differs. It is set otherwise."));
  f.calls.length = 0;
  f.bodies.length = 0;
  settled("apply", f);
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), [`PATCH labels/${APPROVED}`]);
  // The route names the label. The body changes its colour and its description, and never its name.
  assert.deepEqual(f.bodies, [{ call: `PATCH labels/${APPROVED}`, body: { color: LABEL.color, description: LABEL.description } }]);
  assert.equal(f.labels.get(APPROVED).color, LABEL.color);
  assert.equal(f.labels.get("block").color, "1d76db", "another label is left as it is");
});

test("how a pull request lands is a setting: squashed and never rebased, with the message of its commits", () => {
  const all = wanted(15368);
  const merges = all.find((item) => item.name === "merges");
  assert.deepEqual(merges.body, { allow_squash_merge: true, allow_rebase_merge: false, squash_merge_commit_title: "COMMIT_OR_PR_TITLE", squash_merge_commit_message: "COMMIT_MESSAGES" });
  // The merge queue squashes, which the repository has to allow, and it asks nobody for a message.
  const queue = all.find((item) => item.name === "queue").body.rules.find((r) => r.type === "merge_queue").parameters;
  assert.equal(queue.merge_method, "SQUASH");
  const f = forgeOf();
  assert.ok(settled("", f).said.includes("merges: differs. It is set otherwise."));
  settled("apply", f);
  assert.deepEqual(f.calls.filter((c) => c.endsWith(` ${REPOSITORY}`) && !c.startsWith("GET ")), [`PATCH ${REPOSITORY}`], "the repository is changed, and not replaced");
  assert.deepEqual(f.repository(), { name: "a-repository", default_branch: "main", ...merges.body });
  f.calls.length = 0;
  assert.ok(settled("apply", f).said.includes("merges: as wanted."));
  assert.deepEqual(f.calls.filter((c) => c.endsWith(` ${REPOSITORY}`) && !c.startsWith("GET ")), []);
});

test("what was set before the forge refuses is said, and nothing after it is set", () => {
  const forge = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push", "owners.yml pull_request_target", "owners.yml merge_group"] });
  const gh = (method, route, body) => {
    if (method === "POST" && route === "actions/policies") throw Object.assign(new Error("refused"), { stderr: "gh: Validation Failed (HTTP 422)" });
    return forge.gh(method, route, body);
  };
  const said = [];
  assert.throws(() => settle("apply", gh, (line) => said.push(line)), (e) => /HTTP 422/.test(e.stderr));
  assert.deepEqual(said, ["actions: set.", "actions, the list: set.", "token: set.", "forks: set."]);
  assert.equal(forge.lists.rulesets.length, 0, "no ruleset is reached");
  assert.equal(forge.labels.has(APPROVED), false);
});

test("the checks that the merge queue requires are jobs of the workflows, and the policy names the workflow of the gate", () => {
  const jobNames = (file) => [...fs.readFileSync(path.join(root, ".github", "workflows", file), "utf8").matchAll(/^ {4}name: (.+)$/gm)].map((m) => m[1]);
  assert.deepEqual(REQUIRED, ["ownership", "checks"]);
  assert.ok(jobNames("owners.yml").includes(CHECK), "the ownership check is a job of owners.yml");
  assert.ok(jobNames("ci.yml").includes("checks"), "and `checks` is a job of ci.yml");
  assert.ok(!jobNames("ci.yml").includes(CHECK) && !jobNames("nightly.yml").includes(CHECK), "no other workflow has a job named like the ownership check");
  assert.ok(fs.existsSync(path.join(root, WORKFLOW)));
  const owners = fs.readFileSync(path.join(root, WORKFLOW), "utf8");
  // The gate runs from the main branch and holds no credentials after the checkout.
  assert.match(owners, /^ {2}pull_request_target:/m);
  assert.match(owners, /^ {2}merge_group:/m);
  assert.match(owners, /ref: \$\{\{ github\.event\.repository\.default_branch \}\}/);
  assert.match(owners, /persist-credentials: false/);
  assert.match(owners, /^permissions: \{\}$/m);
  // The check runs again on an edit of the pull request: the failure text and the docs rely on it.
  assert.match(owners, /^ {2}pull_request_target:.*\r?\n {4}types: \[opened, edited, reopened, synchronize\]\r?$/m);
  // The job reads and writes nothing: the three rights it reads with, and no other.
  const rights = owners.match(/^ {4}permissions:\r?\n((?: {6}\S.*\r?\n)+)/m);
  assert.ok(rights, "the job `ownership` names its rights");
  const lines = rights[1].split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
  assert.deepEqual(lines.map((l) => l.replace(/\s*#.*$/, "")), ["contents: read", "issues: read", "pull-requests: read"]);
  for (const l of lines) assert.match(l, / # \S/, `${l} says why`);
  assert.equal((owners.match(/^ {4}permissions:/gm) || []).length, 1, "one job, with one list of rights");
  // Every action of every workflow is named by a commit.
  for (const file of ["ci.yml", "owners.yml", "nightly.yml"]) for (const m of fs.readFileSync(path.join(root, ".github", "workflows", file), "utf8").matchAll(/^\s*uses: (\S+)/gm)) assert.match(m[1], /^[\w.-]+\/[\w.-]+@[0-9a-f]{40}$/, `${file}: ${m[1]}`);
});
