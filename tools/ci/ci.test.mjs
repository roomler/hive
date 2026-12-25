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
import { scopeOf, decide, outputOf, macosOf, foundOnMacos, askQueue, pagesRead, sourcesIn, main as scopeMain, CI_WORKFLOW, MACOS_BUILDS, MACOS_UI, MACOS_PLAN, RESTORED_WHOLE, FORGE_LIMIT_MS } from "./scope.mjs";
import { KEPT, profilesOf, prefixOf } from "./kept.mjs";
import { affected, flagsOf, docFlagsOf, misplaced, PROGRAMS, PARTS, HIVE_PART, partOf, NONE } from "./crates.mjs";
import { commands, nothingToMeasure, warnings, cover, told, annotation, read, testedOf, programs, PROGRAM_VARS } from "./cover.mjs";
import { parseLcov, writeLcov, relative, byCrate, parseFloors, hold, outOfScope, untested } from "./coverage.mjs";
import { APPROVED, MOVED, GONE, WRITERS, PERSON, FETCH_TRIES, NETWORK, namesOf, textOf, ticketFits, authorToAsk, fromHere, runOf, judgedLine, statusOf, onNetwork, fetchTried, unfetched } from "./gate.mjs";
import { LEDGER, GOLDEN, SCHEMA, DOCUMENT, FORMATS } from "./frozen.mjs";
import { CHECK, WORKFLOW, EVENT, ESCAPES, ENQUEUE, QUEUE, USAGE, newest, judgedIn, verdict, genuine, askers, main as genuineMain } from "./genuine.mjs";
import { REQUIRED, LABEL, PAGE, HISTORY, RELEASE, TAGGERS, wanted, holds, requiredIn, stageOf, settle } from "./settings.mjs";
import { NEXT as TWIN_NEXT, kindOf, docsOf, compare, problemsOf, check as checkTwins } from "./twins.mjs";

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
    // Nor does one take a path of the file system from the `pathname` of a URL, which keeps a space
    // and a letter outside ASCII encoded. `fileURLToPath` reads them, and a URL can be read as it is.
    assert.doesNotMatch(text, /\.pathname\b/, name);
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

/** The files that git tracks under a folder of the checkout, outside node_modules, that a pattern of
 * `node --test` matches from that folder. */
const trackedTests = (folder, pattern) =>
  execFileSync("git", ["ls-files", "-z", "--", folder], { cwd: root, encoding: "utf8" })
    .split("\0")
    .filter(Boolean)
    .map((file) => path.posix.relative(folder, file))
    .filter((file) => !file.split("/").includes("node_modules") && path.posix.matchesGlob(file, pattern));

/** A text as a pattern that matches that text alone: each character that a pattern reads as syntax,
 * the backslash among them, is escaped. */
const literal = (text) => text.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&");

/** A recipe in the text of a justfile: the folder that it runs in, the text of its body, and the
 * lines of its body without their indentation. `head` is the start of its line, as `ui` or
 * `ui-ends $HIVE_ENGINE`. */
const recipeIn = (justfile, head, name) => {
  const recipe = justfile.match(new RegExp(`^((?:\\[.*\\]\\r?\\n)*)${literal(head)}:.*\\r?\\n((?:[ \\t]+\\S.*(?:\\r?\\n|$))+)`, "m"));
  assert.ok(recipe, `the justfile has a recipe \`${name}\``);
  const folder = /^\[working-directory\("([^"]+)"\)\]\r?$/m.exec(recipe[1])?.[1] ?? ".";
  return { folder, body: recipe[2], lines: recipe[2].split(/\r?\n/).map((l) => l.trim()).filter(Boolean) };
};

/** The runs of the tests of a recipe in the text of a justfile (`recipeIn`): where each stands among
 * the lines of the recipe, and the pattern of each. The recipe runs them `times` times, which `count`
 * says in words. A line of the recipe that names `--test` is a run of node itself, `node` or `@node`
 * after its indentation: a comment, a line that gives the words to another program, and a line with
 * the mark `-`, which lets a failure pass, run no test, and the recipe fails with them. A flag of node
 * may stand between `--test` and the pattern. */
const recipeRuns = (justfile, head, name, times, count) => {
  const { folder, body, lines } = recipeIn(justfile, head, name);
  const at = lines.flatMap((l, i) => (/\s--test(\s|$)/.test(l) ? [i] : []));
  for (const i of at) assert.match(lines[i], /^@?node\s/, `the recipe ${name} names --test on a line that is no run of node itself: ${lines[i]}`);
  assert.ok(at.length === times, `the recipe ${name} runs the tests ${count}: ${body}`);
  const patterns = at.map((i) => {
    const pattern = /\s--test(?:\s+--[\w-]+(?:=\S+)?)*\s+"([^"]+)"$/.exec(lines[i])?.[1];
    assert.ok(pattern, `the recipe ${name} names the tests by one quoted pattern: ${lines[i]}`);
    return pattern;
  });
  return { folder, body, lines, at, patterns };
};

/** The folder and the pattern of the one run of the tests of a recipe (`recipeRuns`). */
const recipeTests = (justfile, head, name) => {
  const { folder, patterns } = recipeRuns(justfile, head, name, 1, "once");
  return { folder, pattern: patterns[0] };
};

/** The folder of the recipe `ui` of the text of a justfile, and the patterns of its two runs of the
 * tests of the web UI (`recipeRuns`): `code`, the tests of the code, which run before the build, and
 * `built`, the tests of the build, which read what it wrote in ui/dist and run after it. */
const uiTestRuns = (justfile) => {
  const { folder, body, lines, at, patterns } = recipeRuns(justfile, "ui", "ui", 2, "twice, those of the code and those of the build");
  const [code, built] = patterns;
  const build = lines.findIndex((l) => /^@?node\s+node_modules\/vite\/bin\/vite\.js\s+build$/.test(l));
  assert.ok(build >= 0 && at[0] < build && at[1] > build, `the recipe ui runs the tests of the code before the build, and the tests of the build after it: ${body}`);
  return { folder, code, built };
};

/** The justfile of the checkout. */
const readJustfile = () => fs.readFileSync(path.join(root, "justfile"), "utf8");

// Node ends a run of tests with success where its pattern matches no file, so the step of the tests
// of the web UI would stay green with none run if they moved. The pattern of the tests of the code,
// read from the folder that the recipe runs in, matches a test that git tracks. The tests of the
// build have a pattern of their own, which may match none yet: a tab adds one where it needs its
// build. Each test runs once, in one of the two runs, and a test of the build in the run after it.
test("`just ui` runs the tests of the web UI by a pattern that matches a file that git tracks, and the tests of the build by a pattern of their own", () => {
  const { folder, code, built } = uiTestRuns(readJustfile());
  assert.notDeepEqual(trackedTests(folder, code), [], `the pattern ${code} of the recipe ui matches no file that git tracks under ${folder}/`);
  // A pattern of a folder that is not there matches nothing, which is what the test holds against.
  assert.deepEqual(trackedTests(folder, "nothere/**/*.test.ts"), []);
  for (const file of trackedTests(folder, code)) assert.ok(!path.posix.matchesGlob(file, built), `${folder}/${file} is run by both patterns of the recipe ui, ${code} and ${built}`);
  for (const file of trackedTests(folder, built)) assert.ok(!path.posix.matchesGlob(file, code), `${folder}/${file} is run by both patterns of the recipe ui, ${code} and ${built}`);
  // The test of the build of the graph tab of B18, and a test of the code of the same name.
  assert.ok(path.posix.matchesGlob("tests/graph/budget.built.ts", built), `the pattern ${built} of the tests of the build does not run tests/graph/budget.built.ts`);
  assert.ok(!path.posix.matchesGlob("tests/graph/budget.built.ts", code), `the pattern ${code} of the tests of the code runs tests/graph/budget.built.ts before the build`);
  assert.ok(!path.posix.matchesGlob("tests/graph/budget.test.ts", built), `the pattern ${built} of the tests of the build runs tests/graph/budget.test.ts`);
});

test("a line of the recipe ui that names the tests counts only where it runs node itself, and the tests of the build run after the build", () => {
  const run = 'node --import ./tests/kit/setup.ts --test "tests/**/*.test.ts"';
  const built = 'node --import ./tests/kit/setup.ts --test "tests/**/*.built.ts"';
  const recipeOf = (before, after = [built]) => ['[working-directory("ui")]', "ui:", "    node src/api/generate/main.ts", ...before.map((line) => `    ${line}`), "    node node_modules/vite/bin/vite.js build", ...after.map((line) => `    ${line}`), ""].join("\n");
  const want = { folder: "ui", code: "tests/**/*.test.ts", built: "tests/**/*.built.ts" };
  assert.deepEqual(uiTestRuns(recipeOf([run])), want);
  assert.deepEqual(uiTestRuns(recipeOf([`@${run}`], [`@${built}`])), want);
  assert.deepEqual(uiTestRuns(recipeOf([run]).replace(/\n/g, "\r\n")), want);
  for (const line of [`# ${run}`, `echo ${run}`, `-${run}`, `-@${run}`, `@-${run}`, `just-node ${run}`]) {
    assert.throws(() => uiTestRuns(recipeOf([line])), { message: `the recipe ui names --test on a line that is no run of node itself: ${line}` }, line);
    assert.throws(() => uiTestRuns(recipeOf([line, run])), { message: `the recipe ui names --test on a line that is no run of node itself: ${line}` }, `${line} beside the run`);
  }
  for (const line of [`-${built}`, `echo ${built}`]) assert.throws(() => uiTestRuns(recipeOf([run], [line])), { message: `the recipe ui names --test on a line that is no run of node itself: ${line}` }, line);
  for (const [before, after] of [[[], [built]], [[run], []], [[run, run], [built]], [[run], [built, built]]]) {
    assert.throws(() => uiTestRuns(recipeOf(before, after)), { message: `the recipe ui runs the tests twice, those of the code and those of the build: ${recipeOf(before, after).split("ui:\n")[1]}` }, [...before, "build", ...after].join(", "));
  }
  for (const [before, after] of [[[run, built], []], [[], [run, built]]]) {
    assert.throws(() => uiTestRuns(recipeOf(before, after)), { message: `the recipe ui runs the tests of the code before the build, and the tests of the build after it: ${recipeOf(before, after).split("ui:\n")[1]}` }, [...before, "build", ...after].join(", "));
  }
  const unbuilt = recipeOf([run]).replace("    node node_modules/vite/bin/vite.js build\n", "");
  assert.throws(() => uiTestRuns(unbuilt), { message: `the recipe ui runs the tests of the code before the build, and the tests of the build after it: ${unbuilt.split("ui:\n")[1]}` });
  // A flag of node between --test and the pattern is read past, as the recipe ui-ends gives one.
  assert.deepEqual(uiTestRuns(recipeOf(['node --test --test-isolation=none "tests/**/*.test.ts"'])), want);
});

// The flows in a browser run by a pattern of their own, which the patterns of the tests leave out, so
// that `just ui` starts no browser. Node passes a run of flows with no flow as it passes one of tests.
test("`just ui-ends` runs the flows of the web UI by a pattern that matches a file that git tracks, and no test of `just ui`", () => {
  const { folder, pattern } = recipeTests(readJustfile(), "ui-ends $HIVE_ENGINE", "ui-ends");
  const { folder: testsFolder, code, built } = uiTestRuns(readJustfile());
  assert.equal(folder, testsFolder, "both recipes run in the folder of the web UI");
  const flows = trackedTests(folder, pattern);
  assert.notDeepEqual(flows, [], `the pattern ${pattern} of the recipe ui-ends matches no file that git tracks under ${folder}/`);
  for (const tests of [code, built]) {
    for (const flow of flows) assert.ok(!path.posix.matchesGlob(flow, tests), `${flow} is a flow, and \`just ui\` runs it as a test`);
    for (const test of trackedTests(folder, tests)) assert.ok(!path.posix.matchesGlob(test, pattern), `${test} is a test, and \`just ui-ends\` runs it as a flow`);
  }
});

// The tests of the Cockpit render its panels from answers of the mock that are recorded in the
// checkout, so a change to the mock or to the golden logs leaves them stale while `just ui` passes.
// The recipe of the flows, which builds the mock, holds them to it: after the build and before the
// flows, by a run of node itself, which a comment, another program or the mark `-` is not.
test("`just ui-ends` checks the recorded answers of the Cockpit against the mock once it has built it", () => {
  const { folder, lines } = recipeIn(readJustfile(), "ui-ends $HIVE_ENGINE", "ui-ends");
  const built = lines.findIndex((line) => /^@?cargo build\s.*\s--bin hive-mock-api(\s|$)/.test(line));
  const checked = lines.indexOf("node tests/kit/record.ts --check");
  const flows = lines.findIndex((line) => /\s--test(\s|$)/.test(line));
  assert.ok(built >= 0, `the recipe ui-ends builds the mock of the API: ${lines.join(" | ")}`);
  assert.ok(checked > built && checked < flows, `the recipe ui-ends checks the recorded answers after the build of the mock and before the flows: ${lines.join(" | ")}`);
  const program = path.posix.join(folder, "tests/kit/record.ts");
  assert.equal(execFileSync("git", ["ls-files", "--", program], { cwd: root, encoding: "utf8" }).trim(), program, "the check is a file that git tracks");
});

// ---- scope

test("a change to a crate needs that crate, and a change to its manifest has the advisories read", () => {
  assert.deepEqual(scopeOf(["crates/hive-core/src/id/mod.rs", "crates/hive-store/tests/log.rs", "crates/hive-core/src/lib.rs"]), { rust: ["hive-core", "hive-store"], ui: false, deps: false });
  assert.deepEqual(scopeOf(["crates/hive-core/Cargo.toml"]), { rust: ["hive-core"], ui: false, deps: true });
  // A page inside a crate may be the text of its documentation, so it counts as the crate.
  assert.deepEqual(scopeOf(["crates/hive-core/README.md"]).rust, ["hive-core"]);
});

test("a light change needs no heavy check, and the web UI is built for its own paths", () => {
  const light = ["docs/plan.md", "docs/later.md", "README.md", "CONTRIBUTING.md", "plan/owners.toml", "plan/blocks/0-foundations.mjs", "tools/docs-check/check.mjs", ".github/ISSUE_TEMPLATE/contract-change.yml", ".github/pull_request_template.md", "LICENSE", ".gitignore"];
  for (const path of light) assert.deepEqual(scopeOf([path]), { rust: [], ui: false, deps: false }, path);
  assert.deepEqual(outputOf(scopeOf(light)), { rust: "none", ui: "false", deps: "false", heavy: "false" });
  assert.deepEqual(outputOf(scopeOf(["ui/src/App.vue", "docs/plan.md"])), { rust: "none", ui: "true", deps: "false", heavy: "true" });
});

test("the scripts of the lanes of the night and the dictionaries of their fuzzing are light, and a path beside them is not", () => {
  const light = ["tools/nightly/lane.mjs", "tools/nightly/schema/package.json", "tools/ledger/ledger.mjs", "tools/budgets/judge.test.mjs", "fuzz/dict/hive-event.dict", "fuzz/README.md"];
  for (const path of light) assert.deepEqual(scopeOf([path]), { rust: [], ui: false, deps: false }, path);
  assert.deepEqual(outputOf(decide("pull_request", light)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "false" });
  assert.deepEqual(outputOf(decide("merge_group", light)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "true" }, "the merge queue checks a change to these paths alone in full");
  // A crate's own folder of that name is the crate, and a name that only begins alike, or a file
  // of that name beside the folder, is a path that no line names.
  assert.deepEqual(scopeOf(["crates/hive/tests/fuzz/main.rs"]).rust, ["hive"]);
  assert.deepEqual(scopeOf(["crates/hive-testkit/src/nightly/mod.rs"]).rust, ["hive-testkit"]);
  for (const path of ["tools/nightly.mjs", "tools/nightly-old/lane.mjs", "tools/ledgers/ledger.mjs", "tools/budget/judge.mjs", "fuzz", "fuzzing/dict/a.dict"]) assert.equal(scopeOf([path]).rust, "all", path);
});

test("a change to the document of the API needs its crate and the web UI, whose types are made from it", () => {
  assert.deepEqual(scopeOf(["crates/hive-api/openapi.json"]), { rust: ["hive-api"], ui: true, deps: false });
  assert.deepEqual(outputOf(decide("pull_request", ["crates/hive-api/openapi.json"])), { rust: "hive-api", ui: "true", deps: "false", heavy: "true", macos: "false" });
  // Another file of the crate, and a file of that name in another crate, need the crate alone.
  for (const path of ["crates/hive-api/src/contract/mod.rs", "crates/hive-api/openapi.json.bak", "crates/hive-core/openapi.json", "crates/hive-api/fixtures/openapi.json"]) {
    assert.equal(scopeOf([path]).ui, false, path);
  }
});

