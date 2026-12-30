// Usage: node tools/nightly/lane.mjs <measure|tests|kill|schema|ledger> --system <name> --night <date> [--scale <n>] [--tries <n>] [--temp <folder>]
//
// Runs one lane of the night on one system, and writes a result for each ticket of the lane to
// nightly-out/<ticket>-<system>.json, beside the report of nextest of each run, which is
// nightly-out/<ticket>-<system>[-<try>].xml:
//   { lane, system, night, image, cpu, passed, failures: [text], flaky: [test], reports: [file] }
// `image` names the image of the runner, as a hosted runner names it in ImageOS and ImageVersion,
// or is null on a machine that names none: the record of the budgets says when it changed. `cpu` is
// the model of the processor, or null where the system does not say it: the record compares the nights on
// one model, since the machines of a hosted runner are not all alike.
// It ends with 0 where every ticket of the lane passed, and 1 otherwise, so that the job fails with
// its lane while the job `record` still reads what it found.
//
//   measure   the performance budgets, then the soak, on one build for release. The tests of every
//             module named `load` at the root of a test target, and of every test binary named
//             `load`, run TRIES times, one test at a time, for a minute each where the test reads
//             HIVE_LOAD_SECONDS: the ticket `budgets`. The tests of every module named `soak`, at
//             any depth, and of every test binary named `soak`, run once, at the scale of the night
//             or the week, which HIVE_SOAK_SCALE names, with `temp` as the temporary folder on
//             Windows where it names one: the ticket `soak`. Both run the tests that
//             are ignored too, since a soak is ignored on every change.
//   tests     every test of the Cargo workspace, once more, under the nextest profile `nightly`,
//             which tries a failed test once more: the ticket `tests`, and the flaky tests that
//             the report names
//   kill      the kill tests of the night, in the job of the lane tests after it, on its build and
//             under the same profile, in a step of its own with its own time bound: the tests
//             that are ignored in every module named `kill`, at any depth, and in every test
//             binary named `kill`, and no other ignored test. Each plays a thousand rounds of
//             ending a process at a point of its work; a child of a round, ignored as well, does
//             nothing without the round that starts it. The ticket `kill`.
//   schema    on Linux x86_64 alone, the exported schema of an event held against its reader: the
//             tests of the module `nightly::schema` of the kit, the ignored one included, which
//             writes about 206,000 cases to the file that HIVE_SCHEMA_CASES names in the folder of
//             the build, then a clean install of tools/nightly/schema from its lock, then its judge
//             on the cases: the ticket `schema`, which names each fault of the judge. A step
//             after one that failed does not run.
//   ledger    the page of the coverage ledger, docs/testing/ledger.md, against what its generator
//             writes from the sources of the checkout (tools/ledger/ledger.mjs check), and every
//             thing of it by a test or a written reason: the ticket `ledger`, which names each line
//             that the check printed. A pull request holds only that every thing has a test or a
//             reason, since the page lists every skipped test and almost every change would have to
//             write it; a change in the name of block B23 writes it again with
//             `node tools/ledger/ledger.mjs write`. It runs no cargo and writes no report.
//
// A block adds a test to these lanes by a file or a module of that name, never by a line of the
// workflow. The filter of a lane names a test binary only where the workspace holds one of that
// name, which `cargo metadata` tells: nextest refuses a filter that names a binary it does not
// have. No lane calls a model, and none needs a network but to fetch what cargo installs.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { main as ledgerMain } from "../ledger/ledger.mjs";
import { flagsOf, NIGHT_SCALE } from "./plan.mjs";

/** The tests of the soak in a module named `soak`, at any depth. */
export const SOAK = "test(/(^|::)soak::/)";
/**
 * The kill tests in a module named `kill`, at any depth, which the lane `kill` runs where they are
 * ignored: a thousand rounds a night, where a change runs a round at each point.
 */
export const KILL = "test(/(^|::)kill::/)";
/**
 * The tests of the performance budgets in a module named `load` at the root of a test target. A
 * module named `load` in the source of a library is no budget: the loader of the registry is one.
 */
