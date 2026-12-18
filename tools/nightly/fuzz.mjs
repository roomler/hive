// Usage: node tools/nightly/fuzz.mjs list
//        node tools/nightly/fuzz.mjs make <folder>
//        node tools/nightly/fuzz.mjs corpus <folder>
//        node tools/nightly/fuzz.mjs run --system <name> --night <date> [--week <true|false>]
//
// The lane `fuzz` of the night, on Linux x86_64 alone (block B23).
//
// A fuzz target is a file `crates/<crate>/tests/**/fuzz_<name>.rs` that holds
// `pub fn fuzz(data: &[u8])`, uses only its crate, the dependencies of its crate and std, and names
// no other file. Its seeds lie beside it in `fuzz_<name>/`, and `hive_testkit::nightly::seeds` plays
// them on every change. A block adds a target by such a file, never by a line of the workflow.
//
//   list     the targets of the repository, one a line, and the problems of each, which fail it
//   make     writes the package of libFuzzer into the folder, which git ignores: a workspace of its
//            own with every target as a binary `<crate>-<name>`, the crate of each target and the
//            dependencies of that crate as the Cargo workspace resolves them, and a copy of the root
//            Cargo.lock. No manifest of the repository names it.
//   corpus   fetches the corpus of the last run on the schedule on the main branch, the artifact
//            CORPUS, into the folder, with `gh`; a night without one starts from the seeds alone
//   run      runs each target under cargo-fuzz for its share of the night, from the corpus and its
//            seeds, with the dictionary `fuzz/dict/<crate>-<name>.dict` where there is one, and
//            writes the result nightly-out/fuzz-<system>.json in the form of lane.mjs. A crash fails
//            the lane and names the target and the input that the night kept, in base64 where it
//            is 4 KiB or less. In the week each corpus is merged to its least form afterwards.
//
// A crash found at night is added to the seeds of its target together with its fix.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { OUT } from "./lane.mjs";
import { flagsOf } from "./plan.mjs";

/** The version of libfuzzer-sys that the package names, which cargo-fuzz 0.13.2 builds against. */
export const LIBFUZZER = "=0.4.13";
/** The path of a fuzz target: its crate, and its name. */
export const TARGET = /^crates\/([^/]+)\/tests\/(?:.+\/)?fuzz_([a-z0-9_]+)\.rs$/;
/**
 * The path of a file in a folder whose name begins with fuzz, under the tests of a crate: the folder.
 * Such a folder that holds no `.rs` file of its own is a folder of seeds.
 */
const SEED = /^(crates\/[^/]+\/tests\/(?:.+\/)?fuzz[^/]*)\/([^/]+)$/;
/** Where the lane keeps the package, the corpus and the dictionaries. */
export const MADE = "fuzz/made";
export const CORPUS_FOLDER = "fuzz/corpus";
export const DICT = "fuzz/dict";
/** The artifact that keeps the corpus from one night to the next. */
export const CORPUS = "fuzz-corpus";
/** The seconds of the lane, shared among the targets, on a night and in the week. */
export const NIGHT_SECONDS = 1800;
export const WEEK_SECONDS = 3600;
/** The largest input that a result carries whole, in base64. */
export const WHOLE = 4096;

/**
 * The fuzz targets among the paths of the repository, in the order of their binaries.
 * @param {string[]} paths paths from the root, with `/`
 * @returns {{ crate: string, name: string, file: string, bin: string }[]}
 */
export function targetsOf(paths) {
  return paths
    .flatMap((file) => {
      const found = TARGET.exec(file);
      return found ? [{ crate: found[1], name: found[2], file, bin: `${found[1]}-${found[2]}` }] : [];
    })
    .sort((a, b) => (a.bin < b.bin ? -1 : a.bin > b.bin ? 1 : 0));
}

/**
 * The problems of the layout: two targets of one binary, and a folder of seeds without its target.
 * A folder of seeds is a folder whose name begins with fuzz and that holds no `.rs` file, so one
 * renamed apart from its target, which would play no seed, is named; a folder of modules such as
 * `tests/fuzz/` is not one.
 * @param {string[]} paths
 */