test("a change to the mock of the API or to the golden logs of the kit needs the kit and the web UI, whose flows run on them", () => {
  for (const path of ["crates/hive-testkit/src/mock_api/serve.rs", "crates/hive-testkit/src/mock_api/program.rs", "crates/hive-testkit/logs/ep-7/views.json"]) {
    assert.deepEqual(scopeOf([path]), { rust: ["hive-testkit"], ui: true, deps: false }, path);
  }
  assert.deepEqual(outputOf(decide("pull_request", ["crates/hive-testkit/logs/ep-7/events.jsonl"])), { rust: "hive-testkit", ui: "true", deps: "false", heavy: "true", macos: "false" });
  // Another path of the kit, and a folder of the same name in another crate or deeper, need the crate alone.
  for (const path of ["crates/hive-testkit/src/scrub/mod.rs", "crates/hive-testkit/src/golden/mod.rs", "crates/hive-testkit/Cargo.toml", "crates/hive-core/src/mock_api/mod.rs", "crates/hive-core/logs/x.json", "crates/hive-testkit/src/logs/mod.rs", "crates/hive-testkit/tests/logs/a.json"]) {
    assert.equal(scopeOf([path]).ui, false, path);
  }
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

test("the workflow of a release, its scripts and what its archives hold are light, and the other workflows are not", () => {
  const light = [".github/workflows/release.yml", "tools/release/version.mjs", "tools/release/archive.test.mjs", "tools/release/fixtures/notes/plan.json", "packaging/archive/README.txt", "packaging/archive/unsigned.md"];
  for (const path of light) assert.deepEqual(scopeOf([path]), { rust: [], ui: false, deps: false }, path);
  assert.deepEqual(outputOf(decide("pull_request", light)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "false" });
  assert.deepEqual(outputOf(decide("merge_group", light)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "true" }, "the merge queue checks a change to these paths alone in full");
  // The workflows of the checks, a file beside the release workflow, a folder whose name only
  // begins alike and a file of that name at the top need everything, and so does a crate's code of
  // a release, which needs its crate.
  for (const path of [".github/workflows/ci.yml", ".github/workflows/owners.yml", ".github/workflows/nightly.yml", ".github/workflows/release.yaml", ".github/workflows/release.yml.orig", ".github/workflows/x/release.yml", "tools/releases/version.mjs", "tools/release.mjs", "packaging", "packagings/archive/README.txt"]) assert.equal(scopeOf([path]).rust, "all", path);
  assert.deepEqual(scopeOf(["crates/hive/src/setup/mod.rs", "packaging/archive/README.txt"]).rust, ["hive"]);
});

test("a pull request is checked by its paths, the merge queue in full, and anything else in full as well", () => {
  const crate = ["crates/hive-core/src/lib.rs"];
  assert.deepEqual(outputOf(decide("pull_request", crate)), { rust: "hive-core", ui: "false", deps: "false", heavy: "true", macos: "false" });
  assert.deepEqual(outputOf(decide("merge_group", crate)), { rust: "all", ui: "true", deps: "false", heavy: "true", macos: "true" });
  assert.deepEqual(outputOf(decide("merge_group", ["crates/hive-core/Cargo.toml"])).deps, "true");
  for (const [event, macos] of [["pull_request", "false"], ["merge_group", "true"]]) {
    assert.deepEqual(outputOf(decide(event, ["docs/plan.md"])), { rust: "none", ui: "false", deps: "false", heavy: "false", macos }, event);
    assert.deepEqual(outputOf(decide(event, null)), { rust: "all", ui: "true", deps: "true", heavy: "true", macos }, `${event}, with a change that could not be read`);
  }
  for (const event of ["push", "schedule", "workflow_dispatch", ""]) assert.equal(outputOf(decide(event, ["docs/plan.md"])).rust, "all", event);
});

// ---- the pages that tests read

// The pages that the tests of this repository's crates read, as the script finds them in this
// checkout. They are found once, for every test that asks.
let foundHere = null;
const readsHere = () => {
  if (!foundHere) {
    const checkout = sourcesIn(root);
    assert.ok(checkout, "tools/ci/scope.mjs, `sourcesIn` reads no source file of a crate in this checkout");
    foundHere = pagesRead(checkout.sources, checkout.files);
  }
  return foundHere;
};

// The pages that the tests of this repository read today, each with a crate whose test reads it
// and the source where that test names it. A test of hive-core also reads every page under
// docs/concepts/, one by one.
const READ_TODAY = [
  ["docs/concepts/event.md", "hive-core", "crates/hive-core/src/event/golden.rs"],
  ["docs/concepts/harness.md", "hive-adapter", "crates/hive-adapter/src/page.rs"],
  ["docs/concepts/interceptor.md", "hive-rules", "crates/hive-rules/src/contract/mod.rs"],
  ["GLOSSARY.md", "hive-core", "crates/hive-core/src/event/tests/pages.rs"],
  ["docs/architecture.md", "hive-core", "crates/hive-core/src/event/tests/pages.rs"],
];

test("a change to a page that a test of a crate reads needs that crate, for each page that the tests of this repository read today", () => {
  const reads = readsHere();
  const concepts = fs.readdirSync(path.join(root, "docs", "concepts"), { recursive: true }).map((name) => `docs/concepts/${name.split(path.sep).join("/")}`).filter((name) => name.endsWith(".md"));
  assert.ok(concepts.length > 0, "docs/concepts/ holds pages");
  // A page that a change adds to the folder is read as well.
  const walked = [...concepts, "docs/concepts/a-page-to-come.md"].map((page) => [page, "hive-core", "crates/hive-core/src/event/tests/pages.rs, which reads every page under docs/concepts/"]);
  for (const [page, crate, source] of [...READ_TODAY, ...walked]) {
    const rust = scopeOf([page], reads).rust;
    assert.ok(rust.includes(crate), `a change to ${page} alone needs ${JSON.stringify(rust)} and not ${crate}, whose test reads the page (${source}): tools/ci/scope.mjs does not find that read in the sources of the crates`);
    // Such a change is no light one: a pull request runs that crate's tests, and the merge queue
    // checks the whole workspace.
    assert.equal(outputOf(decide("pull_request", [page], null, reads)).heavy, "true", `a pull request that changes ${page} alone runs no heavy job, and a test of ${crate} reads the page`);
    assert.equal(decide("merge_group", [page], null, reads).rust, "all", `the merge queue takes a change to ${page} alone for a light one, and a test of ${crate} reads the page`);
  }
});

test("a page that no test reads stays light, and so does every other path that is light today", () => {
  const reads = readsHere();
  const light = [
    ...["docs/plan.md", "docs/later.md", "README.md", "CONTRIBUTING.md", ".github/pull_request_template.md"],
    ...["plan/owners.toml", "plan/blocks/0-foundations.mjs", "tools/docs-check/check.mjs", ".github/ISSUE_TEMPLATE/contract-change.yml", "LICENSE", ".gitignore"],
    // A page beside a folder whose pages a test reads, a page in a folder whose name begins alike,
    // and a file in that folder that is no page.
    ...["docs/concepts.md", "docs/concepts-old/event.md", "docs/concepts/diagram.svg", "docs/concepts/event.md.orig"],
  ];
  for (const path of light) {
    const scope = scopeOf([path], reads);
    assert.deepEqual(scope, { rust: [], ui: false, deps: false }, `a change to ${path} alone needs ${JSON.stringify(scope.rust)}, and no test reads it: tools/ci/scope.mjs takes it for a page that a test reads, or for one under a folder that a test reads`);
  }
  assert.deepEqual(outputOf(decide("pull_request", light, null, reads)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "false" }, "a pull request that changes these paths alone runs a heavy job");
  assert.deepEqual(outputOf(decide("merge_group", light, null, reads)), { rust: "none", ui: "false", deps: "false", heavy: "false", macos: "true" }, "the merge queue checks a change to these paths alone in full");
});

test("a test of a crate that names its page from the folder of the crate is found, in each form that the tests of this repository use", () => {
  const files = ["docs/concepts/event.md", "docs/concepts/harness.md", "docs/testing.md", "docs/plan.md", "GLOSSARY.md", "README.md", "plan/owners.toml"];
  // The pages that these sources read, each as "<path> <crate>".
  const found = (sources, paths = files) => pagesRead(Object.entries(sources), paths).map(([at, crate]) => `${at} ${crate}`);
  const lib = (crate, text) => found({ [`crates/${crate}/src/lib.rs`]: text });
  const form = (text) => `tools/ci/scope.mjs does not find the page that this source names from the folder of its crate:\n${text}`;
  // The forms of hive-core and hive-adapter, of hive-rules over two lines, and of B06's test kit.
  for (const [text, want] of [
    ['    let page =\n        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/event.md");\n', "docs/concepts/event.md"],
    ['        let page = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))\n            .join("../../docs/concepts/harness.md");\n', "docs/concepts/harness.md"],
    ['let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/testing.md");\n', "docs/testing.md"],
    ['let page = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(r"../../docs/plan.md");\n', "docs/plan.md"],
    ['let page = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(r#"../../GLOSSARY.md"#);\n', "GLOSSARY.md"],
    ['let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plan.md"));\n', "docs/plan.md"],
    // A test runs in the folder of its crate, so a path from there names the same page.
    ['let text = std::fs::read_to_string("../../README.md").unwrap();\n', "README.md"],
    // A page that the change takes away, which the checkout no longer holds.
    ['let page = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/gone.md");\n', "docs/concepts/gone.md"],
  ]) {
    assert.deepEqual(lib("hive-x", text), [`${want} hive-x`], form(text));
    assert.deepEqual(scopeOf([want], pagesRead([["crates/hive-x/src/lib.rs", text]], files)).rust, ["hive-x"], `a change to ${want} alone does not need the crate that reads it. ${form(text)}`);
  }
  // A folder named so is read page by page, also a page that the change adds there.
  const folder = 'for page in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts")).unwrap() {}\n';
  assert.deepEqual(lib("hive-x", folder), ["docs/concepts hive-x"], form(folder));
  for (const page of ["docs/concepts/event.md", "docs/concepts/new.md"]) assert.deepEqual(scopeOf([page], pagesRead([["crates/hive-x/src/lib.rs", folder]], files)).rust, ["hive-x"], `a change to ${page} alone does not need the crate that reads its folder`);

  // The form of hive-core's pages: the root of the repository from the folder of the crate, and
  // the pages from there in strings of their own, a folder of pages among them. The root may be
  // named in another file of the crate than the pages.
  const root = 'let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");\n';
  const named = 'const EVENT_PAGE: &str = "docs/concepts/event.md";\nconst LISTS: &[List] = &[List { page: "GLOSSARY.md" }];\nfn read(root: &Path) { pages_under(root, "docs/concepts"); }\n';
  const pages = ["GLOSSARY.md hive-core", "docs/concepts hive-core", "docs/concepts/event.md hive-core"];
  assert.deepEqual(lib("hive-core", root + named), pages, form(root + named));
  assert.deepEqual(found({ "crates/hive-core/src/event/tests/pages.rs": named, "crates/hive-core/src/event/tests.rs": root }), pages, "tools/ci/scope.mjs does not find the pages that a crate names from the root of the repository where it names that root in another file");
  // A crate that does not lead to the root names no page from there, whatever another crate does.
  assert.deepEqual(found({ "crates/hive-core/src/lib.rs": root, "crates/hive-store/src/lib.rs": named }), [], "tools/ci/scope.mjs takes a string of a crate that does not lead to the root of the repository for a path from there");
  // A folder counts where it holds a page, and a page by its name, whether it is there or not.
  assert.deepEqual(lib("hive-core", `${root}const A: &str = "plan";\nconst B: &str = "docs";\n`), ["docs hive-core"], "tools/ci/scope.mjs takes the name of a folder that holds no page, plan/, for a folder of pages, or does not take docs/ for one");
  assert.deepEqual(found({ "crates/hive-core/src/lib.rs": root + named }, []), ["GLOSSARY.md hive-core", "docs/concepts/event.md hive-core"], "tools/ci/scope.mjs takes a folder that holds no page for a folder of pages, or does not find a page that the checkout does not hold");
  // The paths of the change stand among the paths given, so a folder whose last page the change
  // takes away still counts.
  assert.deepEqual(found({ "crates/hive-core/src/lib.rs": root + named }, ["docs/concepts/last.md"]), pages, "tools/ci/scope.mjs does not take a folder for a folder of pages where a page of the paths given lies in it");

  // What names no page that a test reads: a comment, a quote in a character or a lifetime, a path
  // inside the crate or in another crate, a path above the root, and a string that is no path.
  for (const text of [
    '// let page = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/plan.md");\n',
    '/// The page is `PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/plan.md")`.\n',
    '//! "../../GLOSSARY.md"\n',
    '/* "../../docs/plan.md" /* nested "../../README.md" */ still a comment "../../GLOSSARY.md" */\n',
    "let quote = '\"'; let other = '\\''; let byte = b'\"'; // \"../../docs/plan.md\"\nfn page<'a>(text: &'a str) -> &'a str { text }\n",
    'let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md").join("src/page.md");\n',
    'let other = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hive-store/README.md");\n',
    'let outside = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/plan.md");\n',
    'let named = format!("../../docs/{}.md", "plan"); let spaced = "../../docs/a page.md";\n',
    'let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plan/owners.toml");\n',
  ]) assert.deepEqual(lib("hive-x", text), [], `tools/ci/scope.mjs finds a page that a test reads in a source that reads none:\n${text}`);
  // A quote in a character opens no string, and the string after it is found.
  const quotes = "let quote = '\"'; let byte = b'\"';\nlet page = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"../../docs/plan.md\"); // \"../../README.md\"\n";
  assert.deepEqual(lib("hive-x", quotes), ["docs/plan.md hive-x"], form(quotes));
  // A file that lies in no crate names nothing.
  assert.deepEqual(found({ "crates/page.rs": 'const P: &str = "../docs/plan.md";', "tools/page.rs": 'const P: &str = "../docs/plan.md";' }), []);
});

test("the script finds the pages that tests read where the change touches a page outside crates/, and checks everything where it cannot", () => {
  const reads = [["docs/concepts", "hive-core", "crates/hive-core/src/event/tests/pages.rs"], ["docs/concepts/harness.md", "hive-adapter", "crates/hive-adapter/src/page.rs"]];
  // The script on an event, with the paths of its change and what the sources of the crates give.
  const script = (event, paths, answer = reads) => {
    const asked = [];
    const find = (...args) => (asked.push(args), answer);
    return { ...scopeMain({ GITHUB_EVENT_NAME: event }, {}, () => paths, () => assert.fail("the forge is asked"), find), asked };
  };
  const indented = (written) => written.map((line) => `  ${line}`);

  const pr = script("pull_request", ["docs/concepts/harness.md", "docs/plan.md"]);
  assert.deepEqual(pr.asked, [[["docs/concepts/harness.md", "docs/plan.md"]]], "the pages that tests read are found once, for the paths of the change");
  assert.deepEqual(pr.written, ["rust=hive-adapter,hive-core", "ui=false", "deps=false", "heavy=true", "macos=false"], "a pull request that changes a page that tests read does not run their crates");
  assert.deepEqual(pr.said, ["2 paths changed. The checks follow the paths of the change.", "The page docs/concepts/harness.md is read by a test of hive-adapter (crates/hive-adapter/src/page.rs) and of hive-core (crates/hive-core/src/event/tests/pages.rs).", "A pull request is checked without macOS, which the merge queue checks.", ...indented(pr.written)]);
  const queue = script("merge_group", ["docs/concepts/event.md"]);
  assert.deepEqual(queue.written, ["rust=all", "ui=true", "deps=false", "heavy=true", "macos=true"], "the merge queue takes a change to a page that a test reads for a light one");
  assert.equal(queue.said[1], "The page docs/concepts/event.md is read by a test of hive-core (crates/hive-core/src/event/tests/pages.rs).");
  // A path of the change is said with its escapes, so that none starts a line of the log, where the
  // runner would read it as a command.
  const loud = script("merge_group", ["docs/concepts/a\n::error::b.md", "::warning::docs/concepts/c.md"], [["docs/concepts", "hive-core", "crates/hive-core/src/a\r\n::notice::.rs"], ["::warning::docs/concepts", "hive\n::error::x", "crates/x.rs"]]);
  assert.deepEqual(loud.said.slice(1, 3), ["The page docs/concepts/a\\n::error::b.md is read by a test of hive-core (crates/hive-core/src/a\\r\\n::notice::.rs).", "The page ::warning::docs/concepts/c.md is read by a test of hive\\n::error::x (crates/x.rs)."], "tools/ci/scope.mjs says a path of the change as it is written. Say it with its escapes, after the words of the line");
  // A page that no test reads is light, and the log says nothing of it.
  const light = script("pull_request", ["docs/plan.md"]);
  assert.deepEqual(light.written, ["rust=none", "ui=false", "deps=false", "heavy=false", "macos=false"]);
  assert.deepEqual(light.said, ["1 path changed. The change is light: no path of it needs a heavy check.", "A pull request is checked without macOS, which the merge queue checks.", ...indented(light.written)]);
  // A change without a page outside crates/ touches no page that a test reads, and no source is
  // read for it.
  for (const paths of [["crates/hive-core/src/lib.rs"], ["crates/hive-core/README.md", "plan/owners.toml"], ["ui/src/App.vue"], []]) assert.deepEqual(script("pull_request", paths, null).asked, [], JSON.stringify(paths));
  assert.equal(script("pull_request", ["crates/hive-core/src/lib.rs"], null).written[0], "rust=hive-core");
  // A push and a change that could not be read find nothing.
  assert.deepEqual(script("push", ["docs/concepts/event.md"]).asked, []);
  assert.deepEqual(script("merge_group", null).asked, []);
  // Where the sources of the crates cannot be read, a change to a page is checked in full.
  for (const [event, macos] of [["pull_request", "false"], ["merge_group", "true"]]) {
    const unread = script(event, ["docs/plan.md"], null);
    assert.deepEqual(unread.written, ["rust=all", "ui=true", "deps=true", "heavy=true", `macos=${macos}`], `${event}: a change to a page is checked lightly where the sources of the crates could not be read`);
    assert.equal(unread.said[0], "1 path changed. The change touches a page, and the sources of the crates could not be read to find the pages that their tests read, so everything is checked.");
  }
});

test("the script finds the pages that tests read in the sources of the checkout, also a page that the change takes away", (t) => {
  const dir = scratch(t);
  const git = gitIn(dir);
  git("init", "--quiet", "--initial-branch=main");
  write(dir, "crates/hive-rules/src/contract/mod.rs", 'fn rows() -> String {\n    let page = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))\n        .join("../../docs/concepts/interceptor.md");\n    std::fs::read_to_string(page).unwrap()\n}\n');
  write(dir, "crates/hive-store/src/lib.rs", "// a crate that reads no page\n");
  write(dir, "docs/concepts/interceptor.md", "# The interceptor\n");
  write(dir, "docs/plan.md", "# The plan\n");
  git("add", "-A");
  git("commit", "--quiet", "-m", "base");
  const base = git("rev-parse", "HEAD");
  const elsewhere = scratch(t);
  // A pull request that changes these files, as the merge that the checkout of its run holds.
  const pr = (name, changes) => {
    git("checkout", "--quiet", "-b", name, base);
    for (const [file, text] of Object.entries(changes)) (text === null ? fs.rmSync(path.join(dir, file)) : write(dir, file, text));
    git("add", "-A");
    git("commit", "--quiet", "-m", name);
    const head = git("rev-parse", "HEAD");
    git("checkout", "--quiet", "--detach", base);
    git("merge", "--quiet", "--no-ff", "-m", `merge ${name}`, name);
    const out = path.join(elsewhere, `${name}.out`);
    const eventPath = path.join(elsewhere, `${name}.json`);
    fs.writeFileSync(out, "");
    fs.writeFileSync(eventPath, JSON.stringify({ pull_request: { head: { sha: head } } }));
    const env = { ...process.env, GITHUB_EVENT_NAME: "pull_request", GITHUB_EVENT_PATH: eventPath, GITHUB_OUTPUT: out };
    for (const key of Object.keys(env)) if (/^(GITHUB_REPOSITORY|GITHUB_SHA|GH_TOKEN|GITHUB_TOKEN)$/i.test(key)) delete env[key];
    const r = spawnSync(process.execPath, [path.join(here, "scope.mjs")], { cwd: dir, encoding: "utf8", env });
    assert.equal(r.status, 0, r.stderr);
    return { said: r.stdout, out: fs.readFileSync(out, "utf8") };
  };
  const read = "The page docs/concepts/interceptor.md is read by a test of hive-rules (crates/hive-rules/src/contract/mod.rs).\n";
  const edited = pr("edited", { "docs/concepts/interceptor.md": "# The interceptor, changed\n" });
  assert.equal(edited.out, "rust=hive-rules\nui=false\ndeps=false\nheavy=true\nmacos=false\n", "a pull request that changes a page that a test of hive-rules reads does not run hive-rules");
  assert.ok(edited.said.startsWith(`1 path changed. The checks follow the paths of the change.\n${read}`), edited.said);
  const gone = pr("gone", { "docs/concepts/interceptor.md": null });
  assert.equal(gone.out, "rust=hive-rules\nui=false\ndeps=false\nheavy=true\nmacos=false\n", "a pull request that takes away a page that a test of hive-rules reads does not run hive-rules");
  const plan = pr("plan", { "docs/plan.md": "# The plan, changed\n" });
  assert.equal(plan.out, "rust=none\nui=false\ndeps=false\nheavy=false\nmacos=false\n", "a pull request that changes a page that no test reads runs a heavy job");
  // A checkout without a source file of a crate is checked in full where the change touches a page.
  const bare = pr("bare", { "crates/hive-rules/src/contract/mod.rs": null, "crates/hive-store/src/lib.rs": null, "docs/plan.md": "# The plan, again\n" });
  assert.equal(bare.out, "rust=all\nui=true\ndeps=true\nheavy=true\nmacos=false\n", "a checkout without the sources of the crates finds no page that a test reads, and its change to a page is checked lightly");
  assert.match(bare.said, /^3 paths changed\. The change touches a page, and the sources of the crates could not be read to find the pages that their tests read, so everything is checked\.\n/);
});

// ---- macOS

// What the merge queue can have found on macOS for the commit of a push, and anything else that
// could be handed over in its place.
const FOUND = ["whole", "light", "partly"];
const NOT_FOUND = [null, undefined, "", "WHOLE", "nonsense", true, 1];

test("a pull request is checked without macOS, and the merge queue checks every change on it", () => {
  const changes = [null, [], ["docs/plan.md"], ["crates/hive-core/src/lib.rs"], ["Cargo.lock"], [".github/workflows/ci.yml"], ["ui/src/App.vue"]];
  for (const paths of changes) {
    for (const queued of [...FOUND, ...NOT_FOUND]) {
      const change = `${JSON.stringify(paths)}, with ${JSON.stringify(queued)}`;
      assert.equal(decide("pull_request", paths, queued).macos, false, `a pull request that changes ${change}`);
      assert.equal(decide("merge_group", paths, queued).macos, true, `the merge queue, for ${change}`);
      for (const event of ["schedule", "workflow_dispatch", ""]) assert.equal(decide(event, paths, queued).macos, true, `a run on ${event}, for ${change}`);
      // A run says it in one of two words, so that no later job reads a third.
      for (const event of ["pull_request", "merge_group", "push", "schedule", "workflow_dispatch", ""]) assert.match(outputOf(decide(event, paths, queued)).macos, /^(true|false)$/, event);
    }
  }
  // The scope of a list of paths alone says nothing about macOS.
  assert.equal("macos" in outputOf(scopeOf(["Cargo.lock"])), false);
});

test("a push to the main branch has macOS unless the merge queue checked its commit there and left nothing to keep", () => {
  assert.deepEqual(macosOf("push", "whole"), { macos: false, said: "The merge queue checked this commit on macOS and restored each kept build whole, so macOS is left out." });
  assert.deepEqual(macosOf("push", "light"), { macos: false, said: "The merge queue checked this commit on macOS and built nothing there, so macOS is left out." });
  assert.deepEqual(macosOf("push", "partly"), { macos: true, said: "The merge queue checked this commit on macOS and does not say that it restored each kept build whole, so macOS runs, to keep them anew." });
  // Anything else has macOS: a job too many costs a runner, and a job too few leaves a commit
  // unchecked on macOS or a build that no later run restores.
  for (const queued of NOT_FOUND) assert.deepEqual(macosOf("push", queued), { macos: true, said: "No run of the merge queue is known to have checked this commit on macOS, so macOS runs." }, JSON.stringify(queued));
  assert.equal(decide("push", null).macos, true, "a push that says nothing of the merge queue");
  // Whatever becomes of macOS, a push checks everything else as before.
  for (const queued of [...FOUND, ...NOT_FOUND]) {
    const { macos, ...rest } = outputOf(decide("push", null, queued));
    assert.deepEqual(rest, { rust: "all", ui: "true", deps: "true", heavy: "true" });
    assert.equal(macos, String(queued === "partly" || !FOUND.includes(queued)));
  }
});

// The jobs of a run as the forge lists them, with the steps of each as [name, conclusion].
const jobOf = (name, conclusion, steps = []) => ({ name, conclusion, steps: steps.map(([step, ended]) => ({ name: step, conclusion: ended })) });
const OTHER_JOBS = [
  jobOf("scope", "success"),
  jobOf("plan and docs (linux)", "success"),
  jobOf("plan and docs (windows)", "success"),
  // The kept build of another system says nothing of macOS.
  jobOf("test (linux-x86_64, shard 1)", "success", [["Check out the change", "success"], [RESTORED_WHOLE, "success"]]),
  jobOf("test (windows-x86_64, shard 2)", "success", [[RESTORED_WHOLE, "skipped"]]),
  jobOf("checks", "success"),
];
// The jobs of a run that checked a commit on macOS in full. Each job that restores a kept build has
// the step that says so with this conclusion, or no such step where `restored` is null. `more`
// gives a job by its name another conclusion, or other steps.
const onMacos = (restored, more = {}) => [
  ...OTHER_JOBS,
  jobOf(MACOS_PLAN, more[MACOS_PLAN]?.conclusion ?? "success"),
  jobOf(MACOS_UI, more[MACOS_UI]?.conclusion ?? "success"),
  ...MACOS_BUILDS.map((name) => {
    const { conclusion = "success", steps = restored === null ? [] : [[RESTORED_WHOLE, restored]] } = more[name] ?? {};
    return jobOf(name, conclusion, [["Check out the change", "success"], ...steps]);
  }),
];

test("what the merge queue found on macOS is read from the jobs of its run: every job that passed there, and the step that says a kept build was whole", () => {
  assert.equal(foundOnMacos(onMacos("success")), "whole");
  assert.equal(foundOnMacos(onMacos("skipped")), "partly", "the step was passed over: the kept builds were missing or other ones");
  assert.equal(foundOnMacos(onMacos(null)), "partly", "a run of a workflow that had no such step");
  // Each job that restores a kept build says it for itself: one that does not leaves the push macOS.
  for (const name of MACOS_BUILDS) {
    for (const steps of [[[RESTORED_WHOLE, "skipped"]], [[RESTORED_WHOLE, "failure"]], [], [[`${RESTORED_WHOLE}, or not`, "success"]]]) {
      assert.equal(foundOnMacos(onMacos("success", { [name]: { steps } })), "partly", `${name}, with ${JSON.stringify(steps)}`);
    }
  }
  // A run in which one job did not pass did not check the commit, whatever the steps say.
  for (const conclusion of ["failure", "cancelled", "skipped", "timed_out", null]) {
    for (const name of [...MACOS_BUILDS, MACOS_UI, MACOS_PLAN]) {
      const jobs = onMacos("success").map((job) => (job.name === name ? { ...job, conclusion } : job));
      assert.equal(foundOnMacos(jobs), null, `${name}: ${conclusion}`);
    }
    assert.equal(foundOnMacos([...OTHER_JOBS, jobOf(MACOS_PLAN, conclusion)]), null, String(conclusion));
  }
  // A job that the run does not list did not pass either. The plan and the docs alone are the whole
  // of a light change, and not of one that has another job on macOS.
  for (const name of [...MACOS_BUILDS, MACOS_UI, MACOS_PLAN]) assert.equal(foundOnMacos(onMacos("success").filter((job) => job.name !== name)), null, `without ${name}`);
  assert.equal(foundOnMacos([...OTHER_JOBS, jobOf(MACOS_PLAN, "success")]), "light");
  assert.equal(foundOnMacos(OTHER_JOBS), null, "a run without a job on macOS");
  assert.equal(foundOnMacos([]), null);
  assert.equal(foundOnMacos([MACOS_PLAN, MACOS_UI, ...MACOS_BUILDS].map((name) => ({ name, conclusion: "success" }))), "partly", "jobs whose steps the forge left out");
  // A job of a similar name is another job.
  assert.equal(foundOnMacos([...onMacos("success").filter((job) => job.name !== MACOS_PLAN), jobOf(`${MACOS_PLAN} `, "success")]), null);
});

test("a push asks the forge for the run of the merge queue with its commit, and anything it cannot learn leaves macOS in", () => {
  const sha = "0123456789abcdef0123456789abcdef01234567";
  const other = "f".repeat(40);
  const whole = onMacos("success");
  // The forge as a table of answers by route. A route that the table lacks is an error of the forge.
  const forge = (runs, jobs = {}) => {
    const asked = [];
    const said = [];
    const ask = (route) => {
      asked.push(route);
      if (route === `repos/roomler/hive/actions/workflows/${CI_WORKFLOW}/runs?event=merge_group&head_sha=${sha}&per_page=20`) return runs;
      const id = route.match(/^repos\/roomler\/hive\/actions\/runs\/(\d+)\/jobs\?per_page=100$/)?.[1];
      if (id && jobs[id]) return { jobs: jobs[id] };
      throw Object.assign(new Error("Command failed: gh api"), { stderr: "gh: Not Found (HTTP 404)\nsecond line\n" });
    };
    return { asked, said, found: askQueue("roomler/hive", sha, ask, (line) => said.push(line)) };
  };
  const run = (id, more = {}) => ({ id, event: "merge_group", head_sha: sha, ...more });

  const one = forge({ workflow_runs: [run(7)] }, { 7: whole });
  assert.equal(one.found, "whole");
  assert.deepEqual(one.asked, [`repos/roomler/hive/actions/workflows/ci.yml/runs?event=merge_group&head_sha=${sha}&per_page=20`, "repos/roomler/hive/actions/runs/7/jobs?per_page=100"]);
  assert.deepEqual(one.said, []);
  assert.equal(forge({ workflow_runs: [run(7)] }, { 7: [...OTHER_JOBS, jobOf(MACOS_PLAN, "success")] }).found, "light");
  assert.equal(forge({ workflow_runs: [run(7)] }, { 7: onMacos(null) }).found, "partly");

  // An entry that the queue dropped and built again: the run that checked the commit on macOS counts.
  const two = forge({ workflow_runs: [run(9), run(8)] }, { 9: onMacos("success", { [MACOS_BUILDS[1]]: { conclusion: "cancelled" } }), 8: whole });
  assert.equal(two.found, "whole");
  assert.equal(two.asked.length, 3);

  // No run of the merge queue for the commit: it reached the branch another way.
  const none = forge({ workflow_runs: [] });
  assert.equal(none.found, null);
  assert.equal(none.asked.length, 1);
  assert.deepEqual(none.said, []);
  assert.equal(forge({ workflow_runs: [run(7)] }, { 7: OTHER_JOBS }).found, null, "a run that had no job on macOS");

  // A run that the forge returns for another commit or another event than the question named is no answer.
  for (const wrong of [run(7, { head_sha: other }), run(7, { event: "push" }), run(7, { event: "pull_request" }), run("7"), run(7.5), { event: "merge_group", head_sha: sha }]) {
    const answer = forge({ workflow_runs: [wrong] }, { 7: whole });
    assert.equal(answer.found, null, JSON.stringify(wrong));
    assert.equal(answer.asked.length, 1, "its jobs are not asked for");
  }

  // The forge cannot be asked, or answers something else: said in one line, and macOS stays in.
  const down = forge({ workflow_runs: [run(7)] });
  assert.equal(down.found, null);
  assert.deepEqual(down.said, ["The forge could not be asked what the merge queue found: gh: Not Found (HTTP 404)"]);
  for (const answer of [{}, { workflow_runs: null }, null, "text", { workflow_runs: [null] }]) {
    const odd = forge(answer, { 7: whole });
    assert.equal(odd.found, null, JSON.stringify(answer));
    assert.equal(odd.said.length, 1);
    assert.match(odd.said[0], /^The forge could not be asked what the merge queue found: \S/);
  }
  assert.equal(forge({ workflow_runs: [run(7)] }, { 7: null }).found, null, "a list of jobs that is none");

  // Without a repository and a commit that read as such, nothing is asked.
  for (const [repo, commit] of [["", sha], [undefined, sha], ["roomler", sha], ["roomler/hive/more", sha], ["roomler/hive?x=1", sha], ["roomler/hive", ""], ["roomler/hive", undefined], ["roomler/hive", sha.slice(1)], ["roomler/hive", sha.toUpperCase()], ["roomler/hive", `${sha}&event=push`]]) {
    const asked = [];
    const said = [];
    assert.equal(askQueue(repo, commit, (route) => asked.push(route), (line) => said.push(line)), null, `${repo} at ${commit}`);
    assert.deepEqual(asked, []);
    assert.deepEqual(said, ["The repository and the commit of the run are not named, so the forge is not asked."]);
  }
  // The line for the log is optional.
  assert.equal(askQueue("roomler/hive", sha, () => { throw new Error("no network"); }), null);
});

test("the script reads the change for a pull request and the merge queue, and asks the forge for a push alone", () => {
  const sha = "0123456789abcdef0123456789abcdef01234567";
  const named = { GITHUB_REPOSITORY: "roomler/hive", GITHUB_SHA: sha };
  const whole = onMacos("success");
  // The script with what it reads handed in. `reads` and `asks` hold what it read and what it asked.
  const script = (event, { paths = ["crates/hive-core/src/lib.rs"], jobs = whole, env = named } = {}) => {
    const reads = [];
    const asks = [];
    const payload = { after: sha };
    const read = (...args) => {
      reads.push(args);
      return paths;
    };
    const ask = (route) => {
      asks.push(route);
      return /\/jobs\?/.test(route) ? { jobs } : { workflow_runs: [{ id: 7, event: "merge_group", head_sha: sha }] };
    };
    return { ...scopeMain({ ...env, GITHUB_EVENT_NAME: event }, payload, read, ask), reads, asks, payload };
  };
  const everything = ["rust=all", "ui=true", "deps=true", "heavy=true"];
  const indented = (written) => written.map((line) => `  ${line}`);

  const push = script("push");
  assert.deepEqual(push.written, [...everything, "macos=false"]);
  assert.deepEqual(push.said, ["A run on push checks everything.", "The merge queue checked this commit on macOS and restored each kept build whole, so macOS is left out.", ...indented(push.written)]);
  assert.deepEqual(push.asks, [`repos/roomler/hive/actions/workflows/ci.yml/runs?event=merge_group&head_sha=${sha}&per_page=20`, "repos/roomler/hive/actions/runs/7/jobs?per_page=100"]);
  assert.deepEqual(push.reads, [], "the change of a push is not read");
  const light = script("push", { jobs: [...OTHER_JOBS, jobOf(MACOS_PLAN, "success")] });
  assert.deepEqual(light.written, [...everything, "macos=false"]);
  assert.equal(light.said[1], "The merge queue checked this commit on macOS and built nothing there, so macOS is left out.");
  const partly = script("push", { jobs: onMacos("skipped") });
  assert.deepEqual(partly.written, [...everything, "macos=true"]);
  assert.equal(partly.said[1], "The merge queue checked this commit on macOS and does not say that it restored each kept build whole, so macOS runs, to keep them anew.");
  const unchecked = script("push", { jobs: OTHER_JOBS });
  assert.deepEqual(unchecked.written, [...everything, "macos=true"]);
  assert.equal(unchecked.said[1], "No run of the merge queue is known to have checked this commit on macOS, so macOS runs.");

  // The forge cannot be asked: the log says so in a line of its own, and macOS stays in.
  const down = scopeMain({ ...named, GITHUB_EVENT_NAME: "push" }, {}, () => assert.fail("the change of a push is not read"), () => { throw new Error("no network"); });
  assert.deepEqual(down.written, [...everything, "macos=true"]);
  assert.deepEqual(down.said, ["A run on push checks everything.", "The forge could not be asked what the merge queue found: no network", "No run of the merge queue is known to have checked this commit on macOS, so macOS runs.", ...indented(down.written)]);
  // The run names no repository or no commit: nothing is asked.
  for (const env of [{}, { GITHUB_REPOSITORY: "roomler/hive" }, { GITHUB_SHA: sha }]) {
    const unnamed = script("push", { env });
    assert.deepEqual(unnamed.asks, [], JSON.stringify(env));
    assert.deepEqual(unnamed.written, [...everything, "macos=true"]);
    assert.equal(unnamed.said[1], "The repository and the commit of the run are not named, so the forge is not asked.");
  }

  // A pull request and the merge queue read the change and ask nothing, whatever the forge would say.
  const pr = script("pull_request");
  assert.deepEqual(pr.asks, []);
  assert.deepEqual(pr.reads, [["pull_request", pr.payload]]);
  assert.deepEqual(pr.written, ["rust=hive-core", "ui=false", "deps=false", "heavy=true", "macos=false"]);
  assert.deepEqual(pr.said, ["1 path changed. The checks follow the paths of the change.", "A pull request is checked without macOS, which the merge queue checks.", ...indented(pr.written)]);
  const queue = script("merge_group");
  assert.deepEqual(queue.asks, []);
  assert.deepEqual(queue.reads, [["merge_group", queue.payload]]);
  assert.deepEqual(queue.written, ["rust=all", "ui=true", "deps=false", "heavy=true", "macos=true"]);
  assert.deepEqual(queue.said, ["1 path changed. The merge queue checks the whole workspace.", "The merge queue checks every change on macOS.", ...indented(queue.written)]);
  const unread = script("merge_group", { paths: null });
  assert.deepEqual(unread.written, [...everything, "macos=true"]);
  assert.equal(unread.said[0], "The change could not be read, so everything is checked.");
  // A run on any other event reads nothing and asks nothing, and has macOS.
  for (const event of ["schedule", "workflow_dispatch"]) {
    const other = script(event);
    assert.deepEqual([other.reads, other.asks], [[], []], event);
    assert.deepEqual(other.written, [...everything, "macos=true"], event);
    assert.deepEqual(other.said.slice(0, 2), [`A run on ${event} checks everything.`, `A run on ${event} has macOS as well.`]);
  }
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
    // The run names no repository, no commit and no token, so no test asks a forge.
    const env = { ...process.env, GITHUB_EVENT_NAME: event, GITHUB_EVENT_PATH: eventPath, GITHUB_OUTPUT: out };
    for (const name of Object.keys(env)) if (/^(GITHUB_REPOSITORY|GITHUB_SHA|GH_TOKEN|GITHUB_TOKEN)$/i.test(name)) delete env[name];
    const r = spawnSync(process.execPath, [path.join(here, "scope.mjs")], { cwd: dir, encoding: "utf8", env });
    assert.equal(r.status, 0, r.stderr);
    return { said: r.stdout, out: fs.readFileSync(out, "utf8") };
  };
  // What the branch gained meanwhile, docs/other.md, is no part of the change.
  const pr = run("pull_request", { pull_request: { head: { sha: head } } });
  assert.equal(pr.out, "rust=hive-core\nui=false\ndeps=false\nheavy=true\nmacos=false\n");
  assert.match(pr.said, /^2 paths changed\. The checks follow the paths of the change\.\nA pull request is checked without macOS, which the merge queue checks\.\n/);
  assert.equal(run("pull_request", { pull_request: { head: { sha: base } } }).out, "rust=all\nui=true\ndeps=true\nheavy=true\nmacos=false\n", "the checkout is not the merge of that pull request");
  // In the queue the change is read against the first parent of the commit, whatever base the event names.
  const merged = git("rev-parse", "HEAD");
  assert.equal(run("merge_group", { merge_group: { base_sha: base, head_sha: merged } }).out, "rust=all\nui=true\ndeps=false\nheavy=true\nmacos=true\n");
  assert.equal(run("merge_group", { merge_group: { base_sha: head, head_sha: merged } }).out, "rust=all\nui=true\ndeps=false\nheavy=true\nmacos=true\n", "a base that is not the first parent is not used");
  assert.match(run("merge_group", { merge_group: { base_sha: head, head_sha: merged } }).said, /^2 paths changed\. The merge queue checks the whole workspace\.\nThe merge queue checks every change on macOS\.\n/);
  assert.equal(run("merge_group", { merge_group: { base_sha: base, head_sha: head } }).out, "rust=all\nui=true\ndeps=true\nheavy=true\nmacos=true\n", "the checkout is not the commit that the event names");
  // A push checks everything, and its change is not read. Of macOS it asks the forge, and this run
  // names no repository and no commit to ask about, so macOS stays in.
  const everything = "rust=all\nui=true\ndeps=true\nheavy=true\nmacos=true\n";
  const written = everything.replace(/^/gm, "  ").trimEnd();
  const push = run("push", { before: base, after: merged });
  assert.equal(push.out, everything);
  assert.equal(push.said, `A run on push checks everything.\nThe repository and the commit of the run are not named, so the forge is not asked.\nNo run of the merge queue is known to have checked this commit on macOS, so macOS runs.\n${written}\n`);
  // A run on another event reads nothing and asks nothing.
  for (const event of ["schedule", "workflow_dispatch"]) {
    const other = run(event, {});
    assert.equal(other.out, everything, event);
    assert.equal(other.said, `A run on ${event} checks everything.\nA run on ${event} has macOS as well.\n${written}\n`);
  }
});

// What the workflow makes of that answer. The file is read as text, as the test of the required
// checks at the end of this file reads it.
test("the workflow has macOS where the scope says so and nowhere else, and the merge queue does not pass without it", () => {
  const text = fs.readFileSync(path.join(root, ".github", "workflows", CI_WORKFLOW), "utf8").replace(/\r\n/g, "\n");
  const code = text.split("\n").filter((line) => !line.trimStart().startsWith("#"));
  const job = (name) => {
    const found = text.match(new RegExp(`^  ${name}:\\n((?:(?: {4}.*)?\\n)+)`, "m"));
    assert.ok(found, `ci.yml has a job \`${name}\``);
    return found[1];
  };
  // Every event that starts the workflow is one that the scope answers for. The workflow is not
  // started by hand, so the check `checks` of a commit never comes from a run that a person chose.
  const events = [...text.match(/^on:\n((?: {2}.*\n)+)/m)[1].matchAll(/^ {2}(\w+):/gm)].map((m) => m[1]);
  assert.deepEqual(events, ["pull_request", "merge_group", "push"]);
  for (const event of events) assert.equal(typeof decide(event, ["docs/plan.md"]).macos, "boolean", event);
  const scope = job("scope");
  assert.match(scope, /^ {6}macos: \$\{\{ steps\.scope\.outputs\.macos \}\}$/m);
  // The job reads the runs of the repository, which no other job may, and its script is handed the
  // token of the run on a push alone. On a pull request the script is the one of the change.
  assert.match(scope, /^ {4}permissions:\n {6}contents: read # \S.*\n {6}actions: read # \S.*\n {4}outputs:$/m);
  assert.equal(code.filter((line) => /^ *permissions:/.test(line)).length, 2, "the workflow names its rights, and one job names its own");
  assert.match(text, /^permissions:\n {2}contents: read\n\n/m);
  assert.match(scope, /^ {8}env:\n {10}GH_TOKEN: \$\{\{ github\.event_name == 'push' && github\.token \|\| '' \}\}\n {8}run: node tools\/ci\/scope\.mjs$/m);
  // The question to the forge has a limit of its own, well inside the limit of the job that asks,
  // so an answer that never comes leaves macOS in and does not fail the run.
  assert.match(fs.readFileSync(path.join(here, "scope.mjs"), "utf8"), /execFileSync\("gh", \["api", route\], \{[^{}]*\btimeout: FORGE_LIMIT_MS\b[^{}]*\}\)/);
  const minutes = Number(scope.match(/^ {4}timeout-minutes: (\d+)$/m)[1]);
  assert.ok(FORGE_LIMIT_MS >= 10_000 && FORGE_LIMIT_MS * 3 <= minutes * 60_000, "an answer that never comes leaves the job time for the rest");
  assert.equal(code.filter((line) => /TOKEN|github\.token|secrets\./.test(line)).length, 1, "no other step is handed a token");

  // A matrix names its systems twice, with macOS and without it, and the answer of the scope chooses.
  const lists = (body, when) => {
    const found = body.match(/^ {8}include: >-\n {10}\$\{\{ fromJSON\((.+)\n {10}&& '(\[.+\])'\n {10}\|\| '(\[.+\])'\) \}\}$/m);
    assert.ok(found, "the matrix chooses between two lists");
    assert.equal(found[1], when);
    return [JSON.parse(found[2]), JSON.parse(found[3])];
  };
  const macos = "needs.scope.outputs.macos == 'true'";
  const [planWith, planWithout] = lists(job("plan"), macos);
  assert.deepEqual(planWithout.map((entry) => entry.system), ["linux", "windows"]);
  assert.deepEqual(planWith, [...planWithout, { system: "macos", runner: "macos-26" }]);
  const tests = job("test");
  const [testWith, testWithout] = lists(tests, macos);
  // The shards of a system hold each part of the crates once, cut in slices that hold every test of
  // the part once, so that no test is left out and none runs twice.
  for (const shards of [testWith, testWithout]) {
    for (const system of new Set(shards.map((entry) => entry.system))) {
      const own = shards.filter((entry) => entry.system === system);
      assert.deepEqual(own.map((entry) => entry.shard), own.map((_, at) => at + 1), `${system}: each shard once, from 1 on`);
      assert.deepEqual([...new Set(own.map((entry) => entry.part))].sort(), [...PARTS].sort(), `${system}: each part of the crates`);
      for (const part of PARTS) {
        const slices = own.filter((entry) => entry.part === part);
        assert.deepEqual(slices.map((entry) => [entry.slice, entry.slices]), slices.map((_, at) => [at + 1, slices.length]), `${system}, the part ${part}: each slice once`);
      }
      assert.equal(new Set(own.map((entry) => entry.runner)).size, 1, `${system} has one runner`);
      // The first shard keeps the build of the dependencies. The part `hive` builds each of them with
      // the features that the whole workspace asks for, and the part `others` does not.
      assert.equal(own[0].part, "hive", `${system}: the shard that keeps a build is one of the part hive`);
    }
  }
  const mac = testWith.slice(testWithout.length);
  assert.deepEqual(testWith, [...testWithout, ...mac], "the two lists differ in macOS alone");
  assert.ok(mac.length > 0);
  for (const entry of mac) assert.deepEqual([entry.system, entry.runner], ["macos-arm64", "macos-26"]);
  // The shard hands its part to the script that chooses the crates, and its slice to the tests, with
  // every chosen crate for the report and those of its part for the tests.
  assert.match(tests, /^ {10}PART: \$\{\{ matrix\.part \}\}\n {8}run: node tools\/ci\/crates\.mjs "\$RUST" "\$PART"$/m);
  assert.match(tests, new RegExp([
    "^ {8}env:",
    " {10}SLICE: \\$\\{\\{ matrix\\.slice \\}\\}",
    " {10}SLICES: \\$\\{\\{ matrix\\.slices \\}\\}",
    " {10}FLAGS: \\$\\{\\{ steps\\.crates\\.outputs\\.flags \\}\\}",
    " {10}TESTS: \\$\\{\\{ steps\\.crates\\.outputs\\.tests \\}\\}",
    " {8}run: \\|",
    ' {10}read -r -a flags <<<"\\$FLAGS"',
    ' {10}read -r -a tests <<<"\\$TESTS"',
    ' {10}just cover "\\$SLICE" "\\$SLICES" "\\$\\{flags\\[@\\]\\}" --tests "\\$\\{tests\\[@\\]\\}"$',
  ].join("\\n"), "m"));
  assert.match(tests, /^ {4}if: needs\.scope\.outputs\.rust != 'none'$/m);

  // A runner is named in the two lists of each of four jobs, and nowhere else, whatever it is
  // called. The second list of each is the one without macOS and names runners of Linux and Windows
  // alone, and the first adds macOS to it and nothing else. Those four jobs are the only ones that
  // take their runner from a matrix. So a run has a job on macOS where the scope says so and none
  // where it says no. The examples run on each system of the tests, on the same runner.
  const doctest = job("doctest");
  const [docWith, docWithout] = lists(doctest, macos);
  const systems = (shards) => [...new Map(shards.map(({ system, runner }) => [system, { system, runner }])).values()];
  assert.deepEqual(docWith, systems(testWith), "the examples run on each system of the tests, on the same runner");
  assert.deepEqual(docWithout, systems(testWithout));
  const ui = job("ui");
  const [uiWith, uiWithout] = lists(ui, macos);
  assert.deepEqual(uiWithout.map((entry) => entry.system), ["linux", "windows"]);
  assert.deepEqual(uiWith, [...uiWithout, { system: "macos", runner: "macos-26" }]);
  const runners = [...text.matchAll(/"runner":"([^"]*)"/g)].map((m) => m[1]);
  assert.deepEqual(runners, [...planWith, ...planWithout, ...testWith, ...testWithout, ...docWith, ...docWithout, ...uiWith, ...uiWithout].map((entry) => entry.runner));
  for (const entry of [...planWithout, ...testWithout, ...docWithout, ...uiWithout]) assert.match(entry.runner, /^(ubuntu|windows)-[\w.-]+$/, `${entry.system} is no system of macOS`);
  assert.deepEqual(code.filter((line) => /(^|[\s{,])runner:/.test(line)), [], "no matrix names a runner in another form");
  const placed = [...text.matchAll(/^ {4}runs-on: (.+)$/gm)].map((found) => found[1]);
  assert.equal(placed.length, code.filter((line) => /runs-on:/.test(line)).length, "every job names its runner in one form");
  for (const runner of placed) assert.match(runner, /^(\$\{\{ matrix\.runner \}\}|ubuntu-24\.04)$/);
  const jobs = [...text.slice(text.indexOf("\njobs:\n")).matchAll(/^ {2}([\w-]+):$/gm)].map((m) => m[1]);
  assert.deepEqual(jobs, ["scope", "lint", "plan", "test", "doctest", "coverage", "ui", "checks"]);
  assert.deepEqual(jobs.filter((name) => /^ {4}runs-on: \$\{\{ matrix\.runner \}\}$/m.test(job(name))), ["plan", "test", "doctest", "ui"]);
  // The examples in the documentation run for the crates whose tests run, as the tests choose them,
  // where the change needs Rust, in the job `doctest` alone. A test shard runs its tests and not the
  // examples, which took it past its limit, and no other step runs them.
  const examples = '        env:\n          FLAGS: \\$\\{\\{ steps\\.crates\\.outputs\\.doc \\}\\}\n        run: \\|\n          read -r -a flags <<<"\\$FLAGS"\n          just doctest "\\$\\{flags\\[@\\]\\}"\n';
  const chosen = '      - name: Choose the crates, those the change touches and those that depend on them\n        id: crates\n        env:\n          RUST: \\$\\{\\{ needs\\.scope\\.outputs\\.rust \\}\\}\n(?:          PART: .+\n)?        run: node tools/ci/crates\\.mjs "\\$RUST"';
  for (const [name, body] of [["doctest", doctest], ["test", tests]]) {
    assert.match(body, /^ {4}needs: scope\n {4}if: needs\.scope\.outputs\.rust != 'none'$/m, `ci.yml, the job \`${name}\` runs where the change needs Rust, and is left out where it needs none`);
    assert.match(body, new RegExp(`^${chosen}(?: "\\$PART")?$`, "m"), `ci.yml, the job \`${name}\` chooses the crates of the change`);
  }
  assert.match(doctest, new RegExp(`^ {8}if: steps\\.crates\\.outputs\\.doc != 'none'\\n${examples}`, "m"));
  assert.equal(code.filter((line) => /\bjust doctest\b/.test(line)).length, 1, "no other step runs the examples");
  assert.match(doctest, /^ {4}timeout-minutes: \d+$/m, "the job of the examples has a limit of its own");
  // The plan and the docs are checked in their job alone, and so is the web UI, whose flows run in
  // Chromium. The engine goes into a folder of the runner outside the checkout, and the recipe of
  // the flows runs every check of `just ui` before them.
  const engine = "        env:\n          PLAYWRIGHT_BROWSERS_PATH: \\$\\{\\{ runner\\.temp \\}\\}/browsers\n";
  assert.match(ui, /^ {4}if: needs\.scope\.outputs\.ui == 'true'$/m);
  assert.match(ui, new RegExp(`^${engine}        run: just ui-browsers chromium\n      - name: .+\n${engine}        run: just ui-ends chromium\n`, "m"));
  assert.equal(code.filter((line) => /run: just ui(-ends)?( |$)/.test(line)).length, 1, "no other step checks the web UI");
  assert.deepEqual(code.filter((line) => /run: just plan/.test(line)), ["        run: just plan tools"], "no other step checks the plan and the docs");

  // The run of a push finds the jobs of macOS, and the step that says a kept build was restored
  // whole, by the names that the script holds: every job that the run has there, and no other.
  const nameOf = (body, entry) => body.match(/^ {4}name: (.+)$/m)[1].replace(/\$\{\{ matrix\.(\w+) \}\}/g, (_, key) => entry[key]);
  assert.equal(nameOf(job("plan"), planWith.at(-1)), MACOS_PLAN);
  assert.deepEqual([...mac.map((entry) => nameOf(tests, entry)), nameOf(doctest, docWith.at(-1))], MACOS_BUILDS);
  assert.equal(nameOf(ui, uiWith.at(-1)), MACOS_UI);
  // The step that keeps a build is set in three lines and no more, and the step that says the
  // build was restored whole follows it. The kept build has one name for each system, whatever
  // event the run is on, so the merge queue restores what a push kept. A build is kept by a run on
  // the main branch alone, which is why a push is asked to keep it. The other settings of the
  // action stay as they come, so a build that was restored whole is the build of this state of all
  // that the action reads, and `prefix-key` adds cargo's build profiles in the root manifest, which
  // it does not read. The test of the kept builds below holds where that line comes from.
  const keeps = (key, save) => [
    "      - name: Keep what was built between runs",
    "        id: kept",
    "        uses: Swatinem/rust-cache@[0-9a-f]{40} # \\S+",
    "        with:",
    "          prefix-key: \\$\\{\\{ needs\\.scope\\.outputs\\.kept \\}\\}",
    `          shared-key: ${key}-\\$\\{\\{ matrix\\.system \\}\\}`,
    `          save-if: \\$\\{\\{ github\\.ref == 'refs/heads/main'${save} \\}\\}`,
    `(?:      # .*\\n)*      - name: ${RESTORED_WHOLE}`,
    "        if: steps\\.kept\\.outputs\\.cache-hit == 'true'",
    "        run: \\S.*",
  ];
  for (const [name, body, save] of [["test", tests, " && matrix\\.shard == 1"], ["doctest", doctest, ""]]) {
    assert.match(body, new RegExp(`^${keeps(name, save).join("\\n")}$`, "m"), `ci.yml, the job \`${name}\`: the step that keeps a build has these lines and no more, and the step \`${RESTORED_WHOLE}\` follows it. Set it back to them, or change this test in the same change`);
  }
  assert.equal(code.filter((line) => line.includes(RESTORED_WHOLE)).length, 2, "one step of each of the two jobs has that name");
  assert.equal(code.filter((line) => /^ *id: kept$/.test(line)).length, 2, "one step of each of the two jobs has that id");
  // The runs of the pushes to the main branch go one after the other, and a newer push does not
  // cancel the one that runs, so a push that keeps a build finishes. Only the run of a pull
  // request is cancelled for a newer one.
  assert.match(text, /^concurrency:\n {2}group: ci-\$\{\{ github\.event\.pull_request\.number \|\| github\.ref \}\}\n {2}cancel-in-progress: \$\{\{ github\.event_name == 'pull_request' \}\}\n\n/m);
  assert.equal(code.filter((line) => /concurrency:|cancel-in-progress:/.test(line)).length, 2, "no job has a group of its own");

  // The merge of the coverage expects a report of every test job: one for each shard of each
  // system, with macOS and without it.
  const coverage = job("coverage");
  const parts = coverage.match(/^ {10}PARTS: \$\{\{ needs\.scope\.outputs\.macos == 'true' && (\d+) \|\| (\d+) \}\}$/m);
  assert.ok(parts, "the number of reports follows the answer of the scope");
  assert.deepEqual([Number(parts[1]), Number(parts[2])], [testWith.length, testWithout.length]);
  assert.match(coverage, /^ {10}RUST: \$\{\{ needs\.scope\.outputs\.rust \}\}$/m);
  assert.match(coverage, /--expect "\$PARTS" --scope "\$RUST" /);
  assert.match(job("test"), /^ {10}cp target\/tested\.json coverage\/tested\.json$/m);

  // The required check holds the jobs that macOS is part of, and fails in the merge queue where
  // the run left macOS out.
  const gate = job("checks");
  assert.match(gate, /^ {4}name: checks$/m);
  assert.match(gate, /^ {4}if: always\(\)$/m);
  assert.match(gate, /^ {4}needs: \[scope, lint, plan, test, doctest, coverage, ui\]$/m);
  assert.match(gate, /^ {10}EVENT: \$\{\{ github\.event_name \}\}$/m);
  assert.match(gate, /\.plan\.result == "success"\n +and all\(\.\[\]; \.result == "success" or \.result == "skipped"\)\n/);
  // A job that was passed over counts only where the scope says that the change does not need it.
  // An answer of the scope that is missing is not that answer.
  assert.match(gate, /\n +and \(\.scope\.outputs\.rust == "none" or all\(\.test, \.doctest, \.coverage; \.result == "success"\)\)\n +and \(\.scope\.outputs\.ui == "false" or \.ui\.result == "success"\)' <<<"\$RESULTS" > \/dev\/null\n/);
  assert.match(gate, /^ {10}macos=\$\(jq -r '\.scope\.outputs\.macos' <<<"\$RESULTS"\)$/m);
  assert.match(gate, /^ {10}if \[ "\$EVENT" = merge_group \] && \[ "\$macos" != true \]; then\n(?: {12}.*\n)*? {12}exit 1\n {10}fi$/m);
});

// The program of the job `checks` as the workflow holds it, run on what each kind of change can
// leave of the jobs. The hosted runners have jq; the test above holds the text of the program where
// a machine has none.
test("the required check refuses each job that failed, and each that was passed over where the change needs it", (t) => {
  if (spawnSync("jq", ["--version"], { encoding: "utf8" }).status !== 0) return t.skip("jq is not installed on this machine");
  const text = fs.readFileSync(path.join(root, ".github", "workflows", CI_WORKFLOW), "utf8").replace(/\r\n/g, "\n");
  const program = text.match(/^ {10}jq -e '([^']+)' <<<"\$RESULTS" > \/dev\/null$/m)?.[1];
  assert.ok(program, "the job `checks` judges the results with one program of jq");
  const NEEDED = { lint: true, plan: true };
  const passes = (outputs, results) => {
    const jobs = Object.fromEntries(["lint", "plan", "test", "doctest", "coverage", "ui"].map((job) => [job, { result: results[job] ?? "success", outputs: {} }]));
    const run = spawnSync("jq", ["-e", program], { input: JSON.stringify({ scope: { result: results.scope ?? "success", outputs }, ...jobs }), encoding: "utf8" });
    assert.ok(run.status === 0 || run.status === 1, `jq ended with ${run.status}: ${run.stderr}`);
    return run.status === 0;
  };
  const rust = { test: true, doctest: true, coverage: true };
  for (const [change, outputs, needs] of [
    ["the whole workspace", { rust: "all", ui: "true" }, { ...NEEDED, ...rust, ui: true }],
    ["a crate", { rust: "hive-core", ui: "false" }, { ...NEEDED, ...rust }],
    ["the web UI alone", { rust: "none", ui: "true" }, { ...NEEDED, ui: true }],
    ["a light change", { rust: "none", ui: "false" }, NEEDED],
    ["a run without an answer of the scope", {}, { ...NEEDED, ...rust, ui: true }],
  ]) {
    const left = Object.fromEntries(["test", "doctest", "coverage", "ui"].filter((job) => !needs[job]).map((job) => [job, "skipped"]));
    assert.equal(passes(outputs, left), true, `${change}: every job that it needs passed`);
    for (const job of Object.keys(needs)) for (const result of ["skipped", "failure", "cancelled"]) assert.equal(passes(outputs, { ...left, [job]: result }), false, `${change}: the job \`${job}\` ended with ${result}`);
    for (const job of Object.keys(left)) assert.equal(passes(outputs, { ...left, [job]: "failure" }), false, `${change}: the job \`${job}\`, which it does not need, failed`);
    assert.equal(passes(outputs, { ...left, scope: "failure" }), false, `${change}: the scope failed`);
  }
});

// ---- the start at logon

// The tests of the start at logon register an entry with the system, so the variable that lets
// them is set in the merge queue alone, on each system once, in the last step of the job of the
// examples, whose plain build they share, and nowhere else. The three steps before it ready a
// system each.
test("the tests of the start at logon run in the merge queue alone, at the end of the job of the examples of each system", () => {
  const text = fs.readFileSync(path.join(root, ".github", "workflows", CI_WORKFLOW), "utf8").replace(/\r\n/g, "\n");
  const tests = text.match(/^ {2}doctest:\n((?:(?: {4}.*)?\n)+)/m);
  assert.ok(tests, "ci.yml has a job `doctest`");
  const steps = tests[1].split(/^ {6}- name: /m).slice(1);
  const when = "github\\.event_name == 'merge_group'";
  const last = steps.at(-1);
  assert.match(last, new RegExp(`^The tests of the start at logon\\n {8}if: ${when}\\n {8}env:\\n {10}HIVE_LOGON_TESTS: "1"\\n`));
  assert.match(last, /^ {10}cargo test --locked -p hive --test daemon -- logon$/m);
  assert.match(last, /^ {12}cargo test --locked -p hive --test setup -- logon$/m);
  steps.slice(-4, -1).forEach((step, at) => {
    const system = ["Linux", "macOS", "Windows"][at];
    assert.match(step, new RegExp(`^Ready the start at logon on ${system}, .+\\n {8}if: ${when} && runner\\.os == '${system}'\\n`), system);
  });
  const named = text.split("\n").filter((line) => !line.trimStart().startsWith("#") && line.includes("HIVE_LOGON_TESTS"));
  assert.equal(named.length, 1, "no other step sets the variable");
});

// ---- the kept builds

// Whether a line of TOML opens a value that it does not close on the same line: an array, an inline
// table, or a string over several lines. The strings on the line and a comment after it are passed
// over, and a string that a line does not close counts as open.
const unclosed = (line) => {
  let depth = 0;
  for (let at = 0; at < line.length; at++) {
    const long = ['"""', "'''"].find((quotes) => line.startsWith(quotes, at));
    if (long) {
      const end = line.indexOf(long, at + 3);
      if (end < 0) return true;
      at = end + 2;
    } else if (line[at] === '"' || line[at] === "'") {
      let end = at + 1;
      while (end < line.length && line[end] !== line[at]) end += line[at] === '"' && line[end] === "\\" ? 2 : 1;
      if (end >= line.length) return true;
      at = end;
    } else if (line[at] === "#") break;
    else if ("[{".includes(line[at])) depth++;
    else if ("]}".includes(line[at])) depth--;
  }
  return depth > 0;
};

// Every step that keeps a build, in any workflow: by this action in any spelling of its owner, or by
// the action of GitHub that keeps files.
const KEEPS = /rust-cache@|actions\/cache(\/[\w-]+)?@/i;
const keeping = (text) => text.split("\n").filter((line) => !line.trimStart().startsWith("#") && KEEPS.test(line));

test("a kept build is named by cargo's build profiles in the root manifest, which the action that keeps it does not read", (t) => {
  const manifest = '[workspace]\nmembers = ["crates/*"]\n\n[workspace.dependencies]\nserde = "1"\n\n# How a debug build is made.\n[profile.dev]\nopt-level = 1\n';
  assert.deepEqual(profilesOf(manifest), ["[profile.dev]", "opt-level = 1"]);
  assert.match(prefixOf(manifest), new RegExp(`^${KEPT}-rust-profiles-[0-9a-f]{8}$`));
  assert.match(KEPT, /^v\d+$/);
  // A build profile of cargo that changed, a table below one and one more give another name.
  assert.notEqual(prefixOf(manifest.replace("opt-level = 1", "opt-level = 2")), prefixOf(manifest));
  assert.notEqual(prefixOf(`${manifest}\n[profile.dev.package."*"]\nopt-level = 3\n`), prefixOf(manifest));
  assert.notEqual(prefixOf(`${manifest}\n[profile.release]\nlto = true\n`), prefixOf(manifest));
  // A new dependency, a comment, a table of another kind and the line ends of another system
  // give the same one, so a change that adds a crate from outside starts from the build before it.
  assert.equal(prefixOf(manifest.replace('serde = "1"', 'serde = "1"\nsha2 = "0.11"')), prefixOf(manifest));
  assert.equal(prefixOf(manifest.replace("# How a debug build is made.", "# Another word about it.\n")), prefixOf(manifest));
  assert.equal(prefixOf(manifest.replace("opt-level = 1", "# A word inside the table.\n\n  opt-level = 1")), prefixOf(manifest));
  assert.equal(prefixOf(`${manifest}\n[workspace.lints.rust]\nunsafe_code = "forbid"\n`), prefixOf(manifest));
  assert.equal(prefixOf(manifest.replace(/\n/g, "\r\n")), prefixOf(manifest));
  // A manifest without a build profile of cargo has a name as well.
  assert.deepEqual(profilesOf("[workspace]\n"), []);
  assert.match(prefixOf("[workspace]\n"), new RegExp(`^${KEPT}-rust-profiles-[0-9a-f]{8}$`));
  // The other forms in which a manifest can hold a build profile of cargo are read as well: the
  // table `[profile]` with the build profiles as its keys, a header with spaces in it, and a key
  // that names its table.
  const form = "tools/ci/kept.mjs, `profilesOf` reads a form of cargo's build profiles otherwise than it did. Set it back, or change this test in the same change";
  assert.deepEqual(profilesOf("[profile]\ndev = { opt-level = 1 }\n[workspace]\nresolver = \"3\"\n"), ["[profile]", "dev = { opt-level = 1 }"], form);
  assert.deepEqual(profilesOf("[ profile . dev ]\nopt-level = 1\n[[bin]]\nname = \"hive\"\n"), ["[ profile . dev ]", "opt-level = 1"], form);
  assert.deepEqual(profilesOf("profile.dev.opt-level = 1\n[workspace]\nresolver = \"3\"\n"), ["profile.dev.opt-level = 1"], form);
  // A line is a header only where it is a whole one, `[name]` or `[[name]]` with nothing after it
  // but a comment. A line of a value that opens with `[` is none, and leaves the table as it was.
  assert.deepEqual(
    profilesOf('[profile.dev]\nrustflags = [\n  ["-C", "a"],\n  ["-C", "b"], # a word\n]\nopt-level = 1\n[workspace] # the rest\nresolver = "3"\n[[profile.x]]\nlto = true\n'),
    ["[profile.dev]", "rustflags = [", '["-C", "a"],', '["-C", "b"], # a word', "]", "opt-level = 1", "[[profile.x]]", "lto = true"],
    "tools/ci/kept.mjs, `profilesOf`: a line is a header only where it is a whole `[name]` or `[[name]]`, with nothing after it but a comment. Set `HEADER` back to that rule",
  );
  // The guard below knows a line that opens a value without closing it, and passes over the
  // brackets inside strings and comments.
  for (const line of ["rustflags = [", "dev = { opt-level = 1,", 'description = """', "description = '''", 'x = ["a", [', 'x = "a'])
    assert.equal(unclosed(line), true, `ci.test.mjs, \`unclosed\` takes \`${line}\` for a line that closes what it opens. Let it count an open bracket, an open brace and an open string`);
  for (const line of ["[profile.dev]", "[[bin]]", 'rustflags = ["-C", "a]"]', "dev = { opt-level = 1 } # [", 'x = """a[b""" # {', "x = 'a[b'", 'x = "a\\"["'])
    assert.equal(unclosed(line), false, `ci.test.mjs, \`unclosed\` takes \`${line}\` for a line that opens a value. Let it pass over the strings and the comment of a line`);
  // And this repository's root manifest is one that the script reads in full. Every line that
  // names a build profile of cargo is one that the hash reads: a build profile in a form that the
  // script does not know would leave the name as it is. And no line that the script reads opens a
  // value that goes on to the next line, which the reading can cut short.
  const real = fs.readFileSync(path.join(root, "Cargo.toml"), "utf8");
  const read = profilesOf(real);
  const missed = real.replace(/\r\n/g, "\n").split("\n").map((line) => line.trim()).filter((line) => !line.startsWith("#") && /\bprofile\b/.test(line) && !read.includes(line));
  assert.deepEqual(missed, [], "Cargo.toml names a build profile of cargo in a line that tools/ci/kept.mjs does not read, so a change of that line would not start the kept builds anew. Write the build profile as a table `[profile.<name>]`, or teach `profilesOf` the form");
  assert.deepEqual(read.filter(unclosed), [], "Cargo.toml: a line that tools/ci/kept.mjs reads opens a value and closes it on a later line, and the script can read such a value short, so a change of it would not start the kept builds anew. Write the value on one line");

  // Started as a program, the script writes the name of this repository's manifest for the later
  // jobs, and says it with the build profiles of cargo that it read.
  const out = path.join(scratch(t), "output");
  const said = execFileSync(process.execPath, [path.join(here, "kept.mjs")], { encoding: "utf8", env: { ...process.env, GITHUB_OUTPUT: out } });
  const want = prefixOf(real);
  assert.equal(fs.readFileSync(out, "utf8"), `prefix=${want}\n`);
  assert.ok(said.startsWith(`The builds that are kept between runs are named ${want}, by cargo's build profiles in the root manifest`), said);
  // In a copy of its folder, the script reads the manifest beside that copy. Where there is none, it
  // ends with an error and writes nothing for the later jobs: an empty name would fall back on the
  // one that the action gives by itself. A line of the manifest is said as a JSON string, so that no
  // text of it starts a line of the log, where the runner would read it as a command.
  const copy = scratch(t);
  for (const name of ["kept.mjs", "main.mjs"]) write(copy, `tools/ci/${name}`, fs.readFileSync(path.join(here, name), "utf8"));
  const output = path.join(copy, "output");
  const started = () => spawnSync(process.execPath, [path.join(copy, "tools", "ci", "kept.mjs")], { encoding: "utf8", env: { ...process.env, GITHUB_OUTPUT: output } });
  const lost = started();
  assert.notEqual(lost.status, 0, "tools/ci/kept.mjs ends with success where it finds no root manifest. Let it fail there, so that no step keeps a build under an empty name");
  assert.equal(fs.existsSync(output), false, "tools/ci/kept.mjs writes a name for the later jobs where it finds no root manifest. Let it read the manifest before it writes anything");
  const loud = "[profile.dev]\nopt-level = 1 # ::notice::a word\n::notice::x = 1\n";
  write(copy, "Cargo.toml", loud);
  const found = started();
  assert.equal(found.status, 0, found.stderr);
  assert.equal(fs.readFileSync(output, "utf8"), `prefix=${prefixOf(loud)}\n`);
  assert.equal(found.stdout, `The builds that are kept between runs are named ${prefixOf(loud)}, by cargo's build profiles in the root manifest:\n  "[profile.dev]"\n  "opt-level = 1 # ::notice::a word"\n  "::notice::x = 1"\n`,"tools/ci/kept.mjs says a line of the manifest as it is written. Say each as a JSON string, so that the runner reads none of them as a command");
  fs.rmSync(output);
  write(copy, "Cargo.toml", "[workspace]\n");
  assert.equal(started().stdout, `The builds that are kept between runs are named ${prefixOf("[workspace]\n")}, by cargo's build profiles in the root manifest, which holds none.\n`, "tools/ci/kept.mjs says the name of a manifest without build profiles of cargo in other words. Set the line back, or change this test in the same change");

  // The job `scope` runs the script, and hands on what it wrote. Its step is held to three lines and
  // no more, so that no `if` or `continue-on-error` lets the job pass without the name, and the job
  // has no `continue-on-error` of its own. Every step that keeps a build takes the first part of
  // its name from there, in a job that waits for `scope`: asked of a job that it does not wait for,
  // the name would be empty, and the action would give its own.
  const text = fs.readFileSync(path.join(root, ".github", "workflows", CI_WORKFLOW), "utf8").replace(/\r\n/g, "\n");
  const jobs = new Map([...text.slice(text.indexOf("\njobs:\n")).matchAll(/^ {2}([\w-]+):\n((?:(?: {4}.*)?\n)+)/gm)].map((found) => [found[1], found[2]]));
  const scope = jobs.get("scope");
  assert.match(scope, /^ {6}- name: \S.*\n {8}id: named\n {8}run: node tools\/ci\/kept\.mjs\n(?!(?:[ \t]*\n)* {7})/m, "ci.yml, the job `scope`: the step that names the kept builds has its name, `id: named` and `run: node tools/ci/kept.mjs`, and no other line. Set it back to these three lines, so that the job cannot pass without the name");
  assert.doesNotMatch(scope, /^ *continue-on-error:/m, "ci.yml, the job `scope` may fail without failing the run. Take `continue-on-error` out, so that no job keeps a build under an empty name");
  assert.match(scope, /^ {6}kept: \$\{\{ steps\.named\.outputs\.prefix \}\}$/m);
  let steps = 0;
  for (const [name, body] of jobs) {
    const lines = keeping(body);
    assert.deepEqual(lines.filter((line) => /actions\/cache/i.test(line)), [], `ci.yml, the job \`${name}\` keeps a build through actions/cache, under a name that no test holds to cargo's build profiles. Keep it through Swatinem/rust-cache, as the jobs \`lint\` and \`test\` do, with \`prefix-key: \${{ needs.scope.outputs.kept }}\``);
    const named = [...body.matchAll(/^ {8}uses: Swatinem\/rust-cache@\S+ # \S+\n {8}with:\n {10}prefix-key: \$\{\{ needs\.scope\.outputs\.kept \}\}\n/gm)].length;
    assert.equal(named, lines.length, `ci.yml, the job \`${name}\`: a step that keeps a build uses \`Swatinem/rust-cache@<commit> # <version>\`, spelt so, has \`with:\` right after \`uses:\`, and \`prefix-key: \${{ needs.scope.outputs.kept }}\` as its first line`);
    if (lines.length) assert.match(body, /^ {4}needs: (scope|\[(.*, )?scope(, .*)?\])$/m, `ci.yml: the job \`${name}\` keeps a build, so it waits for \`scope\`, which names the build`);
    steps += lines.length;
  }
  assert.equal(steps, 3, "ci.yml: three steps keep a build, the one of the lint, the one of the tests and the one of the examples. A step that keeps another is held in this test first");
  // The step of the lint is held to its lines, as those of the tests and of the examples are above:
  // it keeps a build where the change builds, and on the main branch alone.
  const lint = [
    "      - name: Keep what was built between runs",
    "        if: needs\\.scope\\.outputs\\.rust != 'none'",
    "        uses: Swatinem/rust-cache@[0-9a-f]{40} # \\S+",
    "        with:",
    "          prefix-key: \\$\\{\\{ needs\\.scope\\.outputs\\.kept \\}\\}",
    "          shared-key: lint",
    "          save-if: \\$\\{\\{ github\\.ref == 'refs/heads/main' \\}\\}",
  ];
  assert.match(jobs.get("lint"), new RegExp(`^${lint.join("\\n")}\\n(?=(?:[ \\t]*\\n)* {6}[-#])`, "m"), "ci.yml, the job `lint`: the step that keeps a build has these lines and no more. Set it back to them, or change this test in the same change");
  // No other workflow keeps a build, by this action or by another.
  const folder = path.join(root, ".github", "workflows");
  for (const file of fs.readdirSync(folder).filter((name) => /\.ya?ml$/.test(name) && name !== CI_WORKFLOW)) {
    assert.deepEqual(keeping(fs.readFileSync(path.join(folder, file), "utf8").replace(/\r\n/g, "\n")), [], `.github/workflows/${file} keeps a build. Only ci.yml keeps one, under the name that tools/ci/kept.mjs makes from cargo's build profiles, and this test holds it there. The test and the script belong to block B02, so a workflow of another block that keeps a build needs a change of B02: ask for it with a contract-change ticket`);
  }
});

// The jobs of a workflow, each its name and its lines up to the next job.
const jobsOf = (text) => {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const jobs = [];
  for (const line of lines.slice(lines.indexOf("jobs:") + 1)) {
    const job = /^ {2}([\w-]+):$/.exec(line);
    if (job) jobs.push([job[1], []]);
    else if (jobs.length && (/^ {4}/.test(line) || line.trim() === "")) jobs.at(-1)[1].push(line);
    else if (/^\S/.test(line)) break;
  }
  return jobs.map(([name, body]) => [name, body.join("\n")]);
};

// The steps of a job, each the lines of one step from its `- ` to its last line indented deeper,
// without the comments between steps.
const stepsOf = (text) => {
  const steps = [];
  let step = null;
  for (const line of text.split("\n")) {
    if (/^ {6}- /.test(line)) steps.push((step = [line]));
    else if (step && /^ {8,}\S/.test(line)) step.push(line);
    else step = null;
  }
  return steps;
};

test("just is installed at one version in every workflow, and on Windows by the script that holds its zip to a checksum", () => {
  // The action unpacks the zip of just with an unzip that the Windows images lack since
  // 20261207.335.1 (actions/runner-images#15504): eight jobs on that image failed so, and none passed.
  const script = fs.readFileSync(path.join(root, "tools", "ci", "install-just.ps1"), "utf8");
  const version = /^\$version = '(\d+\.\d+\.\d+)'\r?$/m.exec(script)?.[1];
  assert.ok(version, "tools/ci/install-just.ps1 names the version of just in a line `$version = '<x.y.z>'`");
  assert.match(script, /^\$sha256 = '[0-9a-f]{64}'\r?$/m, "tools/ci/install-just.ps1 names the SHA-256 of the zip in a line `$sha256 = '<64 hex digits>'`");
  const INSTALL = /^ {8}uses: taiki-e\/install-action@/;
  const BY_ACTION = "        if: runner.os != 'Windows'";
  const BY_SCRIPT = ["        if: runner.os == 'Windows'", "        shell: pwsh", "        run: ./tools/ci/install-just.ps1"];
  const folder = path.join(root, ".github", "workflows");
  const onWindows = [];
  for (const file of fs.readdirSync(folder).filter((name) => /\.ya?ml$/.test(name))) {
    const text = fs.readFileSync(path.join(folder, file), "utf8").replace(/\r\n/g, "\n");
    for (const [, named] of text.matchAll(/\bjust@([^\s,]+)/g)) assert.equal(named, version, `.github/workflows/${file} installs just ${named}, where tools/ci/install-just.ps1 installs ${version} on Windows. Name one version in both.`);
    const jobs = jobsOf(text);
    assert.equal(jobs.filter(([, body]) => /^ {4}runs-on:/m.test(body)).length, (text.match(/^ {4}runs-on:/gm) || []).length, `.github/workflows/${file}: the reading of the jobs misses one`);
    for (const [job, body] of jobs) {
      const windows = /\bwindows-/.test(body);
      const steps = stepsOf(body);
      steps.forEach((step, at) => {
        const where = `.github/workflows/${file}, the job \`${job}\`, the step "${step[0].replace(/^ {6}- (name: )?/, "")}"`;
        const byAction = step.some((line) => INSTALL.test(line)) && step.some((line) => /^ {10}tool: .*\bjust@/.test(line));
        const byScript = step.some((line) => line.includes("install-just.ps1"));
        if (byAction && windows) {
          assert.ok(step.includes(BY_ACTION), `${where} installs just through the action in a job that runs on Windows. Give it \`if: runner.os != 'Windows'\`, and the step of the script after it.`);
          assert.deepEqual((steps[at + 1] || []).slice(1), BY_SCRIPT, `${where}: the step right after it installs just on Windows by the script, with these lines.`);
          onWindows.push(`${file} ${job}`);
        }
        if (byScript) assert.ok(windows && steps[at - 1]?.includes(BY_ACTION), `${where} runs the script of just. It belongs right after the step that installs just through the action where the job is not on Windows.`);
      });
    }
  }
  assert.ok(onWindows.length > 0, "no job of the workflows installs just on Windows: the reading of the jobs or the steps misses them");
});

test("the deny config leaves out RUSTSEC-2026-0620 only while the build runs on a stable toolchain and sets no flag of the backend of curve25519-dalek", () => {
  // RUSTSEC-2026-0620 lies in the AVX-512 backend of curve25519-dalek. From 4.0.0 to 4.1.3 the crate
  // picks that backend at run time, with no flag, only where a nightly compiler built it, and a later
  // 4.x builds it only under the flag `curve25519_dalek_backend` on a nightly compiler. The reason in
  // .config/deny.toml holds while rust-toolchain.toml names a stable release, while no RUSTFLAGS, cargo
  // config, workflow, recipe or script of the repository names a nightly toolchain, and while none of
  // them sets that flag or RUSTC_BOOTSTRAP, and while Cargo.lock keeps curve25519-dalek on 4.x. A Markdown
  // page describes and builds nothing.
  const LEFT_OUT = ["RUSTSEC-2026-0620"];
  const FLAG = ["curve25519", "dalek", "backend"].join("_");
  const NIGHTLY = /\+nightly\b|@nightly\b|\bnightly-\d{4}-\d{2}-\d{2}\b|\btoolchain:\s*["']?nightly\b|\bchannel\s*=\s*["']nightly|\bRUSTUP_TOOLCHAIN\b\s*(?::=|[:=])\s*["']?nightly|\brustup\s+(?:default|override\s+set|toolchain\s+install|install|run)\s+nightly\b|\bRUSTC_BOOTSTRAP\b|--cfg[\s=]+["']?nightly\b|toolchains[\\/]+nightly\b/;
  // In a workflow or an action, nightly also enters as a value of a matrix or a list: there a bare word
  // nightly is refused, but for the name and the group of the nightly workflow, a comment, and a part of
  // a path or a name such as tools/nightly/ or nightly-in.
  const NIGHTLY_IN_A_WORKFLOW = /^(?!\s*#)(?!\s*(?:name|group):\s*nightly\s*$).*(?<![\w./-])nightly(?![\w./-])/m;
  const deny = fs.readFileSync(path.join(root, ".config", "deny.toml"), "utf8").replace(/\r\n/g, "\n");
  const keys = [...deny.matchAll(/^\s*ignore\s*=/gm)];
  assert.equal(keys.length, 1, ".config/deny.toml holds one key ignore, under [advisories]");
  const list = deny.slice(keys[0].index).match(/^\s*ignore\s*=\s*\[\n([\s\S]*?)^\]/m);
  assert.ok(list, ".config/deny.toml writes its list ignore over lines, closed by a ] alone on its line");
  const ignored = [];
  for (const line of list[1].split("\n")) {
    if (/^\s*(#.*)?$/.test(line)) continue;
    const entry = line.match(/^\s*\{\s*id\s*=\s*"([^"]+)",\s*reason\s*=\s*"[^"]+"\s*\},?\s*$/);
    assert.ok(entry, `.config/deny.toml leaves out an advisory in a form that this test does not read: ${line.trim()}. Each entry is { id = "...", reason = "..." } on a line of its own`);
    ignored.push(entry[1]);
  }
  assert.deepEqual(ignored, LEFT_OUT, ".config/deny.toml leaves out an advisory that this test does not hold to its reason: add the check that keeps its reason true here, with its id");
  const toolchain = fs.readFileSync(path.join(root, "rust-toolchain.toml"), "utf8");
  assert.match(toolchain, /^channel = "(stable|\d+\.\d+(\.\d+)?)"\r?$/m, "rust-toolchain.toml names a stable release, as the reason of RUSTSEC-2026-0620 in .config/deny.toml says");
  const tracked = execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).split("\0").filter(Boolean);
  assert.deepEqual(tracked.filter((f) => /(^|\/)rust-toolchain(\.toml)?$/.test(f)), ["rust-toolchain.toml"], "the toolchain is named in rust-toolchain.toml at the root and in no other file of the toolchain, which rustup would read before it");
  // 5.0.0 has the flaw on a stable compiler as well, under the target features of AVX-512, so the entry
  // holds only while the lock keeps curve25519-dalek on 4.x.
  const lock = fs.readFileSync(path.join(root, "Cargo.lock"), "utf8").replace(/\r\n/g, "\n");
  for (const [, version] of lock.matchAll(/^name = "curve25519-dalek"\nversion = "([^"]+)"/gm)) {
    assert.ok(version.startsWith("4."), `Cargo.lock takes curve25519-dalek ${version}. .config/deny.toml leaves RUSTSEC-2026-0620 out only while the lock keeps it on 4.x`);
  }
  const own = new Set([".config/deny.toml", "tools/ci/ci.test.mjs"]);
  let read = 0;
  for (const file of tracked) {
    if (own.has(file) || file.endsWith(".md")) continue;
    let text;
    try {
      text = fs.readFileSync(path.join(root, file), "utf8");
    } catch {
      continue; // a file that git tracks and the checkout lacks, as a link that leads nowhere
    }
    read += 1;
    assert.ok(!text.includes(FLAG), `${file} names the flag \`${FLAG}\`, which builds the backend of curve25519-dalek that RUSTSEC-2026-0620 names. .config/deny.toml leaves that advisory out only while no file sets the flag`);
    if (/^\.github\/(workflows|actions)\//.test(file)) assert.ok(!NIGHTLY_IN_A_WORKFLOW.test(text.replace(/\r\n/g, "\n")), `${file} names nightly as a value, as a matrix or a list does, under which curve25519-dalek 4 can build the backend that RUSTSEC-2026-0620 names. .config/deny.toml leaves that advisory out only while the build runs on stable`);
    assert.ok(!NIGHTLY.test(text), `${file} names a nightly toolchain, under which curve25519-dalek 4 can build the backend that RUSTSEC-2026-0620 names. .config/deny.toml leaves that advisory out only while the build runs on stable`);
  }
  assert.ok(read > 100, `the test read ${read} files that git tracks: the reading of the checkout misses them`);
});

// ---- crates

test("each output of crates.mjs that the workflow reads is written, and a list of crates is never empty", (t) => {
  const dir = scratch(t);
  if (spawnSync("cargo", ["--version"], { cwd: dir, encoding: "utf8" }).status !== 0) return t.skip("cargo is not installed on this machine");
  const crates = { hive: ["hive-core"], "hive-core": [], "hive-kb": [], "hive-testkit": [] };
  write(dir, "Cargo.toml", `[workspace]\nresolver = "2"\nmembers = [${Object.keys(crates).map((c) => `"crates/${c}"`).join(", ")}]\n`);
  for (const [name, uses] of Object.entries(crates)) {
    write(dir, `crates/${name}/Cargo.toml`, `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\n${uses.map((u) => `${u} = { path = "../${u}" }\n`).join("")}`);
    write(dir, `crates/${name}/src/${name === "hive" ? "main" : "lib"}.rs`, name === "hive" ? "fn main() {}\n" : "");
  }
  const outputs = (...argv) => {
    write(dir, "output.txt", "");
    const ran = spawnSync(process.execPath, [path.join(here, "crates.mjs"), ...argv], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_OUTPUT: path.join(dir, "output.txt") } });
    assert.equal(ran.status, 0, ran.stdout + ran.stderr);
    return Object.fromEntries(fs.readFileSync(path.join(dir, "output.txt"), "utf8").trimEnd().split("\n").map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]));
  };
  assert.deepEqual(outputs("all", "hive"), { flags: "--workspace", doc: "--workspace", crates: "all", tests: "-p hive -p hive-testkit" });
  assert.deepEqual(outputs("all", "others"), { flags: "--workspace", doc: "--workspace", crates: "all", tests: "-p hive-core -p hive-kb" });
  assert.deepEqual(outputs("hive-kb", "hive"), { flags: "-p hive-kb", doc: "-p hive-kb", crates: "hive-kb", tests: "none" });
  assert.deepEqual(outputs("hive-kb", "others"), { flags: "-p hive-kb", doc: "-p hive-kb", crates: "hive-kb", tests: "-p hive-kb" });
  const some = outputs("hive-core", "hive");
  assert.deepEqual([some.crates, some.tests, outputs("hive-core", "others").tests], ["hive,hive-core,hive-testkit", "-p hive -p hive-testkit", "-p hive-core"]);
  assert.deepEqual(Object.keys(outputs("all")).sort(), ["crates", "doc", "flags"]);
  // Every output that a step of the workflow reads is one that the script writes there.
  const workflow = fs.readFileSync(path.join(root, ".github", "workflows", "ci.yml"), "utf8");
  const used = [...workflow.matchAll(/steps\.crates\.outputs\.([\w-]+)/g)].map((m) => m[1]);
  assert.deepEqual([...new Set(used)].sort(), Object.keys(some).sort());
  assert.match(workflow, /^ {8}if: steps\.crates\.outputs\.doc != 'none'$/m, "only the word passes over the examples");
  // What the script writes, the shards take, and what they then say they ran is every chosen crate.
  for (const [scope, names] of [["all", Object.keys(crates)], ["hive-kb", ["hive-kb"]], ["hive-core", some.crates.split(",")]]) {
    const parts = PARTS.map((part) => {
      const { flags, tests } = outputs(scope, part);
      const asked = read(["1", "1", ...flags.split(" "), "--tests", ...tests.split(" ")]);
      assert.ok(asked, `${scope}, ${part}: ${flags} --tests ${tests}`);
      return { system: "linux", ...testedOf(asked.shard, asked.of, asked.tested) };
    });
    assert.deepEqual(untested(parts, names), [], scope);
  }
});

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

test("a crate whose tests run a program of another crate is chosen with that crate, and not with what depends on it", () => {
  // hive runs the program of hive-testkit, as the workspace has it. The kit is no dependency of
  // hive-router, so a change to hive-router alone chose hive without the kit: the tests of hive
  // found no program, and the skeleton built one in its test until nextest stopped it.
  assert.deepEqual(PROGRAMS.get("hive"), ["hive-testkit"]);
  const dev = (name) => ({ name, source: null, kind: "dev" });
  const workspace = { packages: [pkg("hive-core"), pkg("hive-router", "hive-core"), pkg("hive", "hive-router", dev("hive-testkit")), pkg("hive-testkit", "hive-core"), pkg("hive-tui", dev("hive-testkit")), pkg("hive-store", "hive-core")] };
  assert.deepEqual(affected(workspace, ["hive-router"]), ["hive", "hive-router", "hive-testkit"]);
  assert.equal(flagsOf(affected(workspace, ["hive"])), "-p hive -p hive-testkit");
  // The kit comes for its program alone: hive-tui, which depends on it, is not chosen with it.
  assert.deepEqual(affected(workspace, ["hive-tui"]), ["hive-tui"]);
  // A run that holds the kit already, by a change to it, is as it was.
  assert.deepEqual(affected(workspace, ["hive-testkit"]), ["hive", "hive-testkit", "hive-tui"]);
});

test("the two parts of the crates hold every crate once, and a crate that no list names is of the others", () => {
  const names = manifestsUnder(root).packages.map((p) => p.name);
  assert.deepEqual(HIVE_PART.filter((name) => !names.includes(name)), [], "a crate that the list names is one of the workspace");
  assert.deepEqual(PARTS.flatMap((part) => partOf(names, part)).sort(), [...names].sort());
  assert.deepEqual(partOf(["hive", "hive-core", "hive-new", "hive-testkit"], "hive"), ["hive", "hive-testkit"]);
  assert.deepEqual(partOf(["hive", "hive-core", "hive-new", "hive-testkit"], "others"), ["hive-core", "hive-new"]);
  assert.deepEqual(partOf(["hive-core"], "hive"), []);
  for (const argv of [["all", "hive", "others"], ["all", "hive-core"], ["all", ""]]) assert.equal(spawnSync(process.execPath, [path.join(here, "crates.mjs"), ...argv], { encoding: "utf8" }).status, 2, argv.join(" "));
});

// What ties a crate to the part `hive`, held against the crates of this repository.
test("a crate whose tests run the fake harness is in the part hive, and so is one that only that part turns a feature on for", () => {
  // The program of the harness is built with the tests of the kit, which the part `hive` holds. A
  // test of the part `others` that ran it would build it itself, which takes minutes.
  const crates = manifestsUnder(root).packages;
  const calls = new Set();
  const walk = (name, dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory()) walk(name, path.join(dir, e.name));
      else if (e.name.endsWith(".rs") && runsHarness(fs.readFileSync(path.join(dir, e.name), "utf8"))) calls.add(name);
    }
  };
  for (const { name, manifest_path } of crates) for (const folder of ["src", "tests"]) if (fs.existsSync(path.join(path.dirname(manifest_path), folder))) walk(name, path.join(path.dirname(manifest_path), folder));
  for (const text of ["hive_testkit::fake::args::program()", "use hive_testkit::fake::args::{DIALECT, program};", "use hive_testkit::fake::args::*;\nlet it = program().unwrap();", "hive_testkit::suite::launches!(fixture);", "use hive_testkit::{\n    runner,\n    suite::Fixture,\n};"]) assert.ok(runsHarness(text), text);
  for (const text of ["use hive_testkit::runner::home::Home;", "use hive_adapter::suite::StandIn;", "fn program() {}\nprogram();"]) assert.ok(!runsHarness(text), text);
  assert.ok(calls.has("hive-claude"), "the test finds the crates that ask the kit for the program");
  assert.deepEqual(partOf([...calls], "others"), [], "the tests of these crates run the fake harness: name them in HIVE_PART of tools/ci/crates.mjs");
  // The features of the crates of Hive that each manifest turns on, with those that they bring:
  // cargo turns a feature on for every crate of one build, and builds only what a part asks for.
  const manifests = new Map(crates.map(({ name, manifest_path }) => [name, featuresOf(fs.readFileSync(manifest_path, "utf8"))]));
  const on = (names) => {
    const found = new Set();
    const seen = new Set(names);
    const queue = [...names].map((name) => [name, true]);
    while (queue.length) {
      const [name, tested] = queue.pop();
      for (const { crate, features, dev } of manifests.get(name).uses) {
        if (dev && !tested) continue;
        for (const feature of features) {
          found.add(`${crate}/${feature}`);
          for (const more of manifests.get(crate).features.get(feature) ?? []) if (/^hive[\w-]*\//.test(more)) found.add(more);
        }
        if (!seen.has(crate)) (seen.add(crate), queue.push([crate, false]));
      }
    }
    return found;
  };
  const names = crates.map((p) => p.name);
  const others = on(partOf(names, "others"));
  const missing = [...on(partOf(names, "hive"))].filter((feature) => partOf([feature.split("/")[0]], "others").length && !others.has(feature));
  assert.deepEqual(missing, [], "the part hive alone turns these features on, so the tests of their crates would run without them: name the crates in HIVE_PART of tools/ci/crates.mjs");
  assert.ok(on(["hive"]).has("hive-vault/testing"), "the test reads the features that a manifest turns on");
});

// Does a file of Rust run the fake harness of the kit? It asks the kit for the program, by its path
// or by the bare name, or it uses the suite of the kit, whose tests launch the harness.
function runsHarness(text) {
  return /\bargs::program\b|\bargs::\{[^}]*\bprogram\b|\bhive_testkit::(\{[^;]*\b)?suite\b/.test(text) || (/\bhive_testkit\b/.test(text) && /\bprogram\(\)/.test(text));
}

// What a manifest says of features: the crates of Hive that it uses, each with the features that it
// turns on and whether its tests alone use it, and its own features with what they bring. A crate
// stands on a line of its own or as a table, and a list may go over several lines. A form that is
// not read here fails, so that no feature is passed over unseen.
function featuresOf(manifest) {
  const uses = [];
  const features = new Map();
  const words = (text) => [...(text ?? "").matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  // The lines without their comments, a value that goes over several of them as one.
  const lines = [];
  let open = "";
  for (const raw of manifest.split(/\r?\n/)) {
    const line = `${open} ${raw.replace(/^((?:[^"#]|"[^"]*")*)#.*$/, "$1")}`.trim();
    const bare = line.replace(/"[^"]*"/g, "");
    open = (bare.match(/[[{]/g) ?? []).length > (bare.match(/[\]}]/g) ?? []).length ? line : "";
    if (!open && line) lines.push(line);
  }
  assert.equal(open, "", "a list or a table of the manifest is not closed");
  let table = "";
  let use = null;
  for (const line of lines) {
    if (line.startsWith("[")) {
      table = line.replace(/^\[+|\]+$/g, "").trim();
      const own = table.match(/(?:^|\.)((?:dev-|build-)?dependencies)\.(.+)$/);
      use = own && /^hive[\w-]*$/.test(own[2]) ? { crate: own[2], features: [], dev: own[1] === "dev-dependencies" } : null;
      if (use) uses.push(use);
      continue;
    }
    if (use) {
      if (/^features\s*=/.test(line)) use.features = words(line);
      continue;
    }
    if (/(^|\.)(dev-|build-)?dependencies$/.test(table)) {
      const one = line.match(/^(hive[\w-]*)\s*=\s*\{(.*)\}$/);
      if (one) uses.push({ crate: one[1], features: words(one[2].match(/(?:^|[\s,])features\s*=\s*\[([^\]]*)\]/)?.[1]), dev: /dev-dependencies$/.test(table) });
      else assert.ok(!/^"?hive|"hive[\w-]*"/.test(line), `the test cannot read this line of a manifest: ${line}`);
      if (one) assert.ok(!/\bpackage\s*=/.test(one[2]), `the test cannot read this line of a manifest: ${line}`);
      continue;
    }
    if (table === "features") {
      const own = line.match(/^"?([\w-]+)"?\s*=\s*\[(.*)\]$/);
      assert.ok(own, `the test cannot read this line of a manifest: ${line}`);
      features.set(own[1], words(own[2]));
    }
  }
  return { uses, features };
}

test("the features of a manifest are read as tables and over several lines, and another form fails", () => {
  const read = featuresOf('[package]\nname = "x" # a [name\n\n[features]\nsuite = [\n  "hive-core/testing", # why\n  "dep:serde",\n]\n\n[dependencies]\nhive-core = { path = "../hive-core", features = [\n  "a",\n  "b",\n] }\nserde = "1"\n\n[dev-dependencies.hive-store]\npath = "../hive-store"\nfeatures = ["suite"]\n\n[target.\'cfg(target_os = "linux")\'.dependencies]\nhive-vault = { path = "../hive-vault", features = ["testing"] }\n');
  assert.deepEqual([...read.features], [["suite", ["hive-core/testing", "dep:serde"]]]);
  assert.deepEqual(read.uses, [{ crate: "hive-core", features: ["a", "b"], dev: false }, { crate: "hive-store", features: ["suite"], dev: true }, { crate: "hive-vault", features: ["testing"], dev: false }]);
  for (const text of ['[dependencies]\nhive-core.features = ["a"]\n', '[dependencies]\ncore = { package = "hive-core", path = "../hive-core" }\n', '[dependencies]\nhive-core = { path = "../hive-core"\n', "[features]\nsuite = other\n"]) assert.throws(() => featuresOf(text), assert.AssertionError, text);
});

// ---- the tests under coverage

test("the tests and the report are two commands of cargo, each for the chosen crates", () => {
  assert.deepEqual(commands("2", "2", ["-p", "hive-core", "-p", "hive-store"]), {
    tests: ["llvm-cov", "nextest", "--locked", "--no-tests=pass", "--partition", "slice:2/2", "--no-report", "-p", "hive-core", "-p", "hive-store"],
    report: ["llvm-cov", "report", "--lcov", "--output-path", "target/lcov.info", "--failure-mode", "all", "-p", "hive-core", "-p", "hive-store"],
  });
  assert.deepEqual(commands("1", "1", ["--workspace"]).tests.slice(-2), ["--no-report", "--workspace"]);
  assert.deepEqual(commands("1", "1", ["--workspace"]).report, ["llvm-cov", "report", "--lcov", "--output-path", "target/lcov.info", "--failure-mode", "all"]);
  // The crates whose tests run, where they are not all of the chosen ones: the report is one of all.
  assert.deepEqual(commands("1", "2", ["--workspace"], ["-p", "hive"]).tests.slice(-3), ["--no-report", "-p", "hive"]);
  assert.deepEqual(commands("1", "2", ["--workspace"], ["-p", "hive"]).report, commands("1", "2", ["--workspace"]).report);
  assert.deepEqual(commands("1", "2", ["-p", "hive", "-p", "hive-core"], ["-p", "hive"]).report.slice(-4), ["-p", "hive", "-p", "hive-core"]);
  // A wrong call is refused before cargo is started.
  for (const argv of [["1", "2", "--workspace", "--tests"], ["1", "2", "-p", "hive", "--tests"], ["1", "2", "-p", "hive", "--tests", ""], ["1", "2", "--workspace", "--tests", "none"], ["1", "2", "none"], ["1", "2", "-p", "hive", "--tests", "none", "-p", "hive"], ["1", "2", "--tests"], ["1", "2", "--tests", "-p", "hive"], ["1", "2", "--workspace", "--tests", "--workspace"], ["1", "2", "--workspace", "--tests", "hive"], ["1", "2", "--workspace", "--tests", "-p", "hive", "--tests"], [], ["0", "2", "--workspace"], ["3", "2", "--workspace"], ["1", "2"], ["1", "2", "--workspace", "--no-fail-fast"], ["1", "2", "-p"], ["1", "2", "-p", "a b"]]) {
    const called = spawnSync(process.execPath, [path.join(here, "cover.mjs"), ...argv], { encoding: "utf8" });
    assert.equal(called.status, 2, argv.join(" "));
    assert.match(called.stderr, /^Usage: /);
  }
  // The word `none` is the one way to say that a shard has no test, and a shard says what it ran.
  assert.deepEqual(read(["1", "2", "-p", "hive-core", "--tests", NONE]), { shard: "1", of: "2", packages: ["-p", "hive-core"], tested: [] });
  assert.deepEqual(read(["1", "2", "--workspace", "--tests", "-p", "hive"]).tested, ["-p", "hive"]);
  assert.deepEqual(read(["1", "1", "--workspace"]).tested, ["--workspace"]);
  assert.deepEqual(testedOf("1", "2", ["-p", "hive", "-p", "hive-vault"]), { slice: 1, slices: 2, crates: ["hive", "hive-vault"] });
  assert.deepEqual(testedOf("1", "1", []), { slice: 1, slices: 1, crates: [] });
  assert.deepEqual(testedOf("1", "1", ["--workspace"]), { slice: 1, slices: 1, crates: "all" });
});

test("a run that builds the tests of the kit tells every test where the programs of the kit are", () => {
  const target = path.resolve("target");
  const at = (name) => path.join(target, "llvm-cov-target", "debug", name);
  const both = { HIVE_FAKE_HARNESS: at("hive-fake-harness"), HIVE_FAKE_CARRIER_PROGRAM: at("hive-fake-carrier") };
  assert.deepEqual(programs(["--workspace"], target, {}, false), both);
  assert.deepEqual(programs(["-p", "hive", "-p", "hive-testkit"], target, {}, false), both);
  assert.equal(programs(["--workspace"], target, {}, true).HIVE_FAKE_HARNESS, at("hive-fake-harness.exe"));
  // Cargo builds no program of the kit for the tests of the other crates.
  assert.deepEqual(programs(["-p", "hive"], target, {}, false), {});
  assert.deepEqual(programs([], target, {}, false), {});
  // What the caller named stays as it is.
  assert.deepEqual(programs(["--workspace"], target, { HIVE_FAKE_HARNESS: "/elsewhere/one" }, false), { HIVE_FAKE_CARRIER_PROGRAM: both.HIVE_FAKE_CARRIER_PROGRAM });
  // Each variable is one that the kit reads, and each program one that it builds.
  const kit = path.join(here, "../../crates/hive-testkit");
  const manifest = fs.readFileSync(path.join(kit, "Cargo.toml"), "utf8");
  const sources = ["src/fake/args.rs", "src/nodes/carrier/fake.rs"].map((file) => fs.readFileSync(path.join(kit, file), "utf8"));
  assert.deepEqual(new Map(sources.map((text) => [text.match(/^pub const PROGRAM_VAR: &str = "(\w+)";$/m)[1], text.match(/^pub const PROGRAM: &str = "([\w-]+)";$/m)[1]])), PROGRAM_VARS);
  for (const program of PROGRAM_VARS.values()) assert.ok(manifest.includes(`[[bin]]\nname = "${program}"\n`) || manifest.includes(`[[bin]]\r\nname = "${program}"\r\n`), program);
});

// The script starts `cargo` by its bare name, which on Windows finds a program alone and no script.
test("the tests are started with the programs of the kit named, below the target folder that cargo says", { skip: process.platform === "win32" }, (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-cover-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.writeFileSync(path.join(root, "cargo"), `#!/bin/sh\ncase "$1 $2" in\n"metadata --no-deps") echo '{"target_directory":"/away/target"}' ;;\n"llvm-cov nextest") echo "$HIVE_FAKE_HARNESS|$HIVE_FAKE_CARRIER_PROGRAM" > named ;;\nesac\n`, { mode: 0o755 });
  const env = { ...process.env, PATH: `${root}${path.delimiter}${process.env.PATH}` };
  for (const name of PROGRAM_VARS.keys()) delete env[name];
  const named = (...tests) => {
    const ran = spawnSync(process.execPath, [path.join(here, "cover.mjs"), "1", "1", "--workspace", "--tests", ...tests], { cwd: root, env, encoding: "utf8" });
    assert.equal(ran.status, 0, ran.stderr);
    return fs.readFileSync(path.join(root, "named"), "utf8").trim();
  };
  assert.equal(named("-p", "hive", "-p", "hive-testkit"), "/away/target/llvm-cov-target/debug/hive-fake-harness|/away/target/llvm-cov-target/debug/hive-fake-carrier");
  assert.equal(named("-p", "hive-core"), "|");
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
  // A shard whose part holds no chosen crate starts no cargo, and sends an empty report.
  const none = cargo();
  assert.deepEqual(cover("1", "2", ["-p", "hive-core"], none.run, []), { code: 0, empty: true });
  assert.deepEqual(none.asked, []);
  // A step that a signal ended has no code, and that is a failure too.
  assert.deepEqual(cover("1", "2", ["--workspace"], cargo({ status: null }).run), { code: 1 });
  assert.equal(cover("1", "2", ["--workspace"], cargo({ status: 0 }, { status: null, stderr: "" }).run).code, 1);
});

test("a profile that cannot be read is left out of the report and named, and a shard with none to read fails", () => {
  // What the merge of the profiles writes of a profile whose process was killed while it wrote
  // it, as a run of the merge queue on macOS wrote it, on an invented path.
  const CORRUPT = "warning: /work/target/llvm-cov-target/hive-4021-1234_1.profraw: invalid instrumentation profile data (file header is corrupt)";
  const OTHER = "warning: /work/target/llvm-cov-target/hive-4022-1234_2.profraw: invalid instrumentation profile data (file header is corrupt)";
  assert.deepEqual(warnings(`${CORRUPT}\r\n  Finished report\n${OTHER}\n`), [CORRUPT, OTHER]);
  assert.deepEqual(warnings("error: no profile can be merged\n"), []);
  assert.deepEqual(warnings(""), []);
  const cargo = (...steps) => ({ run: () => steps.shift() });
  // The merge left out the unreadable ones and measured the rest: the report passed, and says what
  // it left out.
  assert.deepEqual(cover("1", "2", ["--workspace"], cargo({ status: 0 }, { status: 0, stderr: `${CORRUPT}\n${OTHER}\n` }).run), { code: 0, warned: [CORRUPT, OTHER] });
  // Every profile was unreadable: the merge fails, and the shard with it.
  const none = `${CORRUPT}\nerror: no profile can be merged\nerror: failed to merge profile data: process didn't exit successfully (exit status: 1)\n`;
  assert.deepEqual(cover("1", "2", ["--workspace"], cargo({ status: 0 }, { status: 1, stderr: none }).run), { code: 1, stderr: none });
  // The log names every one, each as a JSON string, so that the runner reads no line as a command.
  assert.deepEqual(told([CORRUPT]), [
    "The report warned once. The merge of the profiles left out each profile that it could not read, as one whose process was killed while it wrote it, and measured the rest:",
    `  ${JSON.stringify(CORRUPT)}`,
  ]);
  const loud = "warning: ::error::x.profraw: 100% corrupt";
  assert.deepEqual(told([CORRUPT, loud]).slice(1), [`  ${JSON.stringify(CORRUPT)}`, '  "warning: ::error::x.profraw: 100% corrupt"']);
  assert.match(told([CORRUPT, OTHER])[0], /^The report warned 2 times\. /);
  // One annotation, on one line, with the first and the count of the others.
  assert.equal(annotation([CORRUPT]), `::warning title=The report of coverage warned::The report of coverage warned once, first: ${CORRUPT}.`);
  assert.equal(annotation([loud, CORRUPT, OTHER]), "::warning title=The report of coverage warned::The report of coverage warned 3 times, first: warning: ::error::x.profraw: 100%25 corrupt. The log of the job names the other 2.");
  assert.equal(annotation(["warning: a\r\n::error::b"]).split("\n").length, 1);
  assert.match(annotation(["warning: a\r\n::error::b"]), /a%0D%0A::error::b\.$/);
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

test("the merge asks each system for every slice of the tests of each crate, and for what the scope chose", () => {
  const part = (system, slice, slices, ...crates) => ({ system, slice, slices, crates });
  const whole = [part("linux", 1, 1, "hive"), part("linux", 1, 1, "hive-core"), part("windows", 1, 2, "hive"), part("windows", 2, 2, "hive"), part("windows", 1, 1, "hive-core")];
  const names = ["hive", "hive-core"];
  assert.deepEqual(untested(whole, names), []);
  assert.deepEqual(untested([{ system: "linux", slice: 1, slices: 1, crates: "all" }], names), []);
  // Each part left out, and each run twice, is found on its own system.
  whole.forEach((p, i) => {
    for (const parts of [whole.filter((_, j) => j !== i).concat(part(p.system, 1, 1)), [...whole, p]]) {
      const found = untested(parts, names);
      assert.equal(found.length, 1, JSON.stringify(parts));
      assert.ok(found[0].startsWith(`${p.crates[0]} on ${p.system}: `), found[0]);
    }
  });
  assert.deepEqual(untested(whole, ["hive"]), ["hive-core on linux: its tests ran, and it is no crate that was measured", "hive-core on windows: its tests ran, and it is no crate that was measured"]);
  assert.equal(outOfScope("all", "all", names), null);
  assert.equal(outOfScope(["hive"], names, names), null, "a crate that depends on the change is measured too");
  assert.equal(outOfScope(["removed"], "all", names), null);
  for (const [scope, measured, crates] of [["all", [], names], ["all", ["hive"], names], [["hive"], [], names], [["hive"], ["hive-core"], names], [["removed"], ["hive"], names], ["all", "all", []]]) assert.equal(typeof outOfScope(scope, measured, crates), "string", JSON.stringify([scope, measured]));
});

test("the merge fails where a crate is under its floor, where a part is missing and where the parts disagree", (t) => {
  const dir = scratch(t);
  const part = (name, report, crates) => (write(dir, `parts/${name}/lcov.info`, report), write(dir, `parts/${name}/crates.txt`, `${crates}\n`), tested(name, 1, 1, ["hive-core"]));
  const tested = (name, slice, slices, crates) => write(dir, `parts/${name}/tested.json`, JSON.stringify({ slice, slices, crates }));
  write(dir, "crates/hive-core/Cargo.toml", "");
  const covered = (hits) => ["SF:crates/hive-core/src/lib.rs", ...hits.map((h, i) => `DA:${i + 1},${h}`), "end_of_record", ""].join("\n");
  write(dir, "coverage.toml", "default = 60\nsmallest = 4\n");
  const run = (...argv) => spawnSync(process.execPath, [path.join(here, "coverage.mjs"), ...argv], { cwd: dir, encoding: "utf8", env: { ...process.env, GITHUB_STEP_SUMMARY: "" } });
  part("linux-1", covered([1, 0, 0, 0]), "hive-core");
  part("windows-1", covered([0, 1, 0, 0]), "hive-core");
  const under = run("merge", "parts", "--scope", "hive-core", "--expect", "2");
  assert.equal(under.status, 1, under.stdout + under.stderr);
  assert.match(under.stdout, /^Line coverage, merged from 2 parts\. One crate is under the floor: hive-core at 50\.0 %, floor 60 %\.\n/);
  assert.match(under.stdout, /\| `hive-core` \| 4 \| 2 \| \*\*50\.0 %\*\* \| 60 % \|/);
  // The same crate is not judged where the floor file asks for more lines than the crate has.
  write(dir, "small.toml", "default = 60\nsmallest = 5\n");
  const small = run("merge", "parts", "--scope", "hive-core", "--expect", "2", "--floors", "small.toml");
  assert.equal(small.status, 0, small.stdout + small.stderr);
  assert.match(small.stdout, /^Line coverage, merged from 2 parts\. No measured crate has enough lines to be judged\.\n/);
  assert.match(small.stdout, /\| `hive-core` \| 4 \| 2 \| 50\.0 % \| not judged \|\n\nA crate with fewer than 5 lines to measure is not judged: coverage\.toml\.\n/);
  part("macos-1", covered([0, 0, 1, 0]), "hive-core");
  const fine = run("merge", "parts", "--scope", "hive-core", "--expect", "3", "--out", "merged/lcov.info");
  assert.equal(fine.status, 0, fine.stdout + fine.stderr);
  assert.match(fine.stdout, /Every judged crate is at or above its floor\./);
  assert.ok(!fine.stdout.includes("not judged"), fine.stdout);
  assert.match(fs.readFileSync(path.join(dir, "merged", "lcov.info"), "utf8"), /^SF:crates\/hive-core\/src\/lib\.rs\n.*DA:1,1\nDA:2,1\nDA:3,1\nDA:4,0\nLF:4\nLH:3\n/s);
  const missing = run("merge", "parts", "--scope", "hive-core", "--expect", "8");
  assert.equal(missing.status, 2);
  assert.match(missing.stderr, /^8 parts were expected and 3 are there: linux-1, macos-1, windows-1\. A test job did not send its report\.\n/);
  // A list of tests that was lost on its way is no run that passed.
  const stopped = (says, scope = "hive-core") => {
    const r = run("merge", "parts", "--expect", "3", "--scope", scope);
    assert.equal(r.status, 2, r.stdout + r.stderr);
    assert.match(r.stderr, says);
  };
  tested("macos-1", 1, 1, []);
  stopped(/^The parts did not run the tests of every measured crate once on each system:\n {2}hive-core on macos: no part ran its tests\n$/);
  tested("macos-1", 1, 2, ["hive-core"]);
  stopped(/hive-core on macos: the parts ran slice 1 of 2 of its tests, and not each slice once/);
  write(dir, "parts/macos-1/tested.json", "");
  stopped(/^macos-1 does not say which tests it ran: tested\.json is missing or cannot be read\.\n/);
  tested("macos-1", 1, 1, ["hive-core"]);
  for (const scope of ["", "none"]) stopped(/^--scope is what the scope of the run chose/, scope);
  stopped(/^The scope of the run chose every crate, and the parts measured hive-core alone\.\n/, "all");
  for (const name of ["linux-1", "windows-1", "macos-1"]) part(name, "", "");
  stopped(/^No crate was measured, though the scope of the run chose some\.\n/);
  for (const name of ["linux-1", "windows-1"]) part(name, covered([1, 1, 1, 0]), "hive-core");
  part("macos-1", covered([0, 0, 1, 0]), "all");
  const split = run("merge", "parts", "--scope", "hive-core", "--expect", "3");
  assert.equal(split.status, 2);
  assert.match(split.stderr, /^The parts do not agree on the crates they measured/);
  assert.equal(run("merge", "nowhere", "--scope", "hive-core", "--expect", "1").status, 2);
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
  // The id of the test kit's seed session. Its near misses are made from it, since a token of nine
  // or seven digits is no short id, and the spelling check would read it as words.
  const id = "01a24abd";
  const short = patterns.find((p) => p !== commit && p.test(id));
  assert.ok(short, "a pattern matches the short id of a session");
  assert.ok(short.test(`the session ${id} ends`), "a short id inside a line of text");
  assert.equal(short.test(`${id}0`), false, "nine digits are no short id");
  assert.equal(short.test(id.slice(0, 7)), false, "seven digits are no short id");
  assert.equal(short.test("abdicate"), false, "a word with a letter past f is no short id");
});

// ---- the twins of the examples that do not compile

// A source file of one item, whose doc is these lines, each written after `/// `.
const documented = (...lines) => `${lines.map((line) => (line ? `/// ${line}` : "///")).join("\n")}\npub struct Share(u8);\n`;
// An example as the lines of a doc: its fence with its words, its lines, and the end of the fence.
const fenced = (words, ...lines) => ["```" + words, ...lines, "```"];
const made = ["use crate_a::Share;", "", "let share = Share::new(101);"];
const forged = ["use crate_a::Share;", "", "let share = Share(101);"];

test("an example that does not compile has a twin in its doc that differs from it in one line", () => {
  const text = documented("A share is made by `Share::new`:", "", ...fenced("", ...made), "", "and by nothing else (E0423):", "", ...fenced("compile_fail", ...forged));
  assert.deepEqual(problemsOf(text, "crates/a/src/lib.rs"), []);
  // The same with the twin after it, with words that rustdoc compiles, and with line ends of Windows.
  assert.deepEqual(problemsOf(documented(...fenced("compile_fail,E0423", ...forged), "", ...fenced("rust,no_run", ...made)).replace(/\n/g, "\r\n"), "crates/a/src/lib.rs"), []);
  const docs = docsOf(text);
  assert.deepEqual(docs.map((doc) => doc.examples.map((e) => [e.line, e.kind])), [[[3, "compiled"], [11, "refused"]]]);
  assert.deepEqual(compare(forged, made), { before: 2, after: 0, refused: 1, allowed: 1, shared: 1, places: [2], size: 2, one: true });
});

test("an example that does not compile has a twin that leaves out a run of lines whole", () => {
  const kind = ["use crate_a::Kind;", "", "struct Mine {}"];
  const implemented = [...kind, "", "impl Kind for Mine {", '    const NAME: &str = "mine";', "}"];
  assert.deepEqual(problemsOf(documented(...fenced("", ...kind), "", ...fenced("compile_fail,E0277", ...implemented)), "crates/a/src/lib.rs"), []);
  // A run in the middle, and a run at the start, a hidden line among them.
  assert.deepEqual(problemsOf(documented(...fenced("", "# use crate_a::Kind;", "struct Mine {}"), ...fenced("compile_fail", "# use crate_a::Kind;", "impl Kind for Mine {}", "struct Mine {}")), "f.rs"), []);
  assert.deepEqual(problemsOf(documented(...fenced("", "struct Mine {}"), ...fenced("compile_fail", "impl Kind for Mine {}", "struct Mine {}")), "f.rs"), []);
});

test("an example that does not compile and has no example that compiles in its doc has no twin", () => {
  const text = documented("A share is made by `Share::new`, and by nothing else (E0423):", "", ...fenced("compile_fail", ...forged));
  assert.deepEqual(problemsOf(text, "crates/a/src/lib.rs"), [`crates/a/src/lib.rs:3: the example that does not compile has no twin. Its doc, from line 1, holds no example that rustdoc compiles. ${TWIN_NEXT}`]);
  // A twin in the doc of another item, or of the module around it, is no twin of this one.
  const elsewhere = `//! The shares.\n//!\n${fenced("", ...made).map((l) => `//! ${l}`).join("\n")}\n\n/// The share.\n///\n${fenced("compile_fail", ...forged).map((l) => `/// ${l}`).join("\n")}\npub struct Share(u8);\n`;
  assert.deepEqual(problemsOf(elsewhere, "f.rs"), [`f.rs:11: the example that does not compile has no twin. Its doc, from line 9, holds no example that rustdoc compiles. ${TWIN_NEXT}`]);
  // A comment of four slashes is no doc, and a fence in it no twin.
  assert.deepEqual(problemsOf(documented(...fenced("compile_fail", ...forged)) + fenced("", ...made).map((l) => `//// ${l}`).join("\n"), "f.rs").length, 1);
});

test("an example that does not compile has no twin in an example that rustdoc does not compile", () => {
  for (const words of ["ignore", "ignore-windows", "text", "rust,ignore"]) {
    const text = documented(...fenced(words, ...made), "", ...fenced("compile_fail", ...forged));
    const ignored = ` Its doc holds an example that rustdoc does not compile, which counts as no twin: line 1 (\`${words}\`).`;
    assert.deepEqual(problemsOf(text, "f.rs"), [`f.rs:7: the example that does not compile has no twin. Its doc, from line 1, holds no example that rustdoc compiles.${ignored} ${TWIN_NEXT}`], words);
  }
  assert.deepEqual(["", "rust", "no_run", "should_panic", "edition2024", "rust,no_run", "rust should_panic"].map((w) => kindOf(w.split(/[\s,]+/).filter(Boolean))), new Array(7).fill("compiled"));
  assert.deepEqual(["ignore", "text", "toml", "sh", "rust,ignore"].map((w) => kindOf(w.split(/[\s,]+/).filter(Boolean))), new Array(5).fill(null));
});

test("an example that does not compile has no twin that differs from it in a second place", () => {
  const twin = ["use crate_a::Share;", "", "let share = Share::new(101);", "let more = 1;", "let half = Share::new(50);"];
  const refused = ["use crate_a::Share;", "", "let share = Share(101);", "let more = 1;", "let half = Share(50);"];
  const text = documented(...fenced("", ...twin), "", ...fenced("", "let far = 1;"), "", ...fenced("compile_fail", ...refused));
  assert.deepEqual(problemsOf(text, "f.rs"), [`f.rs:13: the example that does not compile has no twin that differs from it in one run of lines alone: the nearest, at line 1, differs from it at line 16 and again at line 18. ${TWIN_NEXT}`]);
  // An example that shares no line with it but empty ones holds no name of it, and is no twin.
  assert.deepEqual(problemsOf(documented(...fenced("", "", "let far = 1;"), ...fenced("compile_fail", "", "let share = Share(101);")), "f.rs"), [`f.rs:5: the example that does not compile has no twin that differs from it in one run of lines alone: the nearest, at line 1, shares no line with it that is not empty, so it holds no name of the example. ${TWIN_NEXT}`]);
  // A twin that holds every line of the example refuses nothing that the example refuses.
  assert.deepEqual(problemsOf(documented(...fenced("", ...forged, "let more = 1;"), ...fenced("compile_fail", ...forged)), "f.rs"), [`f.rs:7: the example that does not compile has no twin that differs from it in one run of lines alone: every line of it stands in the nearest, at line 1, so it refuses nothing that the twin allows: the twin only adds lines, at line 11. ${TWIN_NEXT}`]);
  assert.deepEqual(problemsOf(documented(...fenced("", ...forged), ...fenced("compile_fail", ...forged)), "f.rs"), [`f.rs:6: the example that does not compile has no twin that differs from it in one run of lines alone: every line of it stands in the nearest, at line 1, so it refuses nothing that the twin allows: the two are the same. ${TWIN_NEXT}`]);
});

test("every example that does not compile in the crates of this repository has its twin", () => {
  const { examples, problems } = checkTwins(root);
  assert.deepEqual(problems, []);
  assert.ok(examples > 0, "the check finds the examples of the crates");
  // The recipe runs the script, and the job of the lint runs the recipe.
  assert.match(fs.readFileSync(path.join(root, "justfile"), "utf8"), /^twins:\r?\n {4}node tools\/ci\/twins\.mjs\r?$/m);
  assert.match(fs.readFileSync(path.join(root, ".github", "workflows", "ci.yml"), "utf8"), /^ {2}lint:\r?\n(?: {4}.*\r?\n|\r?\n)*? {8}run: just twins\r?$/m);
});

test("the twins are checked as a program, also from a checkout whose path holds a space", (t) => {
  const dir = path.join(scratch(t), "a checkout");
  for (const name of ["twins.mjs", "main.mjs"]) write(dir, `tools/ci/${name}`, fs.readFileSync(path.join(here, name), "utf8"));
  write(dir, "crates/a/src/lib.rs", documented(...fenced("", ...made), "", ...fenced("compile_fail", ...forged)));
  const run = () => spawnSync(process.execPath, [path.join(dir, "tools", "ci", "twins.mjs")], { encoding: "utf8" });
  let ran = run();
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /^Each of the 1 examples that do not compile has its twin\.$/m);
  // And it ends with 1 and names the file where an example has none.
  write(dir, "crates/b/src/lib.rs", documented(...fenced("compile_fail", ...forged)));
  ran = run();
  assert.equal(ran.status, 1, ran.stderr);
  assert.match(ran.stderr, /^crates\/b\/src\/lib\.rs:1: the example that does not compile has no twin\./m);
  assert.match(ran.stdout, /^1 of 2 examples that do not compile have no twin\.$/m);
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
  // A contract change whose approval is not recorded: anybody can open one with the form.
  const unapproved = ticketFits("B01", 71, change("B01"), TICKETS, "write");
  assert.equal(unapproved.length, 1);
  assert.match(unapproved[0], /^The contract change #71 does not carry the label `approved`, so the person's approval is not recorded\. The person puts that label on, or an agent puts it on for the person: on the person's words for that ticket, given in the agent's session, or on a standing rule that the person gave for tickets of its kind\. An agent that puts the label on writes a comment on the ticket that quotes those words or names that rule, and gives the day on which the person said so\. The check does not start by itself when a ticket changes, so it is run again after that/);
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
  // The author is asked for where the answer turns on it: a contract change that fits in every other way.
  assert.equal(authorToAsk("B01", 71, change("B01", APPROVED), TICKETS), "a-writer");
  for (const none of [ticket({ user: { login: "a-writer", type: PERSON } }), { ...change("B01", APPROVED), pull_request: {} }, { ...change("B01", APPROVED), user: null }, null, MOVED, GONE]) assert.equal(authorToAsk("B01", 71, none, TICKETS), null);
  // The block's own ticket does not turn on its author, also where it carries the label of a contract change.
  assert.deepEqual(ticketFits("B02", 2, ticket({ user: { login: "a-stranger" } }), TICKETS, "none"), []);
  assert.equal(authorToAsk("B02", 2, { ...change("B02", APPROVED), labels: [{ name: "contract-change" }] }, TICKETS), null);
});

test("a contract change whose author cannot be read is refused before the permission is looked at, whatever permission is passed", () => {
  const refused = "The contract change #71 names no author that can be read. A contract change stands behind a change only where a person who may write wrote it. Such a proposal gets in when someone who may write files it again as a ticket of their own.";
  const unreadable = [undefined, null, {}, "a-writer", { type: PERSON }, { login: "", type: PERSON }, { login: 5, type: PERSON }, { login: null, type: PERSON }, { login: ["a-writer"], type: PERSON }];
  for (const user of unreadable) {
    const written = { ...change("B01", APPROVED), user };
    for (const permission of ["admin", "write", "read", "none", null]) assert.deepEqual(ticketFits("B01", 71, written, TICKETS, permission), [refused], `${JSON.stringify(user)} ${permission}`);
    // And no permission is asked for: not for an empty login, which would be a route without a name.
    assert.equal(authorToAsk("B01", 71, written, TICKETS), null, JSON.stringify(user));
  }
});

test("the permission of the author is asked for only where it decides, once everything else about the contract change fits", () => {
  const fits = change("B01", APPROVED);
  assert.equal(authorToAsk("B01", 71, fits, TICKETS), "a-writer");
  const other = {
    "without the label": change("B01"),
    closed: { ...fits, state: "closed" },
    "in the name of another block": change("B03", APPROVED),
    "with two headings": { ...fits, body: `${fits.body}\n### Made in the name of\n\nB01\n` },
    "of a bot": { ...fits, user: { login: "an-app[bot]", type: "Bot" } },
    "no contract change": ticket({ user: { login: "a-writer", type: PERSON }, labels: [{ name: APPROVED }], body: fits.body }),
  };
  for (const [what, t] of Object.entries(other)) {
    assert.equal(authorToAsk("B01", 71, t, TICKETS), null, what);
    // Without the permission the ticket is refused for what it is, and not for the permission.
    const problems = ticketFits("B01", 71, t, TICKETS, null);
    assert.equal(problems.length, 1, what);
    assert.ok(!problems[0].includes("who may not write to this repository"), `${what}: ${problems[0]}`);
  }
  assert.match(ticketFits("B01", 71, change("B01"), TICKETS, null)[0], /does not carry the label `approved`/);
});

test("a ticket that was deleted is gone, which is an answer and not a question that could not be asked", () => {
  assert.equal(GONE, "gone");
  assert.deepEqual(ticketFits("B01", 600, GONE, TICKETS, "write"), ["Ticket #600 has been deleted, so it is gone. A change stands on an open ticket of this repository."]);
});

test("the text of a ticket and of a pull request read the same with CRLF line ends as with LF", () => {
  assert.equal(textOf("a\r\nb\rc\n"), "a\nb\nc\n");
  assert.equal(textOf(null), "");
  const crlf = (t) => ({ ...t, body: t.body.replace(/\n/g, "\r\n") });
  for (const [block, t, permission] of [["B01", change("B01", APPROVED), "write"], ["B03", change("B01", APPROVED), "write"], ["B01", { ...change("B01", APPROVED), body: `<!--\n### Made in the name of\n\nB01\n-->\n${change("B01").body}` }, "write"], ["B01", change("B01"), "write"]]) {
    assert.deepEqual(ticketFits(block, 71, crlf(t), TICKETS, permission), ticketFits(block, 71, t, TICKETS, permission), block);
    assert.equal(authorToAsk(block, 71, crlf(t), TICKETS), authorToAsk(block, 71, t, TICKETS));
  }
  assert.deepEqual(ticketFits("B01", 71, crlf(change("B01", APPROVED)), TICKETS, "write"), []);
  // The text of a pull request.
  for (const body of ["## What changed\n\nText.\n\nBlock: B02\nTicket: #2\n", "Block: B02 \nTicket: #2\t\n", "Block: B02\nBlock: B03\nTicket: #2\n", "Block: B02\nTicket: #0\n", "Block: B02\n\nTicket: #71"]) {
    assert.deepEqual(namesOf(body.replace(/\n/g, "\r\n")), namesOf(body), JSON.stringify(body));
  }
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
  // Ids that are missing, or are no integers, are never the same repository.
  for (const [head, base] of [[{}, {}], [{ id: null }, { id: null }], [{ id: "1" }, { id: "1" }], [{ id: 1 }, {}], [{}, { id: 1 }], [{ id: 1.5 }, { id: 1.5 }], [{ id: 1 }, null]]) {
    assert.match(fromHere(pr(head, base)) ?? "", /^The forge does not name both repositories of pull request #7 by an id, so it cannot be said that its branch is in this repository\./, `${JSON.stringify(head)} ${JSON.stringify(base)}`);
  }
});

// A fetch as git fails it: an error whose stderr holds the words of git. `fetches` answers with the
// failures in turn and then with the answer, and counts its tries.
const failure = (stderr) => Object.assign(new Error("Command failed: git fetch"), { stderr });
const fetches = (...failures) => {
  const f = () => {
    f.tries++;
    if (f.tries <= failures.length) throw failures[f.tries - 1];
    return "fetched";
  };
  f.tries = 0;
  return f;
};
const timeout = failure("fatal: unable to access 'https://forge.example/o/r.git/': SSL connection timeout\n");

test("the gate fetches the commits of a change again at once where the network failed, three times in all", () => {
  assert.equal(FETCH_TRIES, 3);
  const twice = fetches(timeout, failure("fatal: the remote end hung up unexpectedly\nerror: RPC failed; curl 56 Recv failure: Connection reset by peer\n"));
  assert.equal(fetchTried(twice), "fetched");
  assert.equal(twice.tries, 3);
  const thrice = fetches(timeout, timeout, timeout, timeout);
  assert.throws(() => fetchTried(thrice), (e) => e === timeout);
  assert.equal(thrice.tries, 3);
  assert.equal(`The check could not run. ${unfetched(timeout)}`, "The check could not run. The commits of the change could not be fetched: fatal: unable to access 'https://forge.example/o/r.git/': SSL connection timeout");
  const answered = fetches();
  assert.equal(fetchTried(answered), "fetched");
  assert.equal(answered.tries, 1);
});

test("the gate does not fetch again where the fetch failed for another reason than the network", () => {
  const missing = failure("fatal: couldn't find remote ref refs/pull/7/head\n");
  const once = fetches(missing, missing);
  assert.throws(() => fetchTried(once), (e) => e === missing);
  assert.equal(once.tries, 1);
  assert.equal(unfetched(missing), "The commits of the change could not be fetched: fatal: couldn't find remote ref refs/pull/7/head");
  // Each of the words is the network, and so is git's own error where it has no stderr.
  for (const words of NETWORK) assert.ok(onNetwork(failure(`fatal: ${words}\n`)), words);
  assert.ok(onNetwork(failure("fatal: the remote end hung up unexpectedly\n")));
  assert.ok(onNetwork(new Error("fatal: unable to access 'https://forge.example/o/r.git/': Could not resolve host: forge.example")));
  assert.ok(onNetwork(failure("fatal: unable to access 'https://forge.example/o/r.git/': Failed to connect to forge.example port 443 after 21000 ms: Couldn't connect to server\n")));
  assert.ok(onNetwork(failure("fatal: unable to access 'https://forge.example/o/r.git/': OpenSSL SSL_read: Connection was reset, errno 10054\n")));
  // git writes "unable to access" before every failure of HTTP: a status that the forge answered is no failure of the network.
  for (const status of [401, 403, 502]) assert.ok(!onNetwork(failure(`fatal: unable to access 'https://forge.example/o/r.git/': The requested URL returned error: ${status}\n`)), String(status));
  for (const e of [failure("fatal: couldn't find remote ref main\n"), failure("fatal: Authentication failed\n"), new Error("spawn git ENOENT"), null]) assert.ok(!onNetwork(e), String(e?.stderr ?? e));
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
  // Routes that the forge answers with 410, as a ticket that was deleted.
  const gone = new Set();
  // Routes that the forge answers as given: route to [status, text].
  const raw = new Map();
  const elsewhere = { number: 1, state: "open", user: { login: "a-writer", type: PERSON }, labels: ["contract-change", APPROVED].map((name) => ({ name })), body: "### Made in the name of\n\nB01\n" };
  const asked = [];
  const server = http.createServer((req, res) => {
    asked.push(`${req.headers.authorization} ${req.url}`);
    if (raw.has(req.url)) return res.writeHead(raw.get(req.url)[0]).end(raw.get(req.url)[1]);
    if (gone.has(req.url)) return res.writeHead(410, { "content-type": "application/json" }).end(JSON.stringify({ message: "This issue was deleted" }));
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
  return { trusted, git, tickets, issues, permissions, moved, gone, raw, asked, gate, open, propose, enqueue, commit, land, named };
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

test("a contract change stands behind a change only once it carries the label `approved`", async (t) => {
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

test("the gate asks for the permission only where it decides, reads a deleted ticket as gone and a CRLF ticket as LF, and stops plainly on an answer that is no JSON", async (t) => {
  const f = await forge(t);
  const head = f.commit("contract", "main", { "plan/rates.mjs": `${fs.readFileSync(path.join(f.trusted, "plan", "rates.mjs"), "utf8")}// A note of B01.\n` });
  const route = "/repos/o/r/collaborators/a-writer/permission";
  const permissionAsked = () => f.asked.filter((a) => a.endsWith(route));
  // The forge refuses to answer for the permission. Where it is asked, that stops the check.
  f.raw.set(route, [403, JSON.stringify({ message: "Must have push access to view repository collaborators." })]);
  f.issues.set(510, { number: 510, ...change("B01") });
  f.issues.set(511, { number: 511, ...change("B01", APPROVED), state: "closed" });
  f.issues.set(512, { number: 512, ...change("B04", APPROVED) });
  for (const [number, said] of [[510, /The contract change #510 does not carry the label `approved`/], [511, /Ticket #511 is closed\./], [512, /The contract change #512 is made in the name of B04, and the pull request names B01\./]]) {
    const r = await f.propose(head, f.named("B01", number));
    assert.equal(r.status, 1, r.out);
    assert.match(r.out, said);
  }
  assert.deepEqual(permissionAsked(), [], "the permission is not asked for a ticket that fails on anything else");
  f.issues.set(513, { number: 513, ...change("B01", APPROVED) });
  const decides = await f.propose(head, f.named("B01", 513));
  assert.equal(decides.status, 2, decides.out);
  assert.equal(permissionAsked().length, 1, "where it decides, it is asked");
  // A success without a text, as a 204, is no answer that can be read.
  f.raw.set(route, [204, ""]);
  const blank = await f.propose(head, f.named("B01", 513));
  assert.equal(blank.status, 2, blank.out);
  assert.match(blank.out, /^The check could not run\. The tracker answered 204 for collaborators\/a-writer\/permission, with a text that is no JSON\.$/m);
  assert.ok(!/SyntaxError|\n\s+at /.test(blank.out), `no stack trace:\n${blank.out}`);
  f.raw.delete(route);
  // A ticket whose text was stored with CRLF reads as the same ticket with LF.
  f.issues.set(514, { number: 514, ...change("B01", APPROVED), body: change("B01").body.replace(/\n/g, "\r\n") });
  const crlf = await f.propose(head, f.named("B01", 514));
  assert.equal(crlf.status, 0, crlf.out);
  // A ticket that was deleted is an answer: the change does not stand on it.
  f.gone.add("/repos/o/r/issues/515");
  const deleted = await f.propose(head, f.named("B01", 515));
  assert.equal(deleted.status, 1, deleted.out);
  assert.match(deleted.out, /^Ticket #515 has been deleted, so it is gone\./m);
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

test("the gate refuses where one of its checks refuses, and has no answer where none refuses and one could not run", () => {
  assert.equal(statusOf(0, 0), 0);
  assert.equal(statusOf(1, 0), 1);
  assert.equal(statusOf(0, 1), 1);
  assert.equal(statusOf(2, 1), 1, "a refusal is an answer, whatever the other check says");
  assert.equal(statusOf(0, 2), 2);
  assert.equal(statusOf(2, 0), 2);
  assert.equal(statusOf(0, null), 2, "a check that a signal ended did not run to its end");
  assert.equal(statusOf(0, 3), 2);
});

// The guard of the contract freeze runs in the gate after the ownership check. The main branch of
// the test holds no frozen contract of the repository, only a ledger of its own, and gives it and
// the guard to B04, so that the ownership check lets these changes through and only the guard can
// stop them.
test("the gate runs the guard of the contract freeze from the main branch, so a change cannot loosen its own guard", async (t) => {
  const f = await forge(t);
  const read = (name) => fs.readFileSync(path.join(f.trusted, name), "utf8");
  const ledger = `# The ledger of the test.\nrun run.started 1 ${"a".repeat(64)} ${"b".repeat(64)}\n`;
  f.git("checkout", "--quiet", "main");
  for (const frozen of [GOLDEN, SCHEMA, DOCUMENT, ...FORMATS.map((x) => x.file)]) fs.rmSync(path.join(f.trusted, frozen), { recursive: true, force: true });
  write(f.trusted, LEDGER, ledger);
  write(f.trusted, "plan/owners.toml", read("plan/owners.toml").replace(/^B04 = \[$/m, 'B04 = [\n  "crates/hive-core/golden/**",\n  "tools/ci/frozen.mjs",'));
  f.git("add", "-A");
  f.git("commit", "--quiet", "-m", "a ledger of the test, and its paths given to B04");
  f.land();
  const main = f.git("rev-parse", "main");
  const changed = ledger.replace("b".repeat(64), "c".repeat(64));
  const guardLine = (head) => `\`node tools/ci/frozen.mjs --base ${main.slice(0, 9)} --head ${head.slice(0, 9)}\``;

  // A line more passes both checks.
  const adds = f.commit("adds", "main", { [LEDGER]: `${ledger}run run.ended 1 ${"d".repeat(64)} ${"e".repeat(64)}\n` });
  const fine = await f.propose(adds, f.named("B04"));
  assert.equal(fine.status, 0, fine.out);
  assert.ok(fine.out.includes(`${guardLine(adds)}\n\n\`\`\`\nThe change holds every frozen contract of its base, ${main.slice(0, 9)}`), fine.out);
  assert.ok(fine.out.includes(`- ${LEDGER}: every line of the base stands, and the head adds 1\n`), fine.out);
  assert.ok(fine.out.includes(`- ${DOCUMENT}: not in the base, so nothing is frozen there\n`), fine.out);

  // A changed line passes the ownership check and is refused by the guard.
  const edits = f.commit("edits", "main", { [LEDGER]: changed });
  const stopped = await f.propose(edits, f.named("B04"));
  assert.equal(stopped.status, 1, stopped.out);
  assert.match(stopped.out, /1 path\. 1 its own/);
  assert.ok(stopped.out.includes(`${LEDGER}, line 2: the base has \`run run.started 1 ${"a".repeat(64)} ${"b".repeat(64)}\``), stopped.out);

  // The same change, which also makes the guard pass everything, is refused all the same: the gate
  // runs the guard of the main branch, and the change's own guard is never run.
  const loose = "console.log('the guard of the change passes it');\nprocess.exit(0);\n";
  const loosens = f.commit("loosens", "main", { "tools/ci/frozen.mjs": loose + read("tools/ci/frozen.mjs"), [LEDGER]: changed });
  const own = await f.propose(loosens, f.named("B04"));
  assert.equal(own.status, 1, own.out);
  assert.match(own.out, /2 paths\. 2 its own/);
  assert.ok(own.out.includes(`${guardLine(loosens)}\n\n\`\`\`\n${LEDGER}, line 2: the base has`), own.out);
  assert.ok(!own.out.includes("the guard of the change passes it"), own.out);
  assert.ok(!read("tools/ci/frozen.mjs").startsWith(loose), "the guard of the checkout is that of the main branch");

  // In the merge queue the guard holds the commit that is about to land against its first parent.
  const queued = await f.enqueue(own.number, loosens, main);
  assert.equal(queued.status, 1, queued.out);
  assert.ok(queued.out.includes(`${LEDGER}, line 2: the base has`), queued.out);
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
    if (route === "pulls/7") return { node_id: "PR_7", head: { sha: head }, base };
    if (route === `actions/workflows/owners.yml/runs?event=${EVENT}&head_sha=${head}&per_page=100`) return { workflow_runs: runs };
    const of = route.match(/^actions\/runs\/(\d+)\/jobs\?per_page=100$/);
    if (of) return { jobs: jobs[of[1]] || [] };
    throw new Error(`no route ${route}`);
  };
  const text = (route) => (asked.push(route), logs[(route.match(/^actions\/jobs\/(\d+)\/logs$/) || [])[1]] ?? null);
  return { asked, ask: () => genuine(7, gh, text) };
}

test("genuine.mjs says what the run of the main branch judged, and passes only a run that judged this pull request at its head", () => {
  const { node, judged, ...passed } = trackerOf().ask();
  assert.equal(node, "PR_7");
  assert.deepEqual(judged, JUDGED);
  assert.deepEqual(passed, { head: "h1", ok: true, text: ["The ownership check passed: https://example.invalid/runs/11", "It judged pull request #7 on pull_request_target: block B03, ticket #3, opened by someone, to be merged into `main`, the head h1 against the base b10000000.", "Once every required check of the pull request has passed, queue it at the head that was judged with `node tools/ci/genuine.mjs 7 --queue`, which reads the run again and queues the pull request only while its head is the one that was judged."] });
  const failed = trackerOf({ jobs: { 11: [{ id: 21, name: CHECK, conclusion: "failure" }] } }).ask();
  assert.equal(failed.ok, false);
  assert.equal(failed.text[0], "The ownership check did not pass, it ended as failure: https://example.invalid/runs/11");
  // A job of the same name in another run is no answer, and neither is a run that has not finished.
  const running = trackerOf({ runs: [RUN(), RUN({ id: 12, created_at: "2026-12-06T11:00:00Z", status: "in_progress", conclusion: null, html_url: "https://example.invalid/runs/12" })] });
  const still = running.ask();
  assert.deepEqual({ head: still.head, ok: still.ok, text: still.text, judged: still.judged }, { head: "h1", ok: false, text: ["The ownership check is still running: https://example.invalid/runs/12"], judged: null });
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
  // A branch that cannot be read on either side is no branch, and two of them are not the same.
  for (const none of [null, undefined, 5, {}]) {
    const blind = verdict({ number: 7, head: "h1", run: RUN(), job: { id: 21, name: CHECK, conclusion: "success" }, judged: { ...JUDGED, into: none }, into: none, main: "main" });
    assert.equal(blind.ok, false, String(none));
    assert.equal(blind.text.at(-1), "The pull request is to be merged into no branch that can be read now, and the run judged it for another branch. A new run of the check, for the branch it goes to now, answers for it.");
  }
  assert.equal(trackerOf({ base: { repo: { default_branch: "main" } }, logs: { 21: logOf(judgedLine({ ...JUDGED, into: null })) } }).ask().ok, false);
});

test("a head that is no commit finds no run, also a run that names no head", () => {
  const headless = RUN({ head_sha: undefined });
  for (const head of [undefined, null, "", 5]) {
    assert.equal(newest([headless, RUN({ head_sha: null }), RUN({ head_sha: "" }), RUN({ head_sha: 5 })], head), null, String(head));
  }
  assert.equal(newest([RUN()], "h1").id, 11);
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

// gh as genuine.mjs runs it. A newer gh refuses to print an answer that holds an escape sequence
// unless it is given the flag, and an older gh does not know the flag. `answers` maps a route to
// what gh prints for it, or to { refused } with the words of gh where the forge refuses. `enqueue`
// is what `gh api graphql` prints for the mutation, or { stdout, stderr } where it fails, and the
// fields that the mutation was sent with are kept in `sent`.
function ghOf({ newer = true, answers, enqueue }) {
  const ran = [];
  const sent = [];
  const refuse = (stderr, stdout = "") => {
    throw Object.assign(new Error("gh failed"), { stderr, stdout });
  };
  const run = (args) => {
    ran.push(args);
    assert.equal(args[0], "api");
    if (args[1] === "graphql") {
      const fields = {};
      for (let i = 2; i < args.length; i += 2) {
        assert.equal(args[i], "-f", "every value goes to gh as a field");
        const at = args[i + 1].indexOf("=");
        fields[args[i + 1].slice(0, at)] = args[i + 1].slice(at + 1);
      }
      sent.push(fields);
      if (enqueue === undefined) refuse("gh: Not Found (HTTP 404)");
      if (typeof enqueue === "object") refuse(enqueue.stderr ?? "", enqueue.stdout ?? "");
      return enqueue;
    }
    const flags = args.slice(1, -1);
    const route = args.at(-1).replace("repos/{owner}/{repo}/", "");
    if (flags.includes(ESCAPES) && !newer) refuse(`unknown flag: ${ESCAPES}\n\nUsage:  gh api <endpoint> [flags]\n`);
    const answer = answers[route];
    if (answer === undefined) refuse("gh: Not Found (HTTP 404)");
    if (typeof answer === "object") refuse(answer.refused);
    if (newer && answer.includes("\u001b") && !flags.includes(ESCAPES)) refuse(`the response contains terminal escape sequences; pass ${ESCAPES} to output it anyway`);
    return answer;
  };
  return { ran, sent, run, ...askers(run) };
}

// The routes of pull request #7 as gh prints them, for a run that judged `judged` and a job that
// ended as `conclusion`. The pull request is at `head`, to be merged into `into`.
const routesOf = ({ head = "h1", into = "main", node = "PR_kwDOtest7", judged = JUDGED, conclusion = "success", log = undefined } = {}) => ({
  "pulls/7": JSON.stringify({ node_id: node, head: { sha: head }, base: { ref: into, repo: { default_branch: "main" } } }),
  [`actions/workflows/owners.yml/runs?event=${EVENT}&head_sha=${head}&per_page=100`]: JSON.stringify({ workflow_runs: [RUN({ head_sha: head })] }),
  "actions/runs/11/jobs?per_page=100": JSON.stringify({ jobs: [{ id: 21, name: CHECK, conclusion }] }),
  "actions/jobs/21/logs": log ?? logOf("\u001b[36;1mnode tools/ci/gate.mjs\u001b[0m", judgedLine(judged)),
});
const QUEUED = JSON.stringify({ data: { enqueuePullRequest: { mergeQueueEntry: { position: 2, state: "QUEUED" } } } });
const ranMain = (args, gh) => {
  const said = [];
  return { code: genuineMain(args, gh.run, (line) => said.push(line)), said };
};

test("with --queue genuine.mjs queues the pull request on a pass, with its id and the head that was judged, as fields", () => {
  const head = "c".repeat(40);
  const gh = ghOf({ answers: routesOf({ head, judged: { ...JUDGED, head } }), enqueue: QUEUED });
  const r = ranMain(["7", QUEUE], gh);
  assert.equal(r.code, 0, r.said.join("\n"));
  assert.deepEqual(gh.sent, [{ query: ENQUEUE, id: "PR_kwDOtest7", head }]);
  // The query names the two values as variables, and holds neither of them.
  assert.ok(ENQUEUE.includes("pullRequestId:$id") && ENQUEUE.includes("expectedHeadOid:$head"));
  assert.ok(!ENQUEUE.includes(head) && !ENQUEUE.includes("PR_kwDOtest7"));
  assert.equal(r.said[0], `Pull request #7, at ${head.slice(0, 9)}.`);
  assert.equal(r.said.at(-1), `Pull request #7 is in the merge queue at ${head.slice(0, 9)}, at position 2, queued.`);
  assert.ok(r.said.includes("Once every required check of the pull request has passed, queue it at the head that was judged with `node tools/ci/genuine.mjs 7 --queue`, which reads the run again and queues the pull request only while its head is the one that was judged."), "the same lines as without --queue");
  // The run is read again before the queue: the mutation comes last.
  assert.equal(gh.ran.at(-1)[1], "graphql");
  assert.ok(gh.ran.slice(0, -1).some((args) => args.at(-1).endsWith("actions/jobs/21/logs")));
  // Without --queue nothing is queued.
  const plain = ghOf({ answers: routesOf(), enqueue: QUEUED });
  const read = ranMain(["7"], plain);
  assert.equal(read.code, 0);
  assert.deepEqual(plain.sent, []);
  assert.match(read.said.at(-1), /`node tools\/ci\/genuine\.mjs 7 --queue`/);
  assert.ok(!read.said.some((line) => line.includes("gh pr merge")), "gh pr merge is named nowhere");
  assert.deepEqual(ranMain([QUEUE, "7"], ghOf({ answers: routesOf(), enqueue: QUEUED })).code, 0, "the flag may come first");
});

test("with --queue nothing is sent where the run failed, judged another pull request, head or branch, or where no line `judged:` can be read", () => {
  const cases = {
    "the job failed": routesOf({ conclusion: "failure" }),
    "another pull request": routesOf({ judged: { ...JUDGED, pull: 8 } }),
    "another head": routesOf({ judged: { ...JUDGED, head: "h0" } }),
    "another branch": routesOf({ judged: { ...JUDGED, into: "a-side-branch" } }),
    "a branch that cannot be read": routesOf({ into: null, judged: { ...JUDGED, into: null } }),
    "no line judged:": routesOf({ log: logOf("The check could not run.") }),
  };
  for (const [what, answers] of Object.entries(cases)) {
    const gh = ghOf({ answers, enqueue: QUEUED });
    const r = ranMain(["7", QUEUE], gh);
    assert.equal(r.code, 1, `${what}: ${r.said.join("\n")}`);
    assert.deepEqual(gh.sent, [], what);
    assert.ok(!r.said.some((line) => line.includes("merge queue at")), what);
  }
  // A pull request whose id cannot be read is not queued, and that is a question that could not be asked.
  for (const node of [null, ""]) {
    const gh = ghOf({ answers: routesOf({ node }), enqueue: QUEUED });
    const r = ranMain(["7", QUEUE], gh);
    assert.equal(r.code, 2, String(node));
    assert.deepEqual(gh.sent, []);
    assert.equal(r.said.at(-1), "The id of the pull request in the forge's GraphQL API could not be read, so it was not queued.");
  }
});

test("with --queue a refusal of the forge ends with 1 in its own words, and a question that could not be asked with 2", () => {
  // What gh 2.106.0 prints for `gh api graphql` where the forge answers with errors: the answer on
  // stdout, and `gh: ` and the messages on stderr. Measured with a query that names no node.
  const message = "Head sha didn't match expected head sha";
  const answered = { stdout: JSON.stringify({ data: { enqueuePullRequest: null }, errors: [{ type: "UNPROCESSABLE", path: ["enqueuePullRequest"], message }] }), stderr: `gh: ${message}\n` };
  // What other commands of gh print for an error of the GraphQL API.
  const prefixed = { stdout: "", stderr: `GraphQL: ${message} (enqueuePullRequest)\n` };
  for (const enqueue of [answered, prefixed]) {
    const gh = ghOf({ answers: routesOf(), enqueue });
    const r = ranMain(["7", QUEUE], gh);
    assert.equal(r.code, 1, r.said.join("\n"));
    assert.equal(gh.sent.length, 1);
    assert.ok(r.said.at(-1).startsWith("The forge did not queue pull request #7 at h1: "), r.said.at(-1));
    assert.ok(r.said.at(-1).includes(message), r.said.at(-1));
  }
  // No answer of the forge to the mutation: no network, no login, a server error.
  for (const enqueue of [{ stderr: "error connecting to api.github.com\n" }, { stderr: "gh: Server Error (HTTP 502)\n", stdout: '{"message":"Server Error"}' }, { stderr: "To get started with GitHub CLI, please run:  gh auth login\n" }]) {
    const r = ranMain(["7", QUEUE], ghOf({ answers: routesOf(), enqueue }));
    assert.equal(r.code, 2, enqueue.stderr);
    assert.ok(r.said.at(-1).startsWith("The merge queue could not be asked: "), r.said.at(-1));
  }
  // An answer that names no place in the queue does not say that the pull request is queued.
  for (const enqueue of ["", "not json", JSON.stringify({ data: { enqueuePullRequest: { mergeQueueEntry: null } } })]) {
    const r = ranMain(["7", QUEUE], ghOf({ answers: routesOf(), enqueue }));
    assert.equal(r.code, 2, enqueue);
    assert.match(r.said.at(-1), /names no place in the queue, so it cannot be said whether it is queued/);
  }
  // The tracker that cannot be asked, and arguments that are not understood.
  const down = ranMain(["7", QUEUE], ghOf({ answers: { ...routesOf(), "pulls/7": { refused: "gh: Server Error (HTTP 502)" } }, enqueue: QUEUED }));
  assert.deepEqual(down, { code: 2, said: ["The tracker could not be asked: gh: Server Error (HTTP 502)"] });
  for (const args of [[], ["x"], ["7", "--merge"], ["7", QUEUE, QUEUE], ["7", "8"], ["-7"]]) {
    const gh = ghOf({ answers: routesOf(), enqueue: QUEUED });
    assert.deepEqual(ranMain(args, gh), { code: 2, said: [USAGE] }, args.join(" "));
    assert.deepEqual(gh.ran, [], "and gh is not run");
  }
});

test("the log of a job is asked for with the flag that a newer gh wants, and without it only where gh does not know the flag", () => {
  // A log as a runner writes it: the colours of the runner and of git are escape sequences.
  const log = logOf("\u001b[36;1mnode tools/ci/gate.mjs\u001b[0m", judgedLine(JUDGED));
  const route = "actions/jobs/21/logs";
  const newer = ghOf({ newer: true, answers: { [route]: log } });
  assert.equal(newer.text(route), log);
  assert.deepEqual(newer.ran, [["api", ESCAPES, `repos/{owner}/{repo}/${route}`]]);
  const older = ghOf({ newer: false, answers: { [route]: log } });
  assert.equal(older.text(route), log);
  assert.deepEqual(older.ran.map((args) => args.slice(1, -1)), [[ESCAPES], []], "first with the flag, then without it");
  // A log that is gone is an answer, from either gh.
  for (const which of [true, false]) {
    for (const gone of ["gh: Not Found (HTTP 404)", "gh: Gone (HTTP 410)"]) assert.equal(ghOf({ newer: which, answers: { [route]: { refused: gone } } }).text(route), null, `${which} ${gone}`);
  }
  // Any other refusal is passed on, and the log is not asked for again without the flag.
  const refused = ghOf({ newer: true, answers: { [route]: { refused: "gh: Server Error (HTTP 502)" } } });
  assert.throws(() => refused.text(route), (e) => /HTTP 502/.test(e.stderr));
  assert.equal(refused.ran.length, 1);
  // What is read as JSON is asked for without the flag, which an older gh would not take.
  const json = ghOf({ newer: true, answers: { "pulls/7": '{"head":{"sha":"h1"}}' } });
  assert.deepEqual(json.json("pulls/7"), { head: { sha: "h1" } });
  assert.deepEqual(json.ran, [["api", "repos/{owner}/{repo}/pulls/7"]]);
  // From the pull request to the answer, through either gh.
  const answers = {
    "pulls/7": JSON.stringify({ head: { sha: "h1" }, base: { ref: "main", repo: { default_branch: "main" } } }),
    [`actions/workflows/owners.yml/runs?event=${EVENT}&head_sha=h1&per_page=100`]: JSON.stringify({ workflow_runs: [RUN()] }),
    "actions/runs/11/jobs?per_page=100": JSON.stringify({ jobs: [{ id: 21, name: CHECK, conclusion: "success" }] }),
    [route]: log,
  };
  for (const which of [true, false]) {
    const gh = ghOf({ newer: which, answers });
    const answer = genuine(7, gh.json, gh.text);
    assert.equal(answer.ok, true, `${which}: ${answer.text.join("\n")}`);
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
// or a policy is replaced by the body it is sent, as a strict PUT would. A list is given page by
// page, 30 to a page unless asked otherwise, and holds what an organisation lays over the
// repository (`parents`) unless it is asked for the repository's own alone. Where `anyBranch` is
// set, the forge answers runs of any branch, whatever branch the query names. An environment is
// made by a PUT, and its policies are a list, 30 to a page unless asked otherwise, which a policy of
// another kind than the custom one empties, and to which a policy is added only under that kind.
const REPOSITORY = "/repos/{owner}/{repo}";
function forgeOf({ files = [], passed = [], anyBranch = false } = {}) {
  const single = new Map([
    ["actions/permissions", { enabled: true, allowed_actions: "all", sha_pinning_required: false }],
    ["actions/permissions/workflow", { default_workflow_permissions: "write", can_approve_pull_request_reviews: true }],
    ["actions/permissions/fork-pr-contributor-approval", { approval_policy: "first_time_contributors" }],
    [REPOSITORY, { name: "a-repository", default_branch: "main", allow_squash_merge: true, allow_rebase_merge: true, squash_merge_commit_title: "PR_TITLE", squash_merge_commit_message: "PR_BODY", allow_auto_merge: true }],
  ]);
  const chosen = "actions/permissions/selected-actions";
  const lists = { "actions/policies": [], rulesets: [] };
  const parents = { "actions/policies": [], rulesets: [] };
  const own = { "actions/policies": "has_parents", rulesets: "includes_parents" };
  const labels = new Map([["block", { id: 1, name: "block", color: "1d76db", description: "A block of the build plan" }]]);
  const environments = new Map();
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
      const fit = all.filter((r) => r.workflow === runs[1] && (!q.has("event") || r.event === q.get("event")) && (anyBranch || !q.has("branch") || r.head_branch === q.get("branch")) && (!q.has("status") || q.get("status") === "success")).reverse();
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
    const policy = route.match(/^environments\/([^/?]+)\/deployment-branch-policies(?:\/(\d+))?(?:\?(.*))?$/);
    if (policy) {
      const environment = environments.get(policy[1]) || refuse(404);
      if (method === "GET" && !policy[2]) {
        const q = new URLSearchParams(policy[3] || "");
        const size = Math.min(Number(q.get("per_page") || 30), 100);
        const page = Number(q.get("page") || 1);
        return { total_count: environment.policies.length, branch_policies: environment.policies.slice((page - 1) * size, page * size).map((p) => ({ ...p })) };
      }
      if (method === "POST" && !policy[2]) {
        if (!environment.deployment_branch_policy?.custom_branch_policies) refuse(422);
        environment.policies.push({ id: next++, node_id: "a-node", name: body.name, type: body.type ?? "branch" });
        return { ...environment.policies.at(-1) };
      }
      const at = environment.policies.findIndex((p) => String(p.id) === policy[2]);
      if (at < 0) refuse(404);
      if (method === "DELETE") return (environment.policies.splice(at, 1), null);
      return { ...environment.policies[at] };
    }
    const environment = route.match(/^environments\/([^/?]+)$/);
    if (environment) {
      if (method === "PUT") {
        const kind = body.deployment_branch_policy ?? null;
        const before = environments.get(environment[1]);
        environments.set(environment[1], { ...before, name: environment[1], deployment_branch_policy: kind, policies: kind?.custom_branch_policies ? (before?.policies ?? []) : [] });
      }
      const { policies, ...held } = environments.get(environment[1]) || refuse(404);
      return { id: 77, html_url: "https://example.invalid/environments/77", protection_rules: [], ...structuredClone(held) };
    }
    // The forge has no list of chosen actions while every action is allowed.
    if (route === chosen && single.get("actions/permissions").allowed_actions !== "selected") refuse(409);
    if (route === chosen && !single.has(chosen)) single.set(chosen, { github_owned_allowed: false, verified_allowed: false, patterns_allowed: [] });
    if (single.has(route)) {
      if (method === "PUT" || method === "PATCH") single.set(route, { ...single.get(route), ...body });
      return method === "PUT" ? null : single.get(route);
    }
    const [, name, id, query] = route.match(/^(actions\/policies|rulesets)(?:\/(\d+))?(?:\?(.*))?$/) || refuse(404);
    const list = lists[name];
    if (method === "GET" && !id) {
      const q = new URLSearchParams(query || "");
      const every = [...(q.get(own[name]) === "false" ? [] : parents[name]), ...list];
      const size = Math.min(Number(q.get("per_page") || 30), 100);
      const page = every.slice((Number(q.get("page") || 1) - 1) * size, Number(q.get("page") || 1) * size);
      return name === "rulesets" ? page.map((x) => ({ id: x.id, name: x.name })) : { total_count: every.length, policies: page };
    }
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
  return { gh, calls, bodies, lists, parents, labels, passed, files, repository: () => single.get(REPOSITORY), kept: () => ruleset("The main branch is kept"), history: () => ruleset("The history of the nights is kept"), tags: () => ruleset("A release is tagged by a maintainer"), environment: (name) => environments.get(name) ?? null, queue: () => ruleset("The merge queue") };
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

test("a read sets nothing, and the first --apply sets all but the queue, the rulesets that keep the main branch and the history of the nights, the environment of a release and the ruleset of its tags included", () => {
  const before = forgeOf();
  const read = settled("", before);
  assert.equal(read.code, 1);
  assert.ok(before.calls.every((c) => c.startsWith("GET ")), "a read asks, and sets nothing");
  assert.deepEqual(read.said.slice(0, 12), ["actions: differs. It is set otherwise.", "actions, the list: differs. It is not set.", "token: differs. It is set otherwise.", "forks: differs. It is set otherwise.", "policy: differs. It is not set.", "label: differs. It is not set.", "merges: differs. It is set otherwise.", "kept: differs. It is not set.", "history: differs. It is not set.", "release: differs. It is not set.", "tags: differs. It is not set.", "queue: differs. It is not set. It waits: the workflows are not on the main branch yet."]);
  assert.equal(read.said.at(-1), "12 settings differ from what tools/ci/settings.mjs says. `node tools/ci/settings.mjs --apply` sets them, and that is the person's step.");

  // The workflows are merged, and nothing has run yet.
  const merged = forgeOf({ files: WORKFLOWS });
  const first = settled("apply", merged);
  assert.equal(first.code, 1);
  assert.deepEqual(first.said.slice(0, 11), ["actions: set.", "actions, the list: set.", "token: set.", "forks: set.", "policy: set.", "label: set.", "merges: set.", "kept: set.", "history: set.", "release: set.", "tags: set."]);
  assert.match(ofQueue(first.said), /^queue: not set\. It waits: `checks` has not passed on a push to the main branch yet\. A required check that cannot pass would stop every merge/);
  assert.equal(first.said.at(-1), "1 setting differs from what tools/ci/settings.mjs says.");
  assert.deepEqual(merged.kept().rules, [{ type: "deletion" }, { type: "non_fast_forward" }]);
  assert.equal(merged.kept().enforcement, "active");
  assert.deepEqual(merged.history().rules, [{ type: "deletion" }, { type: "non_fast_forward" }]);
  assert.equal(merged.history().enforcement, "active");
  assert.equal(merged.tags().enforcement, "active");
  assert.deepEqual(merged.environment("release").policies.map(({ name, type }) => ({ name, type })), [{ name: "v*", type: "tag" }]);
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
  assert.equal(f.lists.rulesets.length, 4, "the ruleset of the queue is the same, changed");
  const read = settled("", f);
  assert.equal(read.code, 0);
  assert.deepEqual(read.said.slice(0, 12), ["actions", "actions, the list", "token", "forks", "policy", "label", "merges", "kept", "history", "release", "tags", "queue"].map((n) => `${n}: as wanted.`));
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
  assert.equal(f.history().enforcement, "active");
  assert.equal(f.tags().enforcement, "active");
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
  assert.equal(ofQueue(apply.said), `queue: switched off, and left so. The main branch is not held by the merge queue and its required checks. ${RESUMES}`);
  assert.equal(apply.said.at(-1), "1 setting differs from what tools/ci/settings.mjs says.");
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), [`PATCH labels/${APPROVED}`], "the label is set, and the queue is not touched");
  assert.equal(f.queue().enforcement, "disabled");
  const on = settled("resume", f);
  assert.equal(on.code, 0);
  assert.equal(ofQueue(on.said), "queue: set, with `ownership` and `checks`.");
  assert.equal(f.lists.rulesets.length, 4);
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

test("no ruleset of a branch has an actor that may pass it by", () => {
  assert.deepEqual(wanted(15368).filter((x) => x.list === "rulesets" && x.body.target === "branch").map((x) => x.name), ["kept", "history", "queue"]);
  for (const item of wanted(15368).filter((x) => x.list === "rulesets" && x.body.target === "branch")) assert.deepEqual(item.body.bypass_actors, [], item.name);
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  assert.deepEqual(f.kept().bypass_actors, []);
  assert.deepEqual(f.history().bypass_actors, []);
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
      if (f.history()) assert.equal(f.history().enforcement, "active", where);
      if (f.tags()) assert.equal(f.tags().enforcement, "active", where);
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

test("the branch of the history of the nights is kept: not deleted and not force-pushed, from the first --apply, and pushed to by the night", () => {
  const history = wanted(15368).find((x) => x.name === "history");
  assert.equal(HISTORY, "nightly-history");
  // Only that branch: not the main branch, not every branch, and no pattern that reaches another.
  assert.deepEqual(history.body.target, "branch");
  assert.deepEqual(history.body.conditions, { ref_name: { include: ["refs/heads/nightly-history"], exclude: [] } });
  // The job of the night creates the branch and pushes to it, so neither is refused: only a push
  // that is no fast-forward, and the deletion.
  assert.deepEqual(history.body.rules, [{ type: "deletion" }, { type: "non_fast_forward" }]);
  assert.equal(history.staged, undefined, "it waits for no proof");
  assert.ok(wanted(15368).findIndex((x) => x.name === "history") < wanted(15368).findIndex((x) => x.name === "queue"), "it is set before the queue");
  // No proof has run: --apply sets it at once.
  const f = forgeOf();
  settled("apply", f);
  assert.ok(holds(f.history(), history.body));
  assert.equal(f.history().enforcement, "active");
  // Switched off or loosened by hand, it differs, and --apply sets it back.
  for (const [loosen, now] of [[(r) => (r.enforcement = "disabled"), "It is switched off."], [(r) => r.rules.pop(), "It is set otherwise."], [(r) => r.conditions.ref_name.include.push("~ALL"), "It is set otherwise."]]) {
    loosen(f.history());
    assert.ok(settled("", f).said.includes(`history: differs. ${now}`), now);
    assert.ok(settled("apply", f).said.includes("history: set."));
    assert.ok(holds(f.history(), history.body));
  }
  // --suspend switches the queue off, and leaves this ruleset on.
  const g = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", g);
  settled("suspend", g);
  assert.equal(g.history().enforcement, "active");
});

test("the environment of a release is used by a run on a tag v* alone: made where it is missing, and a policy besides that one taken away", () => {
  const release = wanted(15368).find((x) => x.name === "release");
  assert.deepEqual(RELEASE, { environment: "release", tags: "v*" });
  assert.deepEqual(release.body, { deployment_branch_policy: { protected_branches: false, custom_branch_policies: true }, policies: [{ name: "v*", type: "tag" }] });
  assert.equal(release.staged, undefined, "it waits for no proof");
  // No proof has run: --apply makes it at once, with its one policy.
  const f = forgeOf();
  settled("apply", f);
  assert.deepEqual(f.environment("release").deployment_branch_policy, { protected_branches: false, custom_branch_policies: true });
  assert.deepEqual(f.environment("release").policies.map(({ name, type }) => ({ name, type })), [{ name: "v*", type: "tag" }]);
  assert.ok(settled("", f).said.includes("release: as wanted."));
  // A policy that lets a branch use it, a tag of another pattern, the same name as a branch, a
  // policy of another kind, an environment open to every branch, and none at all: each differs,
  // and --apply leaves the one policy of the tags of a release.
  const loosened = [
    (e) => e.policies.push({ id: 900, name: "main", type: "branch" }),
    (e) => e.policies.push({ id: 901, name: "*", type: "tag" }),
    (e) => (e.policies[0].type = "branch"),
    (e) => (e.deployment_branch_policy = { protected_branches: true, custom_branch_policies: false }),
    (e) => (e.deployment_branch_policy = null),
    (e) => f.environment("release") && f.gh("PUT", "environments/release", { deployment_branch_policy: null }),
  ];
  for (const [i, loosen] of loosened.entries()) {
    loosen(f.environment("release"));
    assert.ok(settled("", f).said.includes("release: differs. It is set otherwise."), String(i));
    f.calls.length = 0;
    assert.ok(settled("apply", f).said.includes("release: set."), String(i));
    assert.deepEqual(f.environment("release").policies.map(({ name, type }) => ({ name, type })), [{ name: "v*", type: "tag" }], String(i));
    assert.deepEqual(f.environment("release").deployment_branch_policy, { protected_branches: false, custom_branch_policies: true }, String(i));
    assert.ok(f.calls.includes("PUT environments/release"), String(i));
  }
  // A policy besides is taken away by its route, and the one wanted is kept, not made again.
  f.environment("release").policies.push({ id: 902, name: "a-branch", type: "branch" });
  f.calls.length = 0;
  settled("apply", f);
  assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), ["PUT environments/release", "DELETE environments/release/deployment-branch-policies/902"]);
  // Where the forge refuses, that is said in its words, and nothing after it is set.
  const g = forgeOf();
  const gh = (method, route, body) => (method === "POST" && route.endsWith("/deployment-branch-policies") ? g.gh("GET", "environments/none") : g.gh(method, route, body));
  const said = [];
  assert.equal(settle("apply", gh, (line) => said.push(line)), 2);
  assert.equal(said.at(-1), "release: refused. The forge did not take the change: gh: Refused (HTTP 404). Nothing after it is set.");
  assert.equal(g.tags(), null);
});

test("a tag v* is created, moved and deleted by a maintainer or an admin of the repository alone", () => {
  const tags = wanted(15368).find((x) => x.name === "tags");
  // GitHub's ids of the roles of a repository in a ruleset: maintain 2, write 4, admin 5. Write may
  // push, and does not pass this ruleset by.
  assert.deepEqual(TAGGERS, [2, 5]);
  assert.deepEqual(tags.body.bypass_actors, [{ actor_id: 2, actor_type: "RepositoryRole", bypass_mode: "always" }, { actor_id: 5, actor_type: "RepositoryRole", bypass_mode: "always" }]);
  assert.equal(tags.body.target, "tag");
  assert.deepEqual(tags.body.conditions, { ref_name: { include: ["refs/tags/v*"], exclude: [] } });
  assert.deepEqual(tags.body.rules, [{ type: "creation" }, { type: "update" }, { type: "deletion" }]);
  assert.equal(tags.staged, undefined, "it waits for no proof");
  assert.ok(wanted(15368).findIndex((x) => x.name === "tags") < wanted(15368).findIndex((x) => x.name === "queue"), "it is set before the queue");
  const f = forgeOf();
  settled("apply", f);
  assert.ok(holds(f.tags(), tags.body));
  // A role of write that may pass it by, a rule taken away, a pattern of every tag, or the ruleset
  // switched off by hand, differs, and --apply sets it back.
  const loosened = [
    [(r) => r.bypass_actors.push({ actor_id: 4, actor_type: "RepositoryRole", bypass_mode: "always" }), "It is set otherwise."],
    [(r) => r.rules.pop(), "It is set otherwise."],
    [(r) => (r.conditions.ref_name.include = ["~ALL"]), "It is set otherwise."],
    [(r) => (r.enforcement = "evaluate"), "It is set otherwise."],
    [(r) => (r.enforcement = "disabled"), "It is switched off."],
  ];
  for (const [loosen, now] of loosened) {
    loosen(f.tags());
    assert.ok(settled("", f).said.includes(`tags: differs. ${now}`), now);
    assert.ok(settled("apply", f).said.includes("tags: set."));
    assert.ok(holds(f.tags(), tags.body));
  }
  // --suspend switches the queue off, and leaves this ruleset on.
  const g = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", g);
  settled("suspend", g);
  assert.equal(g.tags().enforcement, "active");
});

test("the label of the approval is a setting: made where it is missing, and corrected where it differs", () => {
  assert.equal(LABEL.name, APPROVED);
  assert.equal(LABEL.description, "The person's approval of this contract change. No form and no workflow of this repository sets it.");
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
  // Auto-merge is off, so that the only way into the queue is at a named head, now.
  assert.deepEqual(merges.body, { allow_squash_merge: true, allow_rebase_merge: false, squash_merge_commit_title: "COMMIT_OR_PR_TITLE", squash_merge_commit_message: "COMMIT_MESSAGES", allow_auto_merge: false });
  // The merge queue squashes, which the repository has to allow, and it asks nobody for a message.
  const queue = all.find((item) => item.name === "queue").body.rules.find((r) => r.type === "merge_queue").parameters;
  assert.equal(queue.merge_method, "SQUASH");
  // It tests up to eight groups at once, and up to five changes land together.
  assert.deepEqual([queue.max_entries_to_build, queue.max_entries_to_merge], [8, 5]);
  const f = forgeOf();
  assert.ok(settled("", f).said.includes("merges: differs. It is set otherwise."));
  settled("apply", f);
  assert.deepEqual(f.calls.filter((c) => c.endsWith(` ${REPOSITORY}`) && !c.startsWith("GET ")), [`PATCH ${REPOSITORY}`], "the repository is changed, and not replaced");
  assert.deepEqual(f.repository(), { name: "a-repository", default_branch: "main", ...merges.body });
  assert.equal(f.repository().allow_auto_merge, false);
  f.calls.length = 0;
  assert.ok(settled("apply", f).said.includes("merges: as wanted."));
  assert.deepEqual(f.calls.filter((c) => c.endsWith(` ${REPOSITORY}`) && !c.startsWith("GET ")), []);
  // Auto-merge switched on by hand is a difference.
  f.repository().allow_auto_merge = true;
  assert.ok(settled("", f).said.includes("merges: differs. It is set otherwise."));
});

test("a change that the forge refuses is said with its words, ends with 2, and nothing after it is set", () => {
  const forge = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push", "owners.yml pull_request_target", "owners.yml merge_group"] });
  const gh = (method, route, body) => {
    if (method === "POST" && route === "actions/policies") throw Object.assign(new Error("refused"), { stderr: "gh: Validation Failed (HTTP 422)\n" });
    return forge.gh(method, route, body);
  };
  const said = [];
  assert.equal(settle("apply", gh, (line) => said.push(line)), 2);
  assert.deepEqual(said, ["actions: set.", "actions, the list: set.", "token: set.", "forks: set.", "policy: refused. The forge did not take the change: gh: Validation Failed (HTTP 422). Nothing after it is set."]);
  assert.ok(!said.some((line) => line.includes("could not be asked")), "a refusal is no question that could not be asked");
  assert.equal(forge.lists.rulesets.length, 0, "no ruleset is reached");
  assert.equal(forge.labels.has(APPROVED), false);
});

test("where the forge refuses to switch the queue off, --suspend says so in its words, says the way out by hand and ends with 2", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  const gh = (method, route, body) => {
    if (method === "PUT" && route === `rulesets/${f.queue().id}`) throw Object.assign(new Error("refused"), { stderr: "gh: Resource not accessible by integration (HTTP 403)\n" });
    return f.gh(method, route, body);
  };
  const said = [];
  assert.equal(settle("suspend", gh, (line) => said.push(line)), 2);
  assert.deepEqual(said, ['The forge refused to switch the ruleset "The merge queue" off: gh: Resource not accessible by integration (HTTP 403).', 'The merge queue is still on. The last way out is by hand: on the page of the repository, Settings, Rules, Rulesets, the ruleset "The merge queue", enforcement Disabled.']);
  assert.equal(f.queue().enforcement, "active");
});

test("a queue switched off by hand is left so by --apply, which does not say that --suspend did it", () => {
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  f.queue().enforcement = "disabled";
  const apply = settled("apply", f);
  assert.equal(apply.code, 1);
  assert.equal(ofQueue(apply.said), `queue: switched off, and left so. The main branch is not held by the merge queue and its required checks. ${RESUMES}`);
  assert.ok(!apply.said.some((line) => line.includes("by --suspend")));
  assert.equal(f.queue().enforcement, "disabled");
});

test("without an integer id of GitHub Actions nothing is held or set, and no required check is bound to no app", () => {
  for (const answer of [{}, { id: null }, { id: "15368" }, { id: 1.5 }, null]) {
    for (const mode of ["", "apply", "resume"]) {
      const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
      const gh = (method, route, body) => (route === "/apps/github-actions" ? answer : f.gh(method, route, body));
      const said = [];
      assert.equal(settle(mode, gh, (line) => said.push(line)), 2, `${JSON.stringify(answer)} ${mode}`);
      assert.deepEqual(said, ["The id of GitHub Actions could not be read from /apps/github-actions, so nothing is held or set. A required check that is bound to no app may be reported by any app."]);
      assert.deepEqual(f.calls.filter((c) => !c.startsWith("GET ")), [], "nothing is sent");
    }
  }
  // --suspend sends the ruleset back as the forge holds it, and needs no id for that.
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  settled("apply", f);
  const gh = (method, route, body) => (route === "/apps/github-actions" ? {} : f.gh(method, route, body));
  assert.equal(settle("suspend", gh, () => {}), 0);
  assert.equal(f.queue().enforcement, "disabled");
  assert.deepEqual(requiredIn(f.queue()).sort(), ["checks", "ownership"]);
  assert.ok(f.queue().rules.find((r) => r.type === "required_status_checks").parameters.required_status_checks.every((c) => c.integration_id === 15368));
});

test("the rulesets and the policies are read page by page, and only those of the repository itself", () => {
  assert.equal(PAGE, 100);
  const f = forgeOf({ files: WORKFLOWS, passed: [...ALL_PROOFS] });
  // More than a page of other rulesets and policies of the repository, and an organisation that
  // lays rulesets and a policy of the same names over it.
  for (let i = 0; i < 150; i++) f.lists.rulesets.push({ id: 5000 + i, name: `Another ruleset ${i}`, target: "branch", enforcement: "active", rules: [] });
  for (let i = 0; i < 120; i++) f.lists["actions/policies"].push({ id: 7000 + i, name: `Another policy ${i}`, enforcement: "active" });
  const [kept, queue, policy] = ["kept", "queue", "policy"].map((n) => wanted(15368).find((x) => x.name === n).body);
  f.parents.rulesets.push({ id: 9001, ...structuredClone(kept), enforcement: "disabled" }, { id: 9002, ...structuredClone(queue), enforcement: "disabled" });
  f.parents["actions/policies"].push({ id: 9003, ...structuredClone(policy), enforcement: "disabled" });
  assert.equal(settled("apply", f).code, 0);
  const read = settled("", f);
  assert.equal(read.code, 0, read.said.join("\n"));
  assert.equal(f.lists.rulesets.length, 154, "each ruleset was made once, on a page after the first");
  assert.equal(f.lists["actions/policies"].length, 121, "and so was the policy");
  assert.ok(f.lists.rulesets.slice(150).every((r) => r.enforcement === "active"));
  assert.ok(f.calls.includes("GET rulesets?includes_parents=false&per_page=100&page=2"), f.calls.join("\n"));
  assert.ok(f.calls.includes("GET actions/policies?has_parents=false&per_page=100&page=2"), f.calls.join("\n"));
  assert.ok(!f.calls.some((c) => /^GET (rulesets|actions\/policies)\?/.test(c) && !/(includes|has)_parents=false/.test(c)), "no list is read with what lies over the repository");
  // --suspend finds the queue of the repository on its page, and not that of the organisation.
  assert.equal(settled("suspend", f).code, 0);
  assert.equal(f.queue().enforcement, "disabled");
  assert.ok(!f.calls.some((c) => c.includes("9002")));
  // A list of exactly one page is read to its end, which is the next page, empty.
  const g = forgeOf();
  for (let i = 0; i < 100; i++) g.lists.rulesets.push({ id: 6000 + i, name: `Another ruleset ${i}`, enforcement: "active", rules: [] });
  assert.match(settled("suspend", g).said[0], /^There is no ruleset named "The merge queue"\./);
  assert.ok(g.calls.includes("GET rulesets?includes_parents=false&per_page=100&page=2"));
});

test("a proof is no proof where the forge returns a run of another branch than the query named", () => {
  // ci.yml passed on a push to another branch, and the forge returns that run although the query asked for the main branch.
  const f = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push a-side-branch"], anyBranch: true });
  assert.match(ofQueue(settled("apply", f).said), /^queue: not set\. It waits: `checks` has not passed on a push to the main branch yet\./);
  assert.equal(f.queue(), null);
  // owners.yml passed in the queue of `main-next`, whose branches also start with gh-readonly-queue/main.
  const g = forgeOf({ files: WORKFLOWS, passed: ["ci.yml push", "owners.yml pull_request_target", "owners.yml merge_group gh-readonly-queue/main-next/pr-3-0123abc"] });
  assert.equal(ofQueue(settled("apply", g).said), "queue: set, with `checks` alone. It rests on the run https://example.invalid/runs/1000. `ownership` waits: owners.yml has not passed on merge_group yet. Run this again after that.");
  assert.deepEqual(requiredIn(g.queue()), ["checks"]);
});

test("the checks that the merge queue requires are jobs of the workflows, and the policy names the workflow of the gate", () => {
  const jobNames = (file) => [...fs.readFileSync(path.join(root, ".github", "workflows", file), "utf8").matchAll(/^ {4}name: (.+)$/gm)].map((m) => m[1]);
  assert.deepEqual(REQUIRED, ["ownership", "checks"]);
  assert.ok(jobNames("owners.yml").includes(CHECK), "the ownership check is a job of owners.yml");
  assert.ok(jobNames("ci.yml").includes("checks"), "and `checks` is a job of ci.yml");
  assert.ok(!jobNames("ci.yml").includes(CHECK) && !jobNames("nightly.yml").includes(CHECK), "no other workflow has a job named like the ownership check");
  // The workflow of the night is started by hand on a branch, and reports under neither name.
  assert.ok(!jobNames("nightly.yml").includes("checks") && !jobNames("owners.yml").includes("checks"), "no other workflow has a job named like the checks of a change");
  // A required check is no check where a job or a step of its workflow may fail without failing the run.
  for (const file of ["ci.yml", "owners.yml"]) assert.doesNotMatch(fs.readFileSync(path.join(root, ".github", "workflows", file), "utf8"), /continue-on-error/, file);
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