export const LOAD = "kind(test) & test(/^load::/)";

/**
 * The filter of the tests of a module, and of the test binary of the same name where the
 * workspace holds one. nextest refuses a filter whose `binary_id` matches no binary.
 * @param {"load" | "soak" | "kill"} name
 * @param {Set<string>} targets the names of the test targets of the workspace
 */
export const filterOf = (name, targets) => {
  const tests = { load: LOAD, soak: SOAK, kill: KILL }[name];
  return targets.has(name) ? `binary_id(/::${name}$/) | (${tests})` : tests;
};

/**
 * The names of the test targets of the workspace, from the metadata that `cargo metadata` gives.
 * @param {{ packages: { targets: { name: string, kind: string[] }[] }[] }} metadata
 */
export const testTargetsOf = (metadata) => new Set(metadata.packages.flatMap((p) => p.targets.filter((t) => t.kind.includes("test")).map((t) => t.name)));

/**
 * The names of the test targets that a lane needs: those of the workspace for the lanes `measure`
 * and `kill`, which `cargo metadata` gives, and none for any other lane, which names no binary.
 * @param {string} lane
 * @param {string} root the folder of the workspace
 * @param {(argv: string[], cwd: string) => string} [run] what runs a command and gives its output, which a test replaces
 */
export function targetsOf(lane, root, run = (argv, cwd) => execFileSync(argv[0], argv.slice(1), { cwd, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 })) {
  if (lane !== "measure" && lane !== "kill") return new Set();
  return testTargetsOf(JSON.parse(run(["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], root)));
}

/** The tests of the schema lane: the module `nightly::schema` of the kit. */
export const SCHEMA_TESTS = "test(/^nightly::schema::/)";
/** The variable that names the file into which the schema lane writes its cases. */
export const CASES_VAR = "HIVE_SCHEMA_CASES";

/** The variable that names the scale of the simulated week of the soak. */
export const SCALE_VAR = "HIVE_SOAK_SCALE";
/** The variable that names the seconds of a load test. */
export const SECONDS_VAR = "HIVE_LOAD_SECONDS";
/** The seconds of a load test at night: a minute, where a change runs ten. */
export const LOAD_SECONDS = 60;
/** The tries of the budgets in a night, of which the record takes the median. */
export const TRIES = 5;
/** Where the lanes write what they found. */
export const OUT = "nightly-out";

/**
 * The runs of a lane, in their order, each with the ticket that it reports to.
 * @param {string} lane
 * A run of nextest gives a report; a `step` is a command that gives none and is named by its
 * step, and the step that holds `judged` writes the judgement of the schema lane there.
 * @param {string} lane
 * @param {{ scale?: number, tries?: number, temp?: string, targets?: Set<string>, target?: string }} [how] `targets` names the test targets of the workspace, `target` the folder of the build, and `temp` the temporary folder of the soak on Windows, or nothing for that of the system
 * @returns {{ ticket: string, argv: string[], env: Record<string, string>, step?: string, judged?: string }[]}
 */
export function commandsOf(lane, { scale = NIGHT_SCALE, tries = TRIES, temp = "", targets = new Set(), target = "target" } = {}) {
  const run = ["cargo", "nextest", "run", "--workspace", "--locked", "--profile", "nightly", "--no-fail-fast"];
  const release = [...run, "--cargo-profile", "release", "--run-ignored", "all", "--test-threads", "1"];
  switch (lane) {
    case "measure":
      return [
        ...Array.from({ length: tries }, () => ({ ticket: "budgets", argv: [...release, "-E", filterOf("load", targets)], env: { [SECONDS_VAR]: String(LOAD_SECONDS) } })),
        { ticket: "soak", argv: [...release, "-E", filterOf("soak", targets)], env: { [SCALE_VAR]: String(scale), ...(temp ? { TMP: temp, TEMP: temp } : {}) } },
      ];
    case "tests":
      return [{ ticket: "tests", argv: run, env: {} }];
    case "kill":
      return [{ ticket: "kill", argv: [...run, "--run-ignored", "only", "-E", filterOf("kill", targets)], env: {} }];
    case "schema": {
      const cases = path.join(target, "schema-cases.jsonl");
      const judged = path.join(target, "schema-judged.json");
      return [
        { ticket: "schema", argv: ["cargo", "nextest", "run", "-p", "hive-testkit", "--lib", "--locked", "--profile", "nightly", "--no-fail-fast", "--run-ignored", "all", "-E", SCHEMA_TESTS], env: { [CASES_VAR]: cases } },
        { ticket: "schema", argv: ["npm", "ci", "--prefix", "tools/nightly/schema", "--ignore-scripts", "--no-audit", "--no-fund"], env: {}, step: "the install of the judge" },
        { ticket: "schema", argv: [process.execPath, "tools/nightly/schema/judge.mjs", cases, "--out", judged], env: {}, step: "the judge", judged },
      ];
    }
    default:
      throw new Error(`${lane} is no lane of this script. There are: measure, tests, kill, schema.`);
  }
}

/** @param {string} text */
const unescaped = (text) =>
  text
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, (_, data) => data.replace(/&/g, "&amp;").replace(/</g, "&lt;"))
    .replace(/&(lt|gt|quot|apos|#\d+|#x[0-9a-f]+);/gi, (_, name) =>
      ({ lt: "<", gt: ">", quot: '"', apos: "'" })[name.toLowerCase()] ?? String.fromCodePoint(name[1].toLowerCase() === "x" ? parseInt(name.slice(2), 16) : Number(name.slice(1))),
    )
    .replace(/&amp;/g, "&");

/**
 * The value of an attribute of a tag, or null.
 * @param {string} attributes
 * @param {string} name
 */
const attributeOf = (attributes, name) => {
  const found = new RegExp(`\\s${name}="([^"]*)"`).exec(attributes);
  return found ? unescaped(found[1]) : null;
};

/**
 * The tests of a report of nextest in the form of JUnit. A test is named as nextest names it: its
 * binary, a space and its path. A test that failed every try is `failed`, one that failed and then
 * passed is `flaky`. `out` is what the test printed, where the report kept it.
 * @param {string} xml
 * @returns {{ test: string, outcome: "passed" | "failed" | "flaky" | "skipped", seconds: number, out: string }[]}
 */
export function casesOf(xml) {
  if (!/<testsuites\b/.test(xml)) throw new Error("the report of nextest holds no <testsuites>");
  return [...xml.matchAll(/<testcase\b([^>]*?)(?:\/>|>([\s\S]*?)<\/testcase>)/g)].map(([, attributes, body = ""]) => {
    const name = attributeOf(attributes, "name");
    const binary = attributeOf(attributes, "classname");
    if (name === null || binary === null) throw new Error(`a test of the report has no name or no classname: <testcase${attributes}>`);
    const outcome = /<(failure|error)\b/.test(body) ? "failed" : /<(flakyFailure|flakyError)\b/.test(body) ? "flaky" : /<skipped\b/.test(body) ? "skipped" : "passed";
    const out = [...body.matchAll(/<system-out>([\s\S]*?)<\/system-out>/g)].map((m) => unescaped(m[1])).join("");
    return { test: `${binary} ${name}`, outcome, seconds: Number(attributeOf(attributes, "time") ?? "0"), out };
  });
}

/**
 * The result of one ticket of a lane on a system, from its runs: each the code that nextest ended
 * with and the tests of its report, or null where it left none.
 * @param {{ lane: string, ticket: string, system: string, night: string, image?: string | null, cpu?: string | null }} of
 * @param {{ code: number | null, cases: ReturnType<typeof casesOf> | null, report: string | null, step?: string, failures?: string[] }[]} runs
 */
export function resultOf({ lane, ticket, system, night, image = null, cpu = null }, runs) {
  /** @type {Set<string>} */
  const failures = new Set();
  /** @type {Set<string>} */
  const flaky = new Set();
  for (const { code, cases, step, failures: named = [] } of runs) {
    for (const c of cases ?? []) {
      if (c.outcome === "failed") failures.add(`${system}: ${c.test}`);
      if (c.outcome === "flaky") flaky.add(c.test);
    }
    for (const f of named) failures.add(`${system}: ${f}`);
    const ended = code === null ? "a signal" : `code ${code}`;
    if (code !== 0 && step !== undefined && !named.length) failures.add(`${system}: ${step} ended with ${ended}`);
    else if (code !== 0 && step === undefined && !(cases ?? []).some((c) => c.outcome === "failed")) failures.add(`${system}: nextest ended with ${ended}, and its report names no test that failed`);
  }
  return { lane: ticket, of: lane, system, night, image, cpu, passed: failures.size === 0, failures: [...failures].sort(), flaky: [...flaky].sort(), reports: runs.map((r) => r.report).filter((r) => r !== null) };
}

/**
 * The failures of a judgement of the schema lane, as judge.mjs writes it: each fault that it lists,
 * by its source, its kind, the place and the way of its change and why, and a line that counts the
 * faults that it does not list.
 * @param {{ counts: { fault: number }, faults: { source: string, kind: string | null, path: string | null, change: string | null, why: string }[] }} judged
 */
export function faultsOf(judged) {
  const lines = judged.faults.map((f) => `schema ${f.source} ${f.kind ?? "of no kind"} ${f.path === null ? "as it came" : `${f.path || "/"} ${f.change}`}: ${f.why}`);
  if (judged.counts.fault > lines.length) lines.push(`schema: ${judged.counts.fault - lines.length} more faults, which the judge counts and does not list`);
  return lines;
}

/**
 * The model of the processor by the list that the system gives, or null where it names none.
 * @param {{ model: string }[]} cpus
 */
export function cpuOf(cpus) {
  const model = (cpus[0]?.model ?? "").replace(/\s+/g, " ").trim();
  return model === "" || model === "unknown" ? null : model;
}

/**
 * The image of a hosted runner, as its variables ImageOS and ImageVersion name it, or null.
 * @param {Record<string, string | undefined>} env
 */
export const imageOf = (env) => (env.ImageOS && env.ImageVersion ? `${env.ImageOS}-${env.ImageVersion}` : null);

/** A system as the matrix names it. */
const SYSTEM = /^[a-z0-9_]+(-[a-z0-9_]+)+$/;

/**
 * Runs the lane ledger: the check of the page of the coverage ledger, which writes nothing to the
 * checkout, and writes its result to nightly-out/ledger-<system>.json. Each line that the check
 * printed as an error is a failure, named by its system: the page that differs, a thing with neither
 * a test nor a written reason, a line `Ledger:` that names no thing, a source that does not read.
 * @param {{ system: string, night: string, image?: string | null, root: string }} how
 * @param {(argv: string[], io: { root: string, error: (line: string) => void, log: (line: string) => void }) => Promise<number>} [check] the command of the ledger, which a test replaces
 * @param {{ log: (line: string) => void, error: (line: string) => void }} [say] where the lane prints the totals and the failures of the check, the log of its job
 * @returns {Promise<boolean>} whether the page is what the generator writes and nothing is missing
 */
export async function runLedger(how, check = (argv, io) => ledgerMain(argv, io), say = console) {
  if (!SYSTEM.test(how.system)) throw new Error(`a system is named as the matrix names it, as linux-x86_64, not ${JSON.stringify(how.system)}`);
  /** @type {string[]} */
  const errors = [];
  const code = await check(["check"], { root: how.root, error: (line) => errors.push(line), log: (line) => say.log(line) });
  for (const line of errors) say.error(line);
  const failures = errors.map((line) => `${how.system}: ${line}`);
  if (code !== 0 && failures.length === 0) failures.push(`${how.system}: the check of the ledger ended with code ${code} and named no failure`);
  const result = { lane: "ledger", of: "ledger", system: how.system, night: how.night, image: how.image ?? null, passed: failures.length === 0, failures, flaky: [], reports: [] };
  const out = path.join(how.root, OUT);
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, `ledger-${how.system}.json`), `${JSON.stringify(result, null, 2)}\n`);
  return result.passed;
}

/**
 * Runs a lane and writes its results.
 * @param {string} lane
 * `cpu` is the processor of this machine unless a test gives one.
 * @param {{ system: string, night: string, image?: string | null, cpu?: string | null, scale?: number, tries?: number, temp?: string, targets?: Set<string>, root: string, target: string }} how
 * @param {(argv: string[], env: Record<string, string>) => number | null} [spawn] what runs a command, which a test replaces
 * @returns {boolean} whether every ticket of the lane passed
 */
export function runLane(lane, how, spawn = (argv, env) => spawnSync(argv[0], argv.slice(1), { cwd: how.root, env: { ...process.env, ...env }, stdio: "inherit" }).status) {
  if (!SYSTEM.test(how.system)) throw new Error(`a system is named as the matrix names it, as linux-x86_64, not ${JSON.stringify(how.system)}`);
  const out = path.join(how.root, OUT);
  fs.mkdirSync(out, { recursive: true });
  const junit = path.join(how.target, "nextest", "nightly", "junit.xml");
  const commands = commandsOf(lane, how);
  /** @type {Map<string, Parameters<typeof resultOf>[1]>} */
  const runs = new Map();
  for (const command of commands) {
    const ofTicket = runs.get(command.ticket) ?? [];
    runs.set(command.ticket, ofTicket);
    if (command.step !== undefined) {
      if (ofTicket.some((r) => r.code !== 0)) continue;
      if (command.judged) fs.rmSync(command.judged, { force: true });
      const code = spawn(command.argv, command.env);
      const judged = command.judged && code === 1 && fs.existsSync(command.judged) ? faultsOf(JSON.parse(fs.readFileSync(command.judged, "utf8"))) : [];
      ofTicket.push({ code, cases: null, report: null, step: command.step, failures: judged });
      continue;
    }
    const tries = commands.filter((c) => c.ticket === command.ticket && c.step === undefined).length;
    const report = `${command.ticket}-${how.system}${tries > 1 ? `-${ofTicket.length + 1}` : ""}.xml`;
    fs.rmSync(junit, { force: true });
    const code = spawn(command.argv, command.env);
    const kept = fs.existsSync(junit);
    if (kept) fs.copyFileSync(junit, path.join(out, report));
    ofTicket.push({ code, cases: kept ? casesOf(fs.readFileSync(junit, "utf8")) : null, report: kept ? report : null });
  }
  let passed = true;
  for (const [ticket, ofTicket] of runs) {
    const result = resultOf({ lane, ticket, system: how.system, night: how.night, image: how.image, cpu: how.cpu === undefined ? cpuOf(os.cpus()) : how.cpu }, ofTicket);
    fs.writeFileSync(path.join(out, `${ticket}-${how.system}.json`), `${JSON.stringify(result, null, 2)}\n`);
    passed &&= result.passed;
  }
  return passed;
}

if (isMain(import.meta.url)) {
  const [lane, ...rest] = process.argv.slice(2);
  const flags = flagsOf(rest, ["system", "night", "scale", "tries", "temp"]);
  const root = process.cwd();
  const target = process.env.CARGO_TARGET_DIR ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(root, "target");
  const number = (/** @type {string | undefined} */ value, /** @type {number} */ otherwise) => (value === undefined ? otherwise : Number.parseInt(value, 10));
  const image = imageOf(process.env);
  const passed =
    lane === "ledger"
      ? await runLedger({ system: flags.system ?? "", night: flags.night ?? "", image, root })
      : runLane(lane ?? "", { system: flags.system ?? "", night: flags.night ?? "", image, scale: number(flags.scale, NIGHT_SCALE), tries: number(flags.tries, TRIES), temp: flags.temp, targets: targetsOf(lane ?? "", root), root, target });
  process.exitCode = passed ? 0 : 1;
}
