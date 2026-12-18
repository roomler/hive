// The tests of the lane fuzz of the night (fuzz.mjs). They run no fuzzer and no cargo.
import { execFileSync } from "node:child_process";
import { test } from "node:test";
import assert from "node:assert/strict";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { allProblemsOf, CORPUS, dependenciesOf, dictProblemsOf, fetchCorpus, layoutProblemsOf, LIBFUZZER, mergeArgsOf, packageOf, problemsOf, resultOf, runArgsOf, sharesOf, targetsOf, WHOLE } from "./fuzz.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

test("a fuzz target is a file fuzz_<name>.rs under the tests of a crate", () => {
  const paths = [
    "crates/hive/tests/fuzz/fuzz_event.rs",
    "crates/hive/tests/fuzz/main.rs",
    "crates/hive/tests/fuzz/fuzz_event/a-seed.json",
    "crates/hive-core/tests/fuzz_line.rs",
    "crates/hive-core/src/fuzz_line.rs",
    "crates/hive/tests/fuzz/fuzz_Event.rs",
    "crates/hive/tests/fuzz/fuzz_event.txt",
    "crates/hive/tests/fuzz/fuzz_event.rs.orig",
    "tools/fuzz_x.rs",
  ];
  assert.deepEqual(targetsOf(paths), [
    { crate: "hive-core", name: "line", file: "crates/hive-core/tests/fuzz_line.rs", bin: "hive-core-line" },
    { crate: "hive", name: "event", file: "crates/hive/tests/fuzz/fuzz_event.rs", bin: "hive-event" },
  ]);
  assert.deepEqual(layoutProblemsOf(paths), []);
  assert.deepEqual(layoutProblemsOf(["crates/hive/tests/fuzz/fuzz_gone/a-seed"]), ["crates/hive/tests/fuzz/fuzz_gone/ holds seeds of no target: crates/hive/tests/fuzz/fuzz_gone.rs is not there"]);
  assert.equal(layoutProblemsOf(["crates/hive/tests/a/fuzz_x.rs", "crates/hive/tests/b/fuzz_x.rs"]).length, 1, "two files are one binary");
  for (const renamed of ["fuzz_events", "fuzz-event", "fuzz_Event", "fuzzing"]) {
    assert.deepEqual(
      layoutProblemsOf(["crates/hive/tests/fuzz/fuzz_event.rs", `crates/hive/tests/fuzz/${renamed}/a-seed`]),
      [`crates/hive/tests/fuzz/${renamed}/ holds seeds of no target: crates/hive/tests/fuzz/${renamed}.rs is not there`],
      `a folder of seeds ${renamed}/ renamed apart from its target is named`,
    );
  }
  assert.deepEqual(
    layoutProblemsOf(["crates/hive/tests/fuzz/main.rs", "crates/hive/tests/fuzz/.gitattributes", "crates/hive/tests/fuzz/fuzz_event.rs", "crates/hive/tests/fuzz/fuzz_event/a"]),
    [],
    "a folder of modules is no folder of seeds",
  );
  assert.deepEqual(layoutProblemsOf(["crates/hive/tests/fuzz/fuzz-event.rs", "crates/hive/tests/fuzz/fuzz-event/a"]).length, 1, "a file that is no target holds no seeds");
});

test("a dictionary belongs to a target and holds words that libFuzzer reads", () => {
  const target = "crates/hive/tests/fuzz/fuzz_event.rs";
  assert.deepEqual(layoutProblemsOf([target, "fuzz/dict/hive-event.dict"]), []);
  assert.deepEqual(layoutProblemsOf([target, "fuzz/dict/hive-events.dict"]), ["fuzz/dict/hive-events.dict is the dictionary of no target: there is no target hive-events"]);
  assert.deepEqual(layoutProblemsOf([target, "fuzz/dict/Event.txt"]), ["fuzz/dict/Event.txt is no dictionary <crate>-<name>.dict"]);
  assert.deepEqual(dictProblemsOf("# a comment\n\nkey=\"\\\"id\\\"\"\nnl=\"\\x0a\"\nslash=\"\\\\u0000\"\n\"bare\"\r\n"), []);
  assert.deepEqual(dictProblemsOf("key=id\nq=\"a\"b\"\nu=\"\\u0000\"\n"), [
    "line 1 is no word name=\"value\": key=id",
    "line 2 is no word name=\"value\": q=\"a\"b\"",
    "line 3 is no word name=\"value\": u=\"\\u0000\"",
  ]);
});

