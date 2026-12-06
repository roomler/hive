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
import { affected, flagsOf, docFlagsOf } from "./crates.mjs";
import { commands, nothingToMeasure, cover } from "./cover.mjs";
import { parseLcov, writeLcov, relative, byCrate, parseFloors, hold } from "./coverage.mjs";
import { namesOf, ticketFits, runOf } from "./gate.mjs";
import { CHECK, WORKFLOW, sort, verdict } from "./genuine.mjs";
import { REQUIRED, wanted, holds, waitsFor, settle } from "./settings.mjs";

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
  assert.equal(run("merge_group", { merge_group: { base_sha: base, head_sha: git("rev-parse", "HEAD") } }).out, "rust=all\nui=true\ndeps=false\nheavy=true\n");
  assert.equal(run("merge_group", { merge_group: { base_sha: head } }).out, "rust=all\nui=true\ndeps=true\nheavy=true\n", "the commit does not stand on the tip that the event names");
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

// ---- the gate

const TICKETS = { B01: { number: 1 }, B02: { number: 2 }, B03: { number: 3 } };
const ticket = (over = {}) => ({ state: "open", labels: [{ name: "block" }], body: "", ...over });
const change = (inTheNameOf) => ticket({ labels: [{ name: "contract-change" }], body: `### Asked for by\n\nB02\n\n### Made in the name of\n\n${inTheNameOf}\n\n### What changes\n\nThe ownership map\n` });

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