export function layoutProblemsOf(paths) {
  const problems = [];
  const targets = targetsOf(paths);
  const bins = new Map();
  for (const t of targets) {
    if (bins.has(t.bin)) problems.push(`${t.file} and ${bins.get(t.bin)} are both the target ${t.bin}`);
    bins.set(t.bin, t.file);
  }
  /** @type {Map<string, boolean>} each folder whose name begins with fuzz, and whether it holds code */
  const folders = new Map();
  for (const file of paths) {
    const found = SEED.exec(file);
    if (found) folders.set(found[1], (folders.get(found[1]) ?? false) || found[2].endsWith(".rs"));
  }
  const files = new Set(targets.map((t) => t.file));
  for (const [folder, code] of folders) {
    if (!code && !files.has(`${folder}.rs`)) problems.push(`${folder}/ holds seeds of no target: ${folder}.rs is not there`);
  }
  const named = new Set(targets.map((t) => t.bin));
  for (const file of paths) {
    if (!file.startsWith(`${DICT}/`)) continue;
    const bin = /^([a-z0-9_-]+)\.dict$/.exec(file.slice(DICT.length + 1))?.[1];
    if (bin === undefined) problems.push(`${file} is no dictionary <crate>-<name>.dict`);
    else if (!named.has(bin)) problems.push(`${file} is the dictionary of no target: there is no target ${bin}`);
  }
  return problems;
}

/**
 * The problems of a dictionary of libFuzzer: each line is empty, a comment, `name="value"` or
 * `"value"`, whose value escapes only `\\`, `\"` and `\xAB`.
 * @param {string} text
 */
export function dictProblemsOf(text) {
  const problems = [];
  for (const [at, line] of text.split("\n").entries()) {
    const bare = line.replace(/\r$/, "").trim();
    if (bare === "" || bare.startsWith("#")) continue;
    if (!/^(?:[A-Za-z0-9_]+=)?"(?:[^"\\]|\\\\|\\"|\\x[0-9A-Fa-f]{2})*"$/.test(bare)) problems.push(`line ${at + 1} is no word name="value": ${bare}`);
  }
  return problems;
}

/**
 * The problems of the text of a target against the rule of folders: it holds `pub fn fuzz` over
 * bytes, and it names no other file, by `mod x;`, `include!`, `include_str!`, `include_bytes!` or
 * `#[path]`.
 * @param {string} text
 */
