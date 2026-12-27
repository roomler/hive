// Usage: node tools/nightly/mutants.mjs cores
//        node tools/nightly/mutants.mjs run --shard <k>/<n> --week <true|false> --out <folder>
//        node tools/nightly/mutants.mjs judge <folder>... --system <name> --night <date> --week <true|false> --shards <list> --ended <result>
//
// The lane `mutants` of the night: mutation testing of the pure cores, on Linux x86_64 alone
// (block B23).
//
// A pure core is a source file under `crates/<crate>/src/` whose module doc says, in a sentence of
// its own, that it is a pure core of the nightly mutation lane, or the functions that such a
// sentence names as links ([`name`]), or a function whose own doc says so. The block that writes
// it says so, and adds its module to mutants.json where the crate names modules there, which the lane
// asks for by name. The lane mutates those files and functions with cargo-mutants,
// crate by crate, and runs the unit tests of the crate against each mutant, and the test targets
// that mutants.json names for that crate beside them. Where mutants.json names modules of the crate,
// the unit tests of those alone run: the crate can hold tests of minutes that touch no core. That is
// the stricter way for a mutant that only another test would catch, which is then one that survives.
// It would be the laxer way for one that only makes the tests slow: cargo-mutants sets the time of a
// mutant from that of the tests without one, and a mutant out of its time counts as caught. So
// mutants.json says for such a crate also the least time of a mutant, that which all its unit tests
// gave it.
//
//   cores    the pure cores of the repository, one a line: the file, and the functions where the
//            core is not the whole file
//   run      runs cargo-mutants on one shard of the mutants of every crate with a pure core, and
//            writes what it found under the folder, a folder for each crate. On a night it mutates
//            what changed in the pure cores since the commit of the last night on the schedule
//            whose lane mutants passed, which the history of the nights names (`--in-diff`), so
//            that a night whose lane failed or did not run leaves its lines to the next. It writes
//            ran.json after each crate, and a shard whose mutants outgrow its time is stopped some
//            minutes before the limit of its job and keeps what it found until then. The lane
//            fails, and the base stays, so the week judges those lines whole. In the week it mutates every pure core whole. A shard <k>/<n> is
//            the k-th of n slices of the mutants of each crate, from 0, and the plan of the night
//            gives the shards (plan.mjs).
//   judge    reads what the shards found, a folder of each, and writes the result
//            nightly-out/mutants-<system>.json in the form of lane.mjs. The judge is given the
//            folder of each shard, or the files of the one folder into which the download of the
//            workflow unpacks a run of one shard alone, so a ran.json given as a file is a shard.
//            A shard of the plan, given as its list of JSON, that left nothing fails the lane.
//            Where the job of the shards ended as `cancelled`, which is what the forge makes of a
//            job at its time limit, the failure says that the shard ran out of its time and that
//            what it found stands in its log alone, judged by nobody. A night whose shards found no mutant to test passes and says so. On a night a mutant that
//            survives fails the lane, unless mutants.json lists it as one that changes nothing a
//            test can see, with its reason. In the week the lane holds the share of the mutants
//            that the tests catch against the floor of each crate in mutants.json, and lists the
//            mutants that survive.
//
// A mutant that times out counts as caught, and one that does not build is not counted. What
// cargo-mutants writes is read from the lists of mutants.out; its lock.json names the machine that
// ran it, and is never uploaded.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { BRANCH, linesOf, NIGHTS } from "./history.mjs";
import { OUT } from "./lane.mjs";
import { flagsOf } from "./plan.mjs";

/** The version of cargo-mutants that the lane installs, which nightly.yml pins and a test holds to it. */
export const CARGO_MUTANTS = "27.1.0";
/** The words that make a file, or a function, a pure core. */
export const MARK = /pure cores? of the nightly mutation lane/;
/** The file of the crates of the lane: the tests, the floor and the mutants that change nothing. */
export const CONFIG = "tools/nightly/mutants.json";
/** The jobs of cargo-mutants side by side, on a hosted runner of four processors. */
export const JOBS = 2;
/** The lists of mutants.out, by what became of each mutant. */
export const LISTS = ["caught", "missed", "timeout", "unviable"];
/** The file in which a shard says what it ran. */
export const RAN = "ran.json";