test("the ticket stands behind a change of the block: its own open ticket, or an open contract change in its name", () => {
  assert.deepEqual(ticketFits("B02", 2, ticket(), TICKETS), []);
  assert.deepEqual(ticketFits("B01", 71, change("B01"), TICKETS), []);
  assert.match(ticketFits("B02", 2, ticket({ state: "closed" }), TICKETS)[0], /^Ticket #2 is closed\./);
  assert.match(ticketFits("B01", 71, change("B01") && { ...change("B01"), state: "closed" }, TICKETS)[0], /^Ticket #71 is closed\./);
  assert.deepEqual(ticketFits("B02", 3, ticket(), TICKETS), ["#3 is not the ticket of B02, which is #2, and it is no contract-change ticket."]);
  assert.deepEqual(ticketFits("B03", 71, change("B01"), TICKETS), ["The contract change #71 is made in the name of B01, and the pull request names B03."]);
  assert.deepEqual(ticketFits("B03", 71, ticket({ labels: ["contract-change"], body: "No headings at all." }), TICKETS), ["The contract change #71 is made in the name of no block that can be read, and the pull request names B03."]);
  // The name of the block stands on a line of its own under the heading. A longer line is another answer.
  assert.equal(ticketFits("B01", 71, change("B01 or B03"), TICKETS).length, 1);
  assert.deepEqual(ticketFits("B02", 9, null, TICKETS), ["Ticket #9 does not exist in this repository."]);
  assert.deepEqual(ticketFits("B02", 72, ticket({ pull_request: {} }), TICKETS), ["#72 is a pull request. The `Ticket:` line names a ticket."]);
});

test("a run names its pull request: by the event, and in the merge queue by the branch of the queue", () => {
  assert.deepEqual(runOf("pull_request_target", { pull_request: { number: 7, head: { sha: "h" }, base: { ref: "main", sha: "old" } } }), { number: 7, head: "h", base: null, baseRef: "main" });
  assert.deepEqual(runOf("merge_group", { merge_group: { head_ref: "refs/heads/gh-readonly-queue/main/pr-72-0123abc", head_sha: "h", base_sha: "b" } }), { number: 72, head: "h", base: "b", baseRef: null });
  assert.deepEqual(runOf("merge_group", { merge_group: { head_ref: "refs/heads/gh-readonly-queue/release/1.x/pr-5-ffff", head_sha: "h", base_sha: "b" } }).number, 5);
  assert.equal(runOf("merge_group", { merge_group: { head_ref: "refs/heads/some-branch", head_sha: "h", base_sha: "b" } }), null);
  assert.equal(runOf("push", {}), null);
  assert.equal(runOf("pull_request_target", {}), null);
});

// The gate from end to end, without the forge: a copy of this repository stands in for the checkout
// of the main branch, a bare repository for the remote, and a server on this machine for the
// tracker. `propose` makes a pull request of a commit and returns what the gate says to it.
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
  const tickets = JSON.parse(fs.readFileSync(path.join(trusted, "plan", "tickets.json"), "utf8")).tickets;
  const pulls = new Map();
  const asked = [];
  const server = http.createServer((req, res) => {
    asked.push(`${req.headers.authorization} ${req.url}`);
    const pull = req.url.match(/^\/repos\/o\/r\/pulls\/(\d+)$/);
    const issue = req.url.match(/^\/repos\/o\/r\/issues\/(\d+)$/);
    const answer = pull ? pulls.get(Number(pull[1])) : issue && Object.values(tickets).some((x) => x.number === Number(issue[1])) ? ticket() : null;
    res.writeHead(answer ? 200 : 404, { "content-type": "application/json" }).end(JSON.stringify(answer || { message: "Not Found" }));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => server.close());
  let next = 7;
  // The main branch of the remote follows that of the checkout, as it does after a merge.
  const land = () => git("push", "--quiet", "--force", pathToFileURL(remote).href, "main:main");
  const propose = (head, body) => {
    const number = next++;
    git("push", "--quiet", pathToFileURL(remote).href, `${head}:refs/pull/${number}/head`);
    pulls.set(number, { number, body, base: { ref: "main" }, head: { sha: head } });
    const eventPath = path.join(dir, `event-${number}.json`);
    fs.writeFileSync(eventPath, JSON.stringify({ pull_request: { number, head: { sha: head }, base: { ref: "main" } } }));
    return new Promise((done) => {
      const env = { ...process.env, GITHUB_EVENT_NAME: "pull_request_target", GITHUB_EVENT_PATH: eventPath, GITHUB_REPOSITORY: "o/r", GITHUB_TOKEN: "t0ken", GITHUB_API_URL: `http://127.0.0.1:${server.address().port}`, GITHUB_SERVER_URL: pathToFileURL(path.join(dir, "srv")).href, GITHUB_STEP_SUMMARY: "" };
      const child = spawn(process.execPath, [path.join(trusted, "tools", "ci", "gate.mjs")], { env });
      let out = "";
      child.stdout.on("data", (d) => (out += d));
      child.stderr.on("data", (d) => (out += d));
      child.on("close", (status) => done({ status, out, number }));
    });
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
  const named = (block) => `Block: ${block}\nTicket: #${tickets[block].number}\n`;
  return { trusted, git, tickets, asked, propose, commit, land, named };
}

test("the gate fetches a change as data and holds it against the map, in the name of the block that the pull request names", async (t) => {
  const f = await forge(t);
  const head = f.commit("change", "main", { "crates/hive-core/src/extra/mod.rs": "// A module of B03.\n" });

  const own = await f.propose(head, f.named("B03"));
  assert.equal(own.status, 0, own.out);
  assert.match(own.out, /^Pull request #7, to be merged into `main`\.\nIt names block B03 and ticket #\d+, and the ticket stands behind a change of that block\.\n/);
  assert.match(own.out, /1 path\. 1 its own/);
  assert.ok(f.asked.every((a) => a.startsWith("Bearer t0ken ")), "the tracker is asked with the token of the run");
  assert.ok(!own.out.includes("t0ken"), "and the token is not shown");

  const other = await f.propose(head, f.named("B04"));
  assert.equal(other.status, 1, other.out);
  assert.match(other.out, /crates\/hive-core\/src\/extra\/mod\.rs/);

  const unnamed = await f.propose(head, "A change without the two lines.\n");
  assert.equal(unnamed.status, 1, unnamed.out);
  assert.match(unnamed.out, /The pull request has no line `Block:`/);

  const wrongTicket = await f.propose(head, `Block: B03\nTicket: #${f.tickets.B04.number}\n`);
  assert.equal(wrongTicket.status, 1, wrongTicket.out);
  assert.match(wrongTicket.out, /is not the ticket of B03/);

  const noTicket = await f.propose(head, "Block: B03\nTicket: #99999\n");
  assert.equal(noTicket.status, 1, noTicket.out);
  assert.match(noTicket.out, /Ticket #99999 does not exist in this repository\./);

  // The change is data in the trusted checkout: its commit is there, and no file of it is checked out.
  assert.equal(f.git("rev-parse", "refs/gate/head"), head);
  assert.equal(f.git("rev-parse", "--abbrev-ref", "HEAD"), "main");
  assert.equal(fs.existsSync(path.join(f.trusted, "crates", "hive-core", "src", "extra")), false);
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

const check = (suite, over = {}) => ({ name: CHECK, status: "completed", conclusion: "success", started_at: "2026-12-06T10:00:00Z", check_suite: { id: suite }, ...over });
const GENUINE = { event: "pull_request_target", path: WORKFLOW, html_url: "https://example.invalid/runs/1" };
const COPY = { event: "pull_request", path: ".github/workflows/ci.yml", html_url: "https://example.invalid/runs/2" };

test("the answer of the ownership check is read from its own run, and a job of the same name elsewhere is no answer", () => {
  const passed = verdict(sort([check(1)], new Map([[1, GENUINE]])));
  assert.deepEqual(passed, { ok: true, text: ["The ownership check passed: https://example.invalid/runs/1"] });
  // The genuine run failed, and a job of that name in the change's own workflow is green.
  const forged = verdict(sort([check(1, { conclusion: "failure" }), check(2)], new Map([[1, GENUINE], [2, COPY]])));
  assert.equal(forged.ok, false);
  assert.deepEqual(forged.text, ["The ownership check did not pass, it ended as failure: https://example.invalid/runs/1", "A job named `ownership` also ran in .github/workflows/ci.yml on pull_request. It is no answer of the ownership check."]);
  // The genuine run was removed, and only the copy is left.
  const removed = verdict(sort([check(2)], new Map([[2, COPY]])));
  assert.equal(removed.ok, false);
  assert.match(removed.text[0], /^No run of \.github\/workflows\/owners\.yml on pull_request_target has answered/);
  // The same file on another event is the copy of a change, as GitHub runs it from the branch.
  assert.equal(verdict(sort([check(3)], new Map([[3, { ...GENUINE, event: "pull_request" }]]))).ok, false);
  assert.equal(verdict(sort([check(4)], new Map())).ok, false, "a run that cannot be read is no answer");
  assert.equal(verdict(sort([check(1, { status: "in_progress", conclusion: null })], new Map([[1, GENUINE]]))).ok, false);
  // After the text of the pull request was edited there are two genuine runs, and the last one counts.
  const edited = sort([check(1, { conclusion: "failure" }), check(5, { started_at: "2026-12-06T11:00:00Z" })], new Map([[1, GENUINE], [5, { ...GENUINE, path: `${WORKFLOW}@refs/heads/main` }]]));
  assert.equal(verdict(edited).ok, true);
  assert.equal(verdict(sort([{ ...check(1), name: "checks" }], new Map([[1, GENUINE]]))).ok, false);
});

test("a setting is as wanted where it holds every wanted value, whatever else the forge adds to it", () => {
  const [, , token, , policy, ruleset] = wanted(15368);
  assert.equal(holds({ default_workflow_permissions: "read", can_approve_pull_request_reviews: false, extra: 1 }, token.body), true);
  assert.equal(holds({ default_workflow_permissions: "write", can_approve_pull_request_reviews: false }, token.body), false);
  assert.equal(holds(null, token.body), false);
  const there = JSON.parse(JSON.stringify({ id: 7, created_at: "x", ...ruleset.body }));
  there.rules.reverse();
  there.rules.forEach((r) => (r.ruleset_id = 7));
  assert.equal(holds(there, ruleset.body), true, "the order of the rules is no difference");
  there.rules.find((r) => r.type === "required_status_checks").parameters.required_status_checks.pop();
  assert.equal(holds(there, ruleset.body), false, "a required check is missing");
  const loose = JSON.parse(JSON.stringify(policy.body));
  loose.conditions.workflow_path.include.push(".github/workflows/ci.yml");
  assert.equal(holds(loose, policy.body), false, "the policy allows the event for one workflow more");
});

// A forge in memory, with the routes that the settings script asks: what is set once, the lists of
// policies and rulesets, the files of the main branch, and the runs that passed.
function forgeOf({ files = [], passed = [] } = {}) {
  const single = new Map([
    ["actions/permissions", { enabled: true, allowed_actions: "all", sha_pinning_required: false }],
    ["actions/permissions/workflow", { default_workflow_permissions: "write", can_approve_pull_request_reviews: true }],
    ["actions/permissions/fork-pr-contributor-approval", { approval_policy: "first_time_contributors" }],
  ]);
  const chosen = "actions/permissions/selected-actions";
  const lists = { "actions/policies": [], rulesets: [] };
  const calls = [];
  let next = 100;
  const refuse = (code) => {
    throw Object.assign(new Error("refused"), { stderr: `gh: Refused (HTTP ${code})` });
  };
  const gh = (method, route, body) => {
    calls.push(`${method} ${route}`);
    if (route === "/apps/github-actions") return { id: 15368 };
    const file = route.match(/^contents\/(.+)$/);
    if (file) return files.includes(file[1]) ? { path: file[1] } : refuse(404);
    const runs = route.match(/^actions\/workflows\/([^/]+)\/runs\?event=([a-z_]+)&status=success&per_page=1$/);
    if (runs) return { total_count: passed.includes(`${runs[1]} ${runs[2]}`) ? 1 : 0, workflow_runs: [] };
    // The forge has no list of chosen actions while every action is allowed.
    if (route === chosen && single.get("actions/permissions").allowed_actions !== "selected") refuse(409);
    if (route === chosen && !single.has(chosen)) single.set(chosen, { github_owned_allowed: false, verified_allowed: false, patterns_allowed: [] });
    if (single.has(route)) {
      if (method === "PUT") single.set(route, { ...single.get(route), ...body });
      return method === "PUT" ? null : single.get(route);
    }
    const [, name, id] = route.match(/^(actions\/policies|rulesets)(?:\/(\d+))?$/) || refuse(404);
    const list = lists[name];
    if (method === "GET" && !id) return name === "rulesets" ? list.map((x) => ({ id: x.id, name: x.name })) : { policies: list };
    if (method === "POST") {
      list.push({ id: next++, ...body });
      return list.at(-1);
    }
    const at = list.findIndex((x) => String(x.id) === id);
    if (at < 0) refuse(404);
    if (method === "PUT") list[at] = { ...list[at], ...body };
    return list[at];
  };
  return { gh, calls, lists };
}

test("the ruleset waits until both required checks have passed on the runners, and it alone waits", () => {
  assert.deepEqual(waitsFor({ onMain: false, ownership: false, checks: false }), ["the workflows are not on the main branch yet"]);
  assert.deepEqual(waitsFor({ onMain: true, ownership: false, checks: true }), ["the ownership check has not passed on a pull request yet"]);
  assert.deepEqual(waitsFor({ onMain: true, ownership: true, checks: false }), ["`checks` has not passed on the main branch yet"]);
  assert.deepEqual(waitsFor({ onMain: true, ownership: true, checks: true }), []);
  // The settings before it are what lets the ownership check run at all, so they are set at once.
  assert.deepEqual(wanted(15368).filter((item) => item.afterProof).map((item) => item.name), ["ruleset"]);
  assert.equal(wanted(15368).at(-1).name, "ruleset", "and it is set last");
});

test("the settings are set in two steps, and the ruleset can be switched off and on again", () => {
  const said = [];
  const say = (line) => said.push(line);
  const workflows = [WORKFLOW, ".github/workflows/ci.yml"];

  // Nothing is merged yet. A read sets nothing and lists six differences.
  const before = forgeOf();
  assert.equal(settle("", before.gh, say), 1);
  assert.ok(before.calls.every((c) => c.startsWith("GET ")), "a read asks, and sets nothing");
  assert.ok(said.includes("ruleset: differs. It is not set. It waits: the workflows are not on the main branch yet."), said.join("\n"));
  assert.equal(said.at(-1), "6 settings differ from what tools/ci/settings.mjs says. `node tools/ci/settings.mjs --apply` sets them, and that is the person's step.");

  // The workflows are merged. The first --apply sets all but the ruleset, which waits for its proof.
  const merged = forgeOf({ files: workflows });
  said.length = 0;
  assert.equal(settle("apply", merged.gh, say), 1);
  assert.deepEqual(said.slice(0, 5), ["actions: set.", "actions, the list: set.", "token: set.", "forks: set.", "policy: set."]);
  assert.match(said[5], /^ruleset: not set\. It waits: the ownership check has not passed on a pull request yet, and `checks` has not passed on the main branch yet\. A required check that cannot pass would stop every merge/);
  assert.equal(said.at(-1), "1 setting differs from what tools/ci/settings.mjs says.");
  assert.equal(merged.lists.rulesets.length, 0);
  assert.equal(merged.lists["actions/policies"].length, 1);

  // Both checks have passed once. Now the ruleset is set, and a read after it agrees.
  const proven = forgeOf({ files: workflows, passed: ["owners.yml pull_request_target", "ci.yml push"] });
  said.length = 0;
  assert.equal(settle("apply", proven.gh, say), 0);
  assert.equal(said.at(-1), "Every setting is as tools/ci/settings.mjs says.");
  assert.equal(proven.lists.rulesets.length, 1);
  said.length = 0;
  assert.equal(settle("", proven.gh, say), 0);
  assert.deepEqual(said.slice(0, 6), ["actions: as wanted.", "actions, the list: as wanted.", "token: as wanted.", "forks: as wanted.", "policy: as wanted.", "ruleset: as wanted."]);

  // The way out: --suspend switches the ruleset off and touches nothing else.
  proven.calls.length = 0;
  said.length = 0;
  assert.equal(settle("suspend", proven.gh, say), 0);
  const [ruleset] = proven.lists.rulesets;
  assert.equal(proven.lists.rulesets[0].enforcement, "disabled");
  assert.deepEqual(proven.calls.filter((c) => !c.startsWith("GET ")), [`PUT rulesets/${ruleset.id}`]);
  assert.match(said[0], /^The ruleset "The main branch" is switched off\./);
  said.length = 0;
  assert.equal(settle("", proven.gh, say), 1);
  assert.ok(said.includes("ruleset: differs. It is switched off."), said.join("\n"));
  // And --apply switches it on again, as the same ruleset.
  assert.equal(settle("apply", proven.gh, say), 0);
  assert.equal(proven.lists.rulesets.length, 1);
  assert.equal(proven.lists.rulesets[0].enforcement, "active");
  // Where there is no ruleset, that is said.
  said.length = 0;
  assert.equal(settle("suspend", forgeOf().gh, say), 0);
  assert.match(said[0], /^There is no ruleset named "The main branch"\. Nothing holds the main branch\.$/);
});

test("what was set before the forge refuses is said, and nothing after it is set", () => {
  const forge = forgeOf({ files: [WORKFLOW, ".github/workflows/ci.yml"], passed: ["owners.yml pull_request_target", "ci.yml push"] });
  const gh = (method, route, body) => {
    if (method === "POST" && route === "actions/policies") throw Object.assign(new Error("refused"), { stderr: "gh: Validation Failed (HTTP 422)" });
    return forge.gh(method, route, body);
  };
  const said = [];
  assert.throws(() => settle("apply", gh, (line) => said.push(line)), (e) => /HTTP 422/.test(e.stderr));
  assert.deepEqual(said, ["actions: set.", "actions, the list: set.", "token: set.", "forks: set."]);
  assert.equal(forge.lists.rulesets.length, 0, "the ruleset is not reached");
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
  assert.match(owners, /ref: \$\{\{ github\.event\.repository\.default_branch \}\}/);
  assert.match(owners, /persist-credentials: false/);
  assert.match(owners, /^permissions: \{\}$/m);
  // Every action of every workflow is named by a commit.
  for (const file of ["ci.yml", "owners.yml", "nightly.yml"]) for (const m of fs.readFileSync(path.join(root, ".github", "workflows", file), "utf8").matchAll(/^\s*uses: (\S+)/gm)) assert.match(m[1], /^[\w.-]+\/[\w.-]+@[0-9a-f]{40}$/, `${file}: ${m[1]}`);
});