export function problemsOf(text) {
  const code = text.replace(/\/\/[^\n]*/g, "");
  const problems = [];
  if (!/\bpub\s+fn\s+fuzz\s*\(\s*\w+\s*:\s*&\s*\[\s*u8\s*\]\s*\)/.test(code)) problems.push("it holds no pub fn fuzz(data: &[u8])");
  for (const m of code.matchAll(/^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/gm)) problems.push(`it names another file: mod ${m[1]};`);
  for (const m of code.matchAll(/\b(include|include_str|include_bytes)!/g)) problems.push(`it names another file: ${m[1]}!`);
  if (/#\s*\[\s*path\s*=/.test(code)) problems.push("it names another file: #[path]");
  return problems;
}

/**
 * The dependency tables of a manifest, in the form that the manifests of the Cargo workspace keep:
 * one entry a line, `name = "<version>"`, `name.workspace = true` or `name = { ... }` of strings,
 * booleans and lists of strings. Anything else in such a table is refused.
 * @param {string} text
 * @returns {Map<string, Map<string, Record<string, string | boolean | string[]>>>} each table, by its header
 */
export function dependenciesOf(text) {
  /** @type {Map<string, Map<string, Record<string, string | boolean | string[]>>>} */
  const tables = new Map();
  /** @type {Map<string, Record<string, string | boolean | string[]>> | null} */
  let table = null;
  for (const [at, raw] of text.split("\n").entries()) {
    const line = raw.replace(/\s+#.*$/, "").trim();
    if (line === "" || line.startsWith("#")) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      const name = header[1].trim();
      table = /^(?:target\.'[^']+'\.)?dependencies$|^workspace\.dependencies$/.test(name) ? new Map() : null;
      if (table) tables.set(name, table);
      continue;
    }
    if (table === null) continue;
    const entry = /^([A-Za-z0-9_-]+)(\.workspace)?\s*=\s*(.+)$/.exec(line);
    if (!entry) throw new Error(`line ${at + 1}: no entry of a dependency: ${line}`);
    const [, name, dotted, value] = entry;
    if (dotted) {
      if (value !== "true") throw new Error(`line ${at + 1}: ${name}.workspace is true or absent`);
      table.set(name, { workspace: true });
    } else if (value.startsWith('"')) table.set(name, { version: JSON.parse(value) });
    else if (value.startsWith("{") && value.endsWith("}")) table.set(name, inlineOf(value.slice(1, -1), at + 1));
    else throw new Error(`line ${at + 1}: a dependency is a string or an inline table: ${line}`);
  }
  return tables;
}

/**
 * An inline table of strings, booleans and lists of strings.
 * @param {string} text
 * @param {number} line
 */
function inlineOf(text, line) {
  /** @type {Record<string, string | boolean | string[]>} */
  const table = {};
  const pair = /\s*([A-Za-z0-9_-]+)\s*=\s*("(?:[^"\\]|\\.)*"|true|false|\[[^\]]*\])\s*(?:,|$)/y;
  let at = 0;
  while (at < text.trim().length) {
    pair.lastIndex = at;
    const m = pair.exec(text);
    if (!m) throw new Error(`line ${line}: an inline table of strings, booleans and lists of strings: {${text}}`);
    table[m[1]] = m[2] === "true" ? true : m[2] === "false" ? false : JSON.parse(m[2]);
    at = pair.lastIndex;
  }
  return table;
}

/**
 * A dependency as the package names it: a crate of the Cargo workspace by its absolute path, one
 * from the registry by its version, with the features of both the crate and the workspace.
 * @param {string} name
 * @param {Record<string, string | boolean | string[]>} spec
 * @param {Map<string, Record<string, string | boolean | string[]>>} workspace the workspace's dependencies
 * @param {string} from the folder whose manifest names it
 * @param {string} root the folder of the Cargo workspace
 */
function resolvedOf(name, spec, workspace, from, root) {
  let base = spec;
  let dir = from;
  if (spec.workspace === true) {
    const shared = workspace.get(name);
    if (!shared) throw new Error(`${name} is named from the workspace, which does not list it`);
    base = { ...shared, ...spec, features: [...new Set([...(/** @type {string[]} */ (shared.features) ?? []), ...(/** @type {string[]} */ (spec.features) ?? [])])] };
    dir = root;
  }
  /** @type {Record<string, string | boolean | string[]>} */
  const out = {};
  if (typeof base.package === "string") out.package = base.package;
  if (typeof base.version === "string") out.version = base.version;
  if (typeof base.path === "string") out.path = path.resolve(dir, base.path).replaceAll("\\", "/");
  if (base["default-features"] === false) out["default-features"] = false;
  const features = /** @type {string[] | undefined} */ (base.features);
  if (features?.length) out.features = [...features].sort();
  return out;
}

/** @param {Record<string, string | boolean | string[]>} spec */
const tomlOf = (spec) => `{ ${Object.entries(spec).map(([k, v]) => `${k} = ${JSON.stringify(v)}`).join(", ")} }`;

/**
 * The package of the night: its manifest and the source of each binary.
 * @param {{ crate: string, name: string, file: string, bin: string }[]} targets
 * @param {Map<string, { dir: string, manifest: string, lib: boolean }>} manifests each crate of a target: its folder, the text of its manifest, whether it has a library
 * @param {string} workspace the text of the root manifest
 * @param {string} root the folder of the Cargo workspace
 * @returns {{ manifest: string, bins: Map<string, string> }}
 */