test("a target that names another file breaks the rule of folders", () => {
  const good = "//! mod other; in a comment is no module\npub fn fuzz(data: &[u8]) {\n    let _ = data;\n}\n#[cfg(test)]\nmod tests {\n}\n";
  assert.deepEqual(problemsOf(good), []);
  assert.deepEqual(problemsOf(`mod helpers;\n${good}`), ["it names another file: mod helpers;"]);
  assert.deepEqual(problemsOf(`pub(crate) mod helpers;\n${good}`), ["it names another file: mod helpers;"]);
  assert.deepEqual(problemsOf(`${good}const S: &str = include_str!("x.txt");\n`), ["it names another file: include_str!"]);
  assert.deepEqual(problemsOf(`${good}include!("x.rs");\n`), ["it names another file: include!"]);
  assert.deepEqual(problemsOf(`#[path = "x.rs"]\nmod x {}\n${good}`), ["it names another file: #[path]"]);
  assert.deepEqual(problemsOf("fn fuzz(data: &[u8]) {}\n"), ["it holds no pub fn fuzz(data: &[u8])"]);
});

test("the targets of the repository hold the rule of folders", () => {
  const paths = execFileSync("git", ["ls-files", "-z"], { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).split("\0").filter(Boolean);
  assert.ok(targetsOf(paths).length >= 3, "the first three targets are found");
  assert.deepEqual(allProblemsOf(ROOT, paths), []);
});

const WORKSPACE = `[workspace]
members = ["crates/*"]

[workspace.package]
edition = "2024"

[workspace.dependencies]
serde = { version = "1.0.230", features = ["derive"] }
serde_json = { version = "1.0.157", features = ["raw_value"] }
libc = { version = "0.2.191", default-features = false }
tokio = { version = "1.54.1", features = ["net"] }
`;

const CRATE = `[package]
name = "hive"

[dependencies]
hive-core = { path = "../hive-core" }
serde.workspace = true
serde_json.workspace = true
tokio = { workspace = true, features = ["time"] }
later = { version = "1", optional = true }

[dev-dependencies]
hive-testkit = { path = "../hive-testkit" }

[target.'cfg(unix)'.dependencies]
libc = { workspace = true }
`;

test("the package of the night names each target and the dependencies of its crate", () => {
  const root = path.resolve("/work");
  const dir = path.join(root, "crates", "hive");
  const targets = targetsOf(["crates/hive/tests/fuzz/fuzz_event.rs", "crates/hive/tests/fuzz/fuzz_mounts.rs"]);
  const made = packageOf(targets, new Map([["hive", { dir, manifest: CRATE, lib: true }]]), WORKSPACE, root);
  const slash = (/** @type {string} */ p) => p.replaceAll("\\", "/");
  const lines = made.manifest.split("\n");
  for (const line of [
    "[package.metadata]",
    "cargo-fuzz = true",
    "[workspace]",
    'edition = "2024"',
    `libfuzzer-sys = { version = "${LIBFUZZER}" }`,
    `hive = { path = "${slash(dir)}" }`,
    `hive-core = { path = "${slash(path.join(root, "crates", "hive-core"))}" }`,
    'serde_json = { version = "1.0.157", features = ["raw_value"] }',
    'tokio = { version = "1.54.1", features = ["net","time"] }',
    "[target.'cfg(unix)'.dependencies]",
    'libc = { version = "0.2.191", default-features = false }',
    'name = "hive-event"',
    'path = "targets/hive-mounts.rs"',
  ])
    assert.ok(lines.includes(line), `${line} in\n${made.manifest}`);
  assert.ok(!made.manifest.includes("hive-testkit"), "a dependency of the tests is not one of the target");
  assert.ok(!made.manifest.includes("later"), "an optional dependency is left out");
  assert.deepEqual([...made.bins.keys()], ["hive-event", "hive-mounts"]);
  assert.equal(made.bins.get("hive-event"), `#![no_main]\n\n#[path = "${slash(path.join(root, "crates/hive/tests/fuzz/fuzz_event.rs"))}"]\nmod target;\n\nlibfuzzer_sys::fuzz_target!(|data: &[u8]| target::fuzz(data));\n`);
  const bare = packageOf(targets, new Map([["hive", { dir, manifest: CRATE, lib: false }]]), WORKSPACE, root);
  assert.ok(!bare.manifest.split("\n").some((l) => l.startsWith("hive = ")), "a crate without a library is no dependency");
  assert.throws(() => packageOf(targets, new Map(), WORKSPACE, root), /no manifest/);
  assert.throws(() => packageOf(targets, new Map([["hive", { dir, manifest: "[dependencies]\nnone.workspace = true\n", lib: false }]]), WORKSPACE, root), /does not list it/);
  assert.throws(() => dependenciesOf("[dependencies]\nodd = 3\n"), /string or an inline table/);
});

test("each target has its share of the night, and a minute at least", () => {
  const three = targetsOf(["crates/a/tests/fuzz_x.rs", "crates/a/tests/fuzz_y.rs", "crates/b/tests/fuzz_x.rs"]);
  assert.deepEqual([...sharesOf(three, 1800)], [["a-x", 600], ["a-y", 600], ["b-x", 600]]);
  assert.deepEqual([...sharesOf(three, 100)].map(([, s]) => s), [60, 60, 60]);
  assert.deepEqual(sharesOf([], 1800).size, 0);
});

test("a target is run from the corpus of the nights, then its seeds, with its dictionary", () => {
  const [t] = targetsOf(["crates/hive/tests/fuzz/fuzz_event.rs"]);
  assert.deepEqual(runArgsOf(t, 600, { dict: true, seeds: true }), ["cargo", "fuzz", "run", "--fuzz-dir", "fuzz/made", "-s", "none", "-O", "-a", "hive-event", "fuzz/corpus/hive-event", "crates/hive/tests/fuzz/fuzz_event", "--", "-max_total_time=600", "-timeout=10", "-rss_limit_mb=2048", "-dict=fuzz/dict/hive-event.dict"]);
  const bare = runArgsOf(t, 60, { dict: false, seeds: false });
  assert.ok(!bare.some((a) => a.startsWith("-dict") || a === "crates/hive/tests/fuzz/fuzz_event"));
  assert.deepEqual(mergeArgsOf(t).slice(-2), ["hive-event", "fuzz/corpus/hive-event"]);
});

test("a crash fails the lane and names the target and its input", () => {
  const small = Buffer.from("boom");
  const large = Buffer.alloc(WHOLE + 1, 1);
  const result = resultOf({ system: "linux-x86_64", night: "2027-03-01" }, [
    { bin: "hive-event", code: 0, found: [] },
    { bin: "hive-mounts", code: 77, found: [{ file: "crash-1", bytes: small }, { file: "oom-2", bytes: large }] },
    { bin: "hive-definitions", code: 1, found: [] },
  ]);
  assert.equal(result.lane, "fuzz");
  assert.equal(result.passed, false);
  assert.deepEqual(result.failures, ["linux-x86_64: hive-mounts: crash-1", "linux-x86_64: hive-mounts: oom-2", "linux-x86_64: hive-definitions: cargo fuzz ended with 1 and kept no input"]);
  assert.deepEqual(result.found, [
    { target: "hive-mounts", file: "crash-1", size: 4, base64: small.toString("base64") },
    { target: "hive-mounts", file: "oom-2", size: WHOLE + 1, base64: null },
  ]);
  assert.equal(resultOf({ system: "linux-x86_64", night: "2027-03-01" }, [{ bin: "hive-event", code: 0, found: [] }]).passed, true);
});

test("the corpus comes from the last run on the schedule on the main branch that kept one", () => {
  /** @type {string[][]} */
  const asked = [];
  const run = (/** @type {string[]} */ argv) => {
    asked.push(argv);
    if (argv[2] === "list") return { code: 0, out: JSON.stringify([{ databaseId: 9 }, { databaseId: 8 }, { databaseId: 7 }]) };
    return { code: argv[3] === "8" ? 0 : 1, out: "" };
  };
  assert.equal(fetchCorpus("fuzz/corpus", "owner/repo", run), 8);
  assert.deepEqual(asked[0].slice(0, 12), ["gh", "run", "list", "--repo", "owner/repo", "--workflow", "nightly.yml", "--branch", "main", "--event", "schedule", "--status"]);
  assert.deepEqual(asked.at(-1), ["gh", "run", "download", "8", "--repo", "owner/repo", "--name", CORPUS, "--dir", "fuzz/corpus"]);
  assert.equal(asked.length, 3, "it stops at the first corpus");
  assert.equal(fetchCorpus("f", "o/r", () => ({ code: 1, out: "" })), null, "a night without a corpus starts from the seeds");
});