/**
 * The text of the doc lines of a kind, from each run of them, with their marks taken off and the
 * lines joined with a space.
 * @param {string[]} lines
 * @param {string} mark `//!` or `///`
 */
const joined = (lines, mark) => lines.map((line) => line.trim().slice(mark.length).trim()).join(" ");

/**
 * The names that the sentence of each mark in a text names as links, or null for a sentence that
 * names none: then the core is the whole of what the doc is about.
 * @param {string} text
 * @returns {(string[] | null)[]}
 */
function namedOf(text) {
  const found = [];
  const marks = new RegExp(MARK.source, "g");
  for (let match = marks.exec(text); match !== null; match = marks.exec(text)) {
    const before = text.slice(0, match.index);
    const sentence = before.slice(Math.max(before.lastIndexOf(". "), before.lastIndexOf(": ")) + 1);
    const names = [...sentence.matchAll(/\[`([A-Za-z_][A-Za-z0-9_]*)`\]/g)].map((m) => m[1]);
    found.push(names.length ? names : null);
  }
  return found;
}

/**
 * The pure core of the text of a source file: the whole file, the functions that it names, or
 * nothing.
 * @param {string} text
 * @returns {{ whole: boolean, functions: string[] }}
 */
export function coreOf(text) {
  const lines = text.split(/\r?\n/);
  const moduleDoc = joined(lines.filter((line) => line.trimStart().startsWith("//!")), "//!");
  let whole = false;
  const functions = new Set();
  for (const names of namedOf(moduleDoc)) {
    if (names === null) whole = true;
    else for (const name of names) functions.add(name);
  }
  for (let at = 0; at < lines.length; at += 1) {
    if (!lines[at].trimStart().startsWith("///")) continue;
    const doc = [];
    while (at < lines.length && lines[at].trimStart().startsWith("///")) doc.push(lines[at++]);
    while (at < lines.length && /^\s*#\[/.test(lines[at])) at += 1;
    const item = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/.exec(lines[at] ?? "");
    if (item !== null && MARK.test(joined(doc, "///"))) functions.add(item[1]);
  }
  return { whole, functions: whole ? [] : [...functions].sort() };
}

/**
 * The pure cores of a repository, by crate, from the text of each of its files.
 * @param {Map<string, string>} files a path from the root, with `/`, and its text
 * @returns {{ crate: string, file: string, functions: string[] }[]} `functions` is empty where the core is the whole file
 */
export function coresOf(files) {
  const cores = [];
  for (const [file, text] of files) {
    const crate = /^crates\/([^/]+)\/src\/.+\.rs$/.exec(file)?.[1];
    // The words of the mark may break across two lines of a doc, so the file is first read for
    // one word of it alone.
    if (crate === undefined || !/mutation/.test(text)) continue;
    const core = coreOf(text);
    if (core.whole || core.functions.length) cores.push({ crate, file, functions: core.functions });
  }
  return cores.sort((a, b) => a.file.localeCompare(b.file));
}

/** @param {string} text */
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * The expression of cargo-mutants (`--re`) that keeps the mutants of the cores of a crate: every
 * mutant of a file that is a core whole, and of a function that is a core, by the name that
 * cargo-mutants gives it (`replace <function> -> ...`, `replace + with - in <function>`).
 * @param {{ file: string, functions: string[] }[]} cores
 */
export function examineOf(cores) {
  return cores
    .map((c) => (c.functions.length ? `${escaped(c.file)}:.*\\b(?:in|replace) (?:\\w+::)*(?:${c.functions.join("|")})\\b` : `${escaped(c.file)}:`))
    .join("|");
}

/**
 * The path of the module that a source file of a crate holds, as `a::b`, and nothing for its root.
 * @param {string} file `crates/<crate>/src/a/b.rs` or `crates/<crate>/src/a/b/mod.rs`
 */
export const moduleOf = (file) => file.replace(/^crates\/[^/]+\/src\//, "").replace(/(?:^|\/)(?:mod|lib|main)\.rs$|\.rs$/, "").replaceAll("/", "::");

/**
 * What the modules that a crate names in mutants.json leave out of the code: a core that lies in none
 * of them, whose mutants no test would judge, and a module without a file or without a test, whose
 * name would then match nothing and let the tests pass.
 * @param {string} crate
 * @param {string[]} modules
 * @param {Map<string, string>} files a path from the root, with `/`, and its text
 * @returns {string[]}
 */
export function moduleProblemsOf(crate, modules, files) {
  const isIn = (/** @type {string} */ file, /** @type {string} */ module) => `${moduleOf(file)}::`.startsWith(`${module}::`);
  const own = [...files.keys()].filter((file) => file.startsWith(`crates/${crate}/src/`));
  const problems = [];
  for (const { file } of coresOf(new Map(own.map((file) => [file, files.get(file) ?? ""])))) {
    if (!modules.some((module) => isIn(file, module))) problems.push(`${crate}: no module of the crate here judges the core ${file}, so each of its mutants would survive: add "${moduleOf(file)}" to its modules, or the module above it that holds its tests`);
  }
  for (const module of modules) {
    const held = own.filter((file) => isIn(file, module));
    if (held.length === 0) problems.push(`${crate}: there is no module ${module}: name it as the code does, or take it out`);
    else if (!held.some((file) => /^\s*#\[test\]/m.test(files.get(file) ?? ""))) problems.push(`${crate}: the module ${module} holds no test, so it judges nothing`);
  }
  return problems;
}

/**
 * The problems of mutants.json: each crate with its test targets, a floor between 0 and 1, and the
 * mutants that change nothing, each with its file, its mutant and its reason. A crate that holds no
 * pure core is no line of it, so that a line does not outlive its core.
 * @param {any} config
 * @param {Set<string> | null} [withCores] the crates that hold a pure core, where they are known
 * @param {Map<string, string> | null} [files] the source files of the crates and their text, where the modules are held against them
 * @returns {string[]}
 */
export function configProblemsOf(config, withCores = null, files = null) {
  const problems = [];
  if (typeof config?.crates !== "object" || config.crates === null) return ["mutants.json holds no object crates"];
  for (const [crate, c] of Object.entries(/** @type {Record<string, any>} */ (config.crates))) {
    if (withCores !== null && !withCores.has(crate)) problems.push(`${crate}: the crate holds no pure core`);
    if (!Array.isArray(c.tests) || !c.tests.every((t) => typeof t === "string")) problems.push(`${crate}: tests is a list of the names of test targets`);
    if (c.modules !== undefined && (!Array.isArray(c.modules) || c.modules.length === 0 || !c.modules.every((/** @type {unknown} */ m) => typeof m === "string" && /^[a-z_0-9]+(::[a-z_0-9]+)*$/.test(m)))) problems.push(`${crate}: modules is a list of modules of the crate, as a::b`);
    // The names of modules are read by every test binary of the run, and one beside the unit tests has others.
    else if (c.modules !== undefined && c.tests?.length) problems.push(`${crate}: modules stands where tests names no test target`);
    else if (c.modules !== undefined && files !== null) problems.push(...moduleProblemsOf(crate, c.modules, files));
    if ((c.modules === undefined) !== (c.timeout === undefined) || (c.timeout !== undefined && !(Number.isInteger(c.timeout) && c.timeout > 0))) problems.push(`${crate}: timeout is the least time of a mutant in whole seconds, and stands where modules does`);
    if (typeof c.floor !== "number" || c.floor < 0 || c.floor > 1) problems.push(`${crate}: floor is a share between 0 and 1`);
    if (!Array.isArray(c.same)) problems.push(`${crate}: same is a list`);
    for (const s of Array.isArray(c.same) ? c.same : []) {
      if (typeof s?.file !== "string" || typeof s?.mutant !== "string" || typeof s?.reason !== "string" || !s.reason.trim()) problems.push(`${crate}: a mutant that changes nothing names its file, its mutant and its reason: ${JSON.stringify(s)}`);
    }
  }
  return problems;
}

/**
 * The arguments of cargo-mutants for the cores of one crate on one shard.
 * @param {string} crate
 * @param {{ file: string, functions: string[] }[]} cores the cores of the crate
 * @param {{ tests?: string[], modules?: string[], timeout?: number }} config the line of the crate in mutants.json, or nothing
 * @param {{ shard: string, out: string, diff?: string | null }} how `diff` is the file of the diff of a night, and none in the week
 */
export function argsOf(crate, cores, config, { shard, out, diff = null }) {
  return [
    "cargo", "mutants", "--package", crate, "--no-shuffle", "--jobs", String(JOBS), "--shard", shard, "--output", out,
    ...cores.flatMap((c) => ["--file", c.file]),
    "--re", examineOf(cores),
    ...(diff === null ? [] : ["--in-diff", diff]),
    ...(config.timeout === undefined ? [] : ["--minimum-test-timeout", String(config.timeout)]),
    "--", "--lib", ...(config.tests ?? []).flatMap((t) => ["--test", t]),
    ...(config.modules === undefined ? [] : ["--", ...config.modules.map((m) => `${m}::`)]),
  ];
}

/**
 * The commit of the last night on the schedule whose lane mutants passed, from the text of
 * nights.jsonl, or null. A night whose lane failed, or did not run, leaves the base where it was,
 * so that the next night judges its lines again and no line goes unjudged.
 * @param {string} text
 */
export function baseOf(text) {
  const nights = linesOf(text).filter((n) => n.event === "schedule" && n.lanes?.mutants === "passed" && typeof n.commit === "string" && /^[0-9a-f]{7,40}$/.test(n.commit));
  return nights.length ? nights[nights.length - 1].commit : null;
}

/**
 * A line of a list of mutants.out: its file, and the mutant without its place, which moves.
 * @param {string} line `<file>:<line>:<column>: <mutant>`
 */
export function mutantOf(line) {
  const m = /^(.+?):(\d+):(\d+): (.+)$/.exec(line.trim());
  return m === null ? { file: "", line: 0, mutant: line.trim() } : { file: m[1], line: Number(m[2]), mutant: m[4] };
}

/**
 * The result of the lane, in the form of lane.mjs, from what the shards found.
 * @param {{ system: string, night: string, week: boolean }} of
 * @param {{ shard: string, planned?: string[], stopped?: boolean, crates: Record<string, { code: number | null, mutated: boolean, stopped?: boolean, found?: number | null, lists: Record<string, string[]> }> }[]} shards
 * @param {{ crates: Record<string, { floor: number, same: { file: string, mutant: string, reason: string }[] }> }} config
 * @param {number} expected the shards that the run had
 * @param {string} [ended] the result of the job of the shards, as `needs` gives it: `cancelled` where the time limit stopped a shard and none failed
 */
export function resultOf({ system, night, week }, shards, config, expected, ended = "") {
  const failures = [];
  const without = `${expected - shards.length} of ${expected} shards`;
  if (shards.length < expected) failures.push(ended === "cancelled" ? `${system}: ran out of its time: ${without} stopped at the limit of the job, and the mutants that survived there stand in the log of the shard alone` : `${system}: ${without} left nothing: their job ended before cargo-mutants did`);
  // A crate that a shard did not finish is judged by its survivors alone: its share is of a part.
  const unfinished = new Set();
  for (const s of [...shards].sort((a, b) => a.shard.localeCompare(b.shard, "en", { numeric: true }))) {
    const missing = (s.planned ?? []).filter((crate) => !Object.hasOwn(s.crates, crate));
    const cut = Object.entries(s.crates).filter(([, ran]) => ran.stopped);
    for (const crate of [...missing, ...cut.map(([crate]) => crate)]) unfinished.add(crate);
    for (const [crate, ran] of cut) {
      const tested = LISTS.reduce((sum, list) => sum + (ran.lists[list] ?? []).length, 0);
      failures.push(`${system}: ran out of its time: shard ${s.shard} stopped in ${crate} after ${tested} ${typeof ran.found === "number" ? `of ${ran.found} ` : ""}mutants`);
    }
    if (missing.length) failures.push(`${system}: ${s.stopped ? "ran out of its time" : "ended early"}: shard ${s.shard} did not reach ${missing.join(", ")}`);
  }
  /** @type {Record<string, { caught: number, missed: number, timeout: number, unviable: number, share: number }>} */
  const shares = {};
  const survivors = [];
  const crates = new Set(shards.flatMap((s) => Object.keys(s.crates)));
  for (const crate of [...crates].sort()) {
    const counts = { caught: 0, missed: 0, timeout: 0, unviable: 0 };
    const same = config.crates[crate]?.same ?? [];
    for (const shard of shards) {
      const ran = shard.crates[crate];
      if (ran === undefined) continue;
      // cargo-mutants ends with 0 where every mutant was caught, 2 where one survived and 3 where
      // one timed out: anything else is no answer, such as tests that fail without a mutant (4).
      if (ran.mutated && !ran.stopped && ![0, 2, 3].includes(ran.code ?? -1)) failures.push(`${system}: ${crate}, shard ${shard.shard}: cargo-mutants ended with ${ran.code === null ? "a signal" : `code ${ran.code}`}`);
      for (const list of LISTS) {
        for (const line of ran.lists[list] ?? []) {
          const m = mutantOf(line);
          if (list === "missed" && same.some((s) => s.file === m.file && s.mutant === m.mutant)) continue;
          counts[/** @type {"caught" | "missed" | "timeout" | "unviable"} */ (list)] += 1;
          if (list === "missed") survivors.push(`${crate}: ${line.trim()}`);
        }
      }
    }
    const viable = counts.caught + counts.timeout + counts.missed;
    shares[crate] = { ...counts, share: viable ? (counts.caught + counts.timeout) / viable : 1 };
    // In the week every core is mutated whole, so a crate with a core that yields no viable mutant
    // means that the expression of its cores matches none, or that none of them builds.
    if (week && viable === 0 && !unfinished.has(crate)) failures.push(`${system}: ${crate} yields no viable mutant in the week: the expression of its cores matches none, or none of them builds`);
    const floor = config.crates[crate]?.floor ?? 0;
    if (week && shares[crate].share < floor && !unfinished.has(crate)) failures.push(`${system}: ${crate} caught ${(shares[crate].share * 100).toFixed(1)} % of its mutants, under its floor of ${(floor * 100).toFixed(1)} %`);
  }
  if (!week) failures.push(...survivors.map((s) => `${system}: a mutant survives: ${s}`));
  return { lane: "mutants", system, night, passed: failures.length === 0, failures, flaky: [], reports: [], shares, survivors };
}

/**
 * What the judge prints: the share of each crate, each mutant that survives, and each failure, or
 * a line that says the night found no mutant to test, where it passed with none. In the week a
 * crate without a viable mutant fails, so a lane that passes with none is a night.
 * @param {{ system?: string, passed?: boolean, shares: Record<string, { caught: number, missed: number, timeout: number, unviable: number, share: number }>, survivors: string[], failures: string[] }} result
 * @returns {string[]}
 */
export function reportOf(result) {
  return [
    ...Object.entries(result.shares).map(([crate, s]) => `${crate}: ${s.caught} caught, ${s.timeout} timed out, ${s.missed} survived, ${s.unviable} unviable: ${(s.share * 100).toFixed(1)} %`),
    ...result.survivors.map((s) => `survives: ${s}`),
    ...result.failures,
    ...(result.passed && Object.values(result.shares).every((s) => s.caught + s.missed + s.timeout + s.unviable === 0)
      ? [`${result.system}: no mutant to test this night: nothing that cargo-mutants mutates changed in the pure cores since the base`]
      : []),
  ];
}

/**
 * What the shards found, from the paths given to the judge: a folder that holds the ran.json of a
 * shard, or that file itself. The download of the workflow unpacks the artifact of each shard into
 * a folder of its own where there are several, and the one artifact of a night straight into the
 * folder of the download, so `mutants-in/*` names the ran.json of that night as a file. A path
 * that is neither is passed over, and a file named twice counts once.
 * @param {string[]} paths
 * @returns {any[]}
 */
export function shardsIn(paths) {
  const files = new Set();
  for (const given of paths) {
    const file = path.basename(given) === RAN ? given : path.join(given, RAN);
    if (fs.existsSync(file) && fs.statSync(file).isFile()) files.add(fs.realpathSync(file));
  }
  return [...files].map((file) => JSON.parse(fs.readFileSync(file, "utf8")));
}

/** @param {string} root */
const pathsOf = (root) => execFileSync("git", ["ls-files", "-z", "--", "crates"], { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).split("\0").filter(Boolean);

/**
 * The source files of the crates and their text.
 * @param {string} root
 */
export const filesIn = (root) => new Map(pathsOf(root).filter((p) => p.endsWith(".rs")).map((p) => [p, fs.readFileSync(path.join(root, p), "utf8")]));

/** @param {string} root */
const coresIn = (root) => coresOf(filesIn(root));

/** @param {string} root */
function configIn(root) {
  const config = JSON.parse(fs.readFileSync(path.join(root, CONFIG), "utf8"));
  const files = filesIn(root);
  const problems = configProblemsOf(config, new Set(coresOf(files).map((c) => c.crate)), files);
  if (problems.length) throw new Error(`${CONFIG}:\n${problems.join("\n")}`);
  return config;
}

/**
 * The lists of what cargo-mutants wrote for a crate so far, and how many mutants it had to test, or
 * null where it ended before it knew. cargo-mutants adds a mutant to its list as it judges it, so
 * the lists of a run that was stopped hold what it found.
 * @param {string} made the folder mutants.out
 */
function listsIn(made) {
  /** @type {Record<string, string[]>} */
  const lists = {};
  for (const list of LISTS) {
    const file = path.join(made, `${list}.txt`);
    lists[list] = fs.existsSync(file) ? fs.readFileSync(file, "utf8").split(/\r?\n/).filter((l) => l.trim()) : [];
  }
  const all = path.join(made, "mutants.json");
  let found = null;
  try {
    const read = fs.existsSync(all) ? JSON.parse(fs.readFileSync(all, "utf8")) : null;
    if (Array.isArray(read)) found = read.length;
  } catch {
    // A file that was cut as it was written tells no number.
  }
  return { lists, found };
}

/**
 * Runs the crates of a shard one after the other, and writes what it found to the file RAN before
 * the first crate and after each, so that a shard that ends early leaves what it had. Where the
 * shard is told to stop, the crate in hand is kept as far as it came, and no other is begun.
 * @param {{ crate: string, folder: string, argv: string[] | null }[]} work each crate with its folder, and its command, or null where nothing changed in it
 * @param {string} shard
 * @param {string} out
 * @param {{ spawn: (argv: string[]) => Promise<number | null>, stopped: () => boolean }} io what runs a command, and whether the shard was told to stop
 */
export async function runCrates(work, shard, out, { spawn, stopped }) {
  /** @type {Record<string, { code: number | null, mutated: boolean, stopped?: boolean, found?: number | null, lists: Record<string, string[]> }>} */
  const crates = {};
  const planned = work.map((w) => w.crate);
  const keep = () => fs.writeFileSync(path.join(out, RAN), `${JSON.stringify({ shard, planned, stopped: stopped(), crates }, null, 2)}\n`);
  for (const { crate, argv } of work) if (argv === null) crates[crate] = { code: 0, mutated: false, lists: {} };
  keep();
  for (const { crate, folder, argv } of work) {
    if (argv === null) continue;
    if (stopped()) break;
    process.stdout.write(`${argv.join(" ")}\n`);
    const code = await spawn(argv);
    const made = path.join(folder, "mutants.out");
    const { lists, found } = listsIn(made);
    fs.rmSync(made, { recursive: true, force: true });
    crates[crate] = { code, mutated: true, ...(stopped() ? { stopped: true, found } : {}), lists };
    keep();
  }
  keep();
}

/**
 * Runs one shard of every crate with a pure core. The step of the workflow stops it with SIGINT
 * some minutes before the limit of its job (`timeout`), which reaches cargo-mutants as well: it
 * ends its builds and its tests, and the shard keeps what it had. The clock is that of `timeout`,
 * and none is read here.
 * @param {string} root
 * @param {{ shard: string, week: boolean, out: string }} how
 */
async function run(root, { shard, week, out }) {
  if (!/^\d+\/\d+$/.test(shard) || Number(shard.split("/")[0]) >= Number(shard.split("/")[1])) throw new Error(`a shard is <k>/<n>, k from 0 to n - 1, not ${shard}`);
  let told = false;
  process.on("SIGINT", () => (told = true));
  const config = configIn(root);
  const cores = coresIn(root);
  let base = null;
  if (!week) {
    const nights = spawnSync("git", ["show", `origin/${BRANCH}:${NIGHTS}`], { cwd: root, encoding: "utf8" });
    base = baseOf(nights.status === 0 ? nights.stdout : "");
    process.stdout.write(base === null ? "No night on the schedule before this one whose lane mutants passed: nothing changed to mutate.\n" : `The night mutates what changed in the pure cores since ${base}.\n`);
  }
  fs.mkdirSync(out, { recursive: true });
  const work = [...new Set(cores.map((c) => c.crate))].sort().map((crate) => {
    const mine = cores.filter((c) => c.crate === crate);
    const folder = path.join(out, crate);
    fs.mkdirSync(folder, { recursive: true });
    let diff = null;
    if (!week) {
      const text = base === null ? "" : execFileSync("git", ["diff", `${base}...HEAD`, "--", ...mine.map((c) => c.file)], { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
      if (!text.trim()) return { crate, folder, argv: null };
      diff = path.join(folder, "night.diff");
      fs.writeFileSync(diff, text);
    }
    return { crate, folder, argv: argsOf(crate, mine, config.crates[crate] ?? {}, { shard, out: folder, diff }) };
  });
  const started = (/** @type {string[]} */ argv) =>
    new Promise((/** @type {(code: number | null) => void} */ done, failed) => {
      spawn(argv[0], argv.slice(1), { cwd: root, stdio: "inherit" }).on("error", failed).on("close", done);
    });
  await runCrates(work, shard, out, { spawn: started, stopped: () => told });
}

if (isMain(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2);
  const root = process.cwd();
  if (command === "cores") {
    for (const c of coresIn(root)) process.stdout.write(`${c.file}${c.functions.length ? ` ${c.functions.join(" ")}` : ""}\n`);
  } else if (command === "run") {
    const flags = flagsOf(rest, ["shard", "week", "out"]);
    await run(root, { shard: flags.shard ?? "0/1", week: flags.week === "true", out: path.resolve(root, flags.out ?? "mutants-out") });
  } else if (command === "judge") {
    const at = rest.findIndex((a) => a.startsWith("--"));
    const folders = at < 0 ? rest : rest.slice(0, at);
    const flags = flagsOf(at < 0 ? [] : rest.slice(at), ["system", "night", "week", "shards", "ended"]);
    const shards = shardsIn(folders);
    const planned = JSON.parse(flags.shards ?? "[0]");
    if (!Array.isArray(planned) || planned.length === 0) throw new Error(`--shards is the list of the shards of the plan, not ${flags.shards}`);
    const result = resultOf({ system: flags.system ?? "", night: flags.night ?? "", week: flags.week === "true" }, shards, configIn(root), planned.length, flags.ended);
    fs.mkdirSync(path.join(root, OUT), { recursive: true });
    fs.writeFileSync(path.join(root, OUT, `mutants-${result.system}.json`), `${JSON.stringify(result, null, 2)}\n`);
    for (const line of reportOf(result)) process.stdout.write(`${line}\n`);
    process.exitCode = result.passed ? 0 : 1;
  } else {
    throw new Error(`${command} is no command of this script. There are: cores, run, judge.`);
  }
}