export function packageOf(targets, manifests, workspace, root) {
  const shared = dependenciesOf(workspace).get("workspace.dependencies") ?? new Map();
  const edition = /^\s*edition\s*=\s*"([^"]+)"/m.exec(workspace.slice(workspace.indexOf("[workspace.package]")))?.[1] ?? "2024";
  /** @type {Map<string, Map<string, Record<string, string | boolean | string[]>>>} */
  const tables = new Map([["dependencies", new Map([["libfuzzer-sys", { version: LIBFUZZER }]])]]);
  const add = (/** @type {string} */ table, /** @type {string} */ name, /** @type {Record<string, string | boolean | string[]>} */ spec) => {
    const into = tables.get(table) ?? new Map();
    tables.set(table, into);
    const had = into.get(name);
    if (had === undefined) return void into.set(name, spec);
    const rest = (/** @type {Record<string, unknown>} */ s) => JSON.stringify({ ...s, features: undefined, "default-features": undefined });
    if (rest(had) !== rest(spec)) throw new Error(`${name} is named two ways: ${tomlOf(had)} and ${tomlOf(spec)}`);
    const features = [...new Set([...(/** @type {string[]} */ (had.features) ?? []), ...(/** @type {string[]} */ (spec.features) ?? [])])].sort();
    const merged = { ...had, features };
    if (had["default-features"] !== false || spec["default-features"] !== false) delete merged["default-features"];
    if (!features.length) delete merged.features;
    into.set(name, merged);
  };
  for (const crate of new Set(targets.map((t) => t.crate))) {
    const of = manifests.get(crate);
    if (!of) throw new Error(`the crate ${crate} of a target has no manifest`);
    if (of.lib) add("dependencies", crate, { path: of.dir.replaceAll("\\", "/") });
    for (const [table, entries] of dependenciesOf(of.manifest)) {
      if (table === "workspace.dependencies") continue;
      for (const [name, spec] of entries) if (spec.optional !== true) add(table, name, resolvedOf(name, spec, shared, of.dir, root));
    }
  }
  const lines = ["# Written by tools/nightly/fuzz.mjs make for the lane fuzz of the night. Not kept.", "[package]", 'name = "hive-fuzz"', 'version = "0.0.0"', `edition = "${edition}"`, "publish = false", "", "[package.metadata]", "cargo-fuzz = true", "", "[workspace]", ""];
  for (const [table, entries] of [...tables].sort(([a], [b]) => (a === "dependencies" ? -1 : b === "dependencies" ? 1 : a < b ? -1 : 1))) {
    lines.push(`[${table}]`, ...[...entries].sort(([a], [b]) => (a < b ? -1 : 1)).map(([name, spec]) => `${name} = ${tomlOf(spec)}`), "");
  }
  /** @type {Map<string, string>} */
  const bins = new Map();
  for (const t of targets) {
    lines.push("[[bin]]", `name = "${t.bin}"`, `path = "targets/${t.bin}.rs"`, "test = false", "doc = false", "bench = false", "");
    const file = path.resolve(root, t.file).replaceAll("\\", "/");
    bins.set(t.bin, `#![no_main]\n\n#[path = ${JSON.stringify(file)}]\nmod target;\n\nlibfuzzer_sys::fuzz_target!(|data: &[u8]| target::fuzz(data));\n`);
  }
  return { manifest: lines.join("\n"), bins };
}

/**
 * The seconds of each target: the seconds of the lane shared alike, and at least `least` each.
 * @param {{ bin: string }[]} targets
 * @param {number} seconds
 * @param {number} [least]
 */
export function sharesOf(targets, seconds, least = 60) {
  const each = Math.max(least, Math.floor(seconds / Math.max(1, targets.length)));
  return new Map(targets.map((t) => [t.bin, each]));
}

/**
 * The command that fuzzes one target for its share: the corpus of the nights first, which libFuzzer
 * adds to, then the seeds, which it only reads.
 * @param {{ bin: string, file: string }} target
 * @param {number} seconds
 * @param {{ dict: boolean, seeds: boolean }} has whether the target has a dictionary and seeds
 */
export function runArgsOf(target, seconds, has) {
  const argv = ["cargo", "fuzz", "run", "--fuzz-dir", MADE, "-s", "none", "-O", "-a", target.bin, `${CORPUS_FOLDER}/${target.bin}`];
  if (has.seeds) argv.push(target.file.replace(/\.rs$/, ""));
  argv.push("--", `-max_total_time=${seconds}`, "-timeout=10", "-rss_limit_mb=2048");
  if (has.dict) argv.push(`-dict=${DICT}/${target.bin}.dict`);
  return argv;
}

/**
 * The command that merges the corpus of a target to its least form, in the week.
 * @param {{ bin: string }} target
 */
export const mergeArgsOf = (target) => ["cargo", "fuzz", "cmin", "--fuzz-dir", MADE, "-s", "none", "-O", "-a", target.bin, `${CORPUS_FOLDER}/${target.bin}`];

/**
 * The result of the lane on a system, in the form of lane.mjs, from the run of each target.
 * @param {{ system: string, night: string }} of
 * @param {{ bin: string, code: number | null, found: { file: string, bytes: Buffer }[] }[]} runs
 */
export function resultOf({ system, night }, runs) {
  const failures = [];
  const found = [];
  for (const run of runs) {
    if (run.code === 0) continue;
    if (run.found.length === 0) failures.push(`${system}: ${run.bin}: cargo fuzz ended with ${run.code} and kept no input`);
    for (const input of run.found) {
      failures.push(`${system}: ${run.bin}: ${input.file}`);
      found.push({ target: run.bin, file: input.file, size: input.bytes.length, base64: input.bytes.length <= WHOLE ? input.bytes.toString("base64") : null });
    }
  }
  return { lane: "fuzz", system, night, passed: failures.length === 0, failures, flaky: [], reports: [], found };
}

/**
 * Fetches the corpus of the last completed run on the schedule on the main branch that kept one.
 * @param {string} folder
 * @param {string} repository
 * @param {(argv: string[]) => { code: number | null, out: string }} run
 * @returns {number | null} the run whose corpus was fetched, or null
 */
export function fetchCorpus(folder, repository, run) {
  const listed = run(["gh", "run", "list", "--repo", repository, "--workflow", "nightly.yml", "--branch", "main", "--event", "schedule", "--status", "completed", "--limit", "10", "--json", "databaseId"]);
  if (listed.code !== 0) return null;
  for (const { databaseId } of JSON.parse(listed.out || "[]")) {
    if (run(["gh", "run", "download", String(databaseId), "--repo", repository, "--name", CORPUS, "--dir", folder]).code === 0) return databaseId;
  }
  return null;
}

/** The paths of the repository that git knows, with `/`. */
const pathsOf = (/** @type {string} */ root) => execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).split("\0").filter(Boolean);

/**
 * Every problem of the targets of a repository: of its layout, and of the text of each target.
 * @param {string} root
 * @param {string[]} paths
 */
export function allProblemsOf(root, paths) {
  return [
    ...layoutProblemsOf(paths),
    ...targetsOf(paths).flatMap((t) => problemsOf(fs.readFileSync(path.join(root, t.file), "utf8")).map((p) => `${t.file}: ${p}`)),
    ...paths.filter((p) => p.startsWith(`${DICT}/`) && p.endsWith(".dict")).flatMap((p) => dictProblemsOf(fs.readFileSync(path.join(root, p), "utf8")).map((q) => `${p}: ${q}`)),
  ];
}

if (isMain(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2);
  const root = process.cwd();
  const paths = pathsOf(root);
  const targets = targetsOf(paths);
  const problems = allProblemsOf(root, paths);
  for (const problem of problems) process.stderr.write(`${problem}\n`);
  if (problems.length) process.exit(1);
  if (command === "list") {
    for (const t of targets) process.stdout.write(`${t.bin} ${t.file}\n`);
  } else if (command === "make") {
    const folder = path.resolve(root, rest[0] ?? MADE);
    /** @type {Map<string, { dir: string, manifest: string, lib: boolean }>} */
    const manifests = new Map();
    for (const crate of new Set(targets.map((t) => t.crate))) {
      const dir = path.join(root, "crates", crate);
      manifests.set(crate, { dir, manifest: fs.readFileSync(path.join(dir, "Cargo.toml"), "utf8"), lib: fs.existsSync(path.join(dir, "src", "lib.rs")) });
    }
    const made = packageOf(targets, manifests, fs.readFileSync(path.join(root, "Cargo.toml"), "utf8"), root);
    fs.rmSync(path.join(folder, "targets"), { recursive: true, force: true });
    fs.mkdirSync(path.join(folder, "targets"), { recursive: true });
    fs.writeFileSync(path.join(folder, "Cargo.toml"), made.manifest);
    fs.copyFileSync(path.join(root, "Cargo.lock"), path.join(folder, "Cargo.lock"));
    for (const [bin, source] of made.bins) fs.writeFileSync(path.join(folder, "targets", `${bin}.rs`), source);
    process.stdout.write(`The package of ${made.bins.size} targets is written to ${path.relative(root, folder)}.\n`);
  } else if (command === "corpus") {
    const folder = path.resolve(root, rest[0] ?? CORPUS_FOLDER);
    fs.mkdirSync(folder, { recursive: true });
    const run = (/** @type {string[]} */ argv) => {
      const done = spawnSync(argv[0], argv.slice(1), { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
      return { code: done.status, out: done.stdout ?? "" };
    };
    const from = fetchCorpus(folder, process.env.GITHUB_REPOSITORY ?? "", run);
    process.stdout.write(from === null ? "No corpus of an earlier night: the targets start from their seeds.\n" : `The corpus of run ${from} is fetched.\n`);
  } else if (command === "run") {
    const flags = flagsOf(rest, ["system", "night", "week"]);
    const week = flags.week === "true";
    const shares = sharesOf(targets, week ? WEEK_SECONDS : NIGHT_SECONDS);
    const runs = [];
    for (const t of targets) {
      const artifacts = path.join(root, MADE, "artifacts", t.bin);
      fs.mkdirSync(path.join(root, CORPUS_FOLDER, t.bin), { recursive: true });
      const before = new Set(fs.existsSync(artifacts) ? fs.readdirSync(artifacts) : []);
      const has = { dict: fs.existsSync(path.join(root, DICT, `${t.bin}.dict`)), seeds: fs.existsSync(path.join(root, t.file.replace(/\.rs$/, ""))) };
      const argv = runArgsOf(t, shares.get(t.bin) ?? 60, has);
      const code = spawnSync(argv[0], argv.slice(1), { cwd: root, stdio: "inherit" }).status;
      const found = (fs.existsSync(artifacts) ? fs.readdirSync(artifacts) : []).filter((f) => !before.has(f)).map((file) => ({ file, bytes: fs.readFileSync(path.join(artifacts, file)) }));
      runs.push({ bin: t.bin, code, found });
      if (week && code === 0) spawnSync(mergeArgsOf(t)[0], mergeArgsOf(t).slice(1), { cwd: root, stdio: "inherit" });
    }
    const result = resultOf({ system: flags.system ?? "", night: flags.night ?? "" }, runs);
    fs.mkdirSync(path.join(root, OUT), { recursive: true });
    fs.writeFileSync(path.join(root, OUT, `fuzz-${result.system}.json`), `${JSON.stringify(result, null, 2)}\n`);
    for (const f of result.failures) process.stdout.write(`${f}\n`);
    process.exitCode = result.passed ? 0 : 1;
  } else {
    throw new Error(`${command} is no command of this script. There are: list, make, corpus, run.`);
  }
}
