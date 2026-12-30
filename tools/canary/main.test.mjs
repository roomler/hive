// Tests of the commands of the canary. Run: node --test tools/canary/*.test.mjs
// No network: the registry answers from a file of fixtures/, and the checkout is a folder of the test.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import net from "node:net";
import { SETTLE, costWait, plan, outputs, main, npmInstall, npmScript, systemOf, filesUnder, attemptOf, costTable, daemonOn, saidIn, searchedSaid, annotation, nothingMeasured, wordsOf, SCHEDULES, RUNNERS } from "./main.mjs";
import { NIGHT_CAP, REFUSALS, SESSION_CAP, MARGIN, capOfEach } from "./session.mjs";
import { TESTED_FILE } from "./release.mjs";
import { benchAt, benchIn, data, FOLDERS, KEY_VARIABLE, holdsValue } from "./bench.mjs";
import { shellWord } from "./record.mjs";
import { COMPARISON, federationOf } from "./smoke.mjs";
import { SAID } from "./report.mjs";
import { killIfRunning } from "./fixtures/kill.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

test("a night plans its systems from its cron, a run by hand from the person's choice, and each session's cap from the night's", () => {
  const three = capOfEach(NIGHT_CAP, 3);
  assert.equal(three, 283_333);
  assert.deepEqual(plan({ event: "schedule", schedule: "41 3 * * 1-6", systems: "" }), { systems: ["linux"], cap: SESSION_CAP });
  assert.deepEqual(plan({ event: "schedule", schedule: "41 3 * * 0", systems: "" }), { systems: ["linux", "windows", "macos"], cap: three });
  assert.deepEqual(plan({ event: "workflow_dispatch", schedule: "", systems: "linux" }), { systems: ["linux"], cap: SESSION_CAP });
  assert.deepEqual(plan({ event: "workflow_dispatch", schedule: "", systems: "all" }), { systems: ["linux", "windows", "macos"], cap: three });
  for (const [cron, systems] of Object.entries(SCHEDULES)) assert.ok((plan({ event: "schedule", schedule: cron, systems: "" }).cap + MARGIN) * systems.length <= NIGHT_CAP, cron);
  assert.throws(() => plan({ event: "schedule", schedule: "0 0 * * *", systems: "" }), /no schedule "0 0 \* \* \*"/);
  assert.throws(() => plan({ event: "workflow_dispatch", schedule: "", systems: "windows" }), /linux or all/);
  for (const event of ["push", "pull_request", "merge_group", "workflow_run", ""]) assert.throws(() => plan({ event, schedule: "41 3 * * 0", systems: "all" }), /on its schedules and by hand/);
});

test("the outputs of the plan name the release, where it stands, a runner for each system, and the cap", () => {
  const lines = outputs({ version: "2.1.348", published: null }, "new", { systems: ["linux", "windows", "macos"], cap: 300_000 });
  assert.equal(lines, `release=2.1.348\nstanding=new\nmatrix=${JSON.stringify([{ system: "linux", runner: RUNNERS.linux }, { system: "windows", runner: RUNNERS.windows }, { system: "macos", runner: RUNNERS.macos }])}\ncap=300000\n`);
  const workflow = fs.readFileSync(path.join(here, "..", "..", ".github", "workflows", "canary.yml"), "utf8");
  for (const name of ["release", "standing", "matrix", "cap"]) assert.match(workflow, new RegExp(`steps\\.plan\\.outputs\\.${name}\\b`), `canary.yml reads the output ${name}`);
});

test("the plan reads the newest release from a recorded answer of the registry and where it stands against the tested file", async (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "canary-plan-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const tested = path.join(root, ...TESTED_FILE.split("/"));
  fs.mkdirSync(path.dirname(tested), { recursive: true });
  fs.writeFileSync(tested, "2.1.346 fixtures\n2.1.347 fixtures\n");
  const output = path.join(root, "output.txt");
  /** @type {string[]} */
  const asked = [];
  const answer = fs.readFileSync(path.join(here, "fixtures", "registry.json"), "utf8");
  const stand = /** @type {typeof fetch} */ (/** @type {unknown} */ (async (/** @type {string} */ url) => {
    asked.push(url);
    return { ok: true, status: 200, json: async () => JSON.parse(answer) };
  }));
  const code = await main(["plan"], { EVENT: "schedule", SCHEDULE: "41 3 * * 0", GITHUB_OUTPUT: output }, { fetch: stand, root });
  assert.equal(code, 0);
  assert.deepEqual(asked, ["https://registry.npmjs.org/@anthropic-ai%2fclaude-code"]);
  assert.match(fs.readFileSync(output, "utf8"), /^release=2\.1\.348\nstanding=new\nmatrix=\[.*"windows-2025".*\]\ncap=283333\n$/);
  fs.writeFileSync(tested, "2.1.347 fixtures\n2.1.348 fixtures\n");
  fs.rmSync(output);
  assert.equal(await main(["plan"], { EVENT: "workflow_dispatch", SYSTEMS: "linux", GITHUB_OUTPUT: output }, { fetch: stand, root }), 0);
  assert.match(fs.readFileSync(output, "utf8"), /^release=2\.1\.348\nstanding=tested\n/);
  fs.rmSync(tested);
  assert.equal(await main(["plan"], { EVENT: "schedule", SCHEDULE: "41 3 * * 0" }, { fetch: stand, root }), 1, "a checkout without the tested file plans nothing");
});

test("the release is installed into the bench by its platform package at its exact version, and no script of a package runs", () => {
  const harness = path.resolve("/runner/temp/canary/harness");
  const command = npmInstall({ node: "/opt/node/bin/node", platform: "linux", arch: "x64", harness, release: "2.1.348" });
  assert.equal(command.program, "/opt/node/bin/node");
  assert.deepEqual(command.args, ["/opt/node/lib/node_modules/npm/bin/npm-cli.js", "install", "--prefix", harness, "--ignore-scripts", "--no-save", "--no-package-lock", "--no-audit", "--no-fund", "@anthropic-ai/claude-code-linux-x64@2.1.348"]);
  assert.ok(!command.args.some((arg) => /^@anthropic-ai\/claude-code(@|$)/.test(arg)), "the main package, whose script installs the program, is not asked for");
  assert.equal(npmScript("C:\\node\\node.exe", "win32"), "C:\\node\\node_modules\\npm\\bin\\npm-cli.js");
  assert.equal(npmInstall({ node: "C:\\node\\node.exe", platform: "win32", arch: "x64", harness, release: "2.1.348" }).args.at(-1), "@anthropic-ai/claude-code-win32-x64@2.1.348");
  for (const release of ["latest", "^2.1.348", "2.1.348 x", ""]) assert.throws(() => npmInstall({ node: "node", platform: "linux", arch: "x64", harness, release }), /three numbers/);
  assert.throws(() => npmInstall({ node: "node", platform: "linux", arch: "ia32", harness, release: "2.1.348" }), /no linux on ia32/);
});

test("the files of a package are listed from its folder, and the systems of the canary are named", (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-files-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  fs.mkdirSync(path.join(folder, "bin"));
  fs.writeFileSync(path.join(folder, "package.json"), "{}");
  fs.writeFileSync(path.join(folder, "bin", "claude"), "");
  assert.deepEqual(filesUnder(folder), ["bin/claude", "package.json"]);
  assert.deepEqual(["linux", "darwin", "win32"].map(systemOf), ["linux", "macos", "windows"]);
  assert.throws(() => systemOf("aix"), /no aix/);
});

test("a command that the canary does not know ends with its usage", async () => {
  const written = [];
  const write = process.stderr.write;
  process.stderr.write = /** @type {any} */ ((/** @type {string} */ text) => written.push(text) > 0);
  try {
    assert.equal(await main(["nothing"], {}), 2);
    assert.equal(await main(["install"], {}), 1);
  } finally {
    process.stderr.write = write;
  }
  assert.match(written.join(""), /^usage: node tools\/canary\/main\.mjs plan/);
  assert.match(written.join(""), /canary install: install takes one folder/);
});

/**
 * A source with the text of its strings, templates, comments and regular expressions put out by
 * spaces, each line where it was, so that what is left is its code: a word that a string or a
 * comment holds is no code. A regular expression is told from a division by what stands before it.
 * @param {string} source
 * @returns {string}
 */
function codeOf(source) {
  const blank = (/** @type {string} */ text) => text.replace(/[^\n]/g, " ");
  let out = "";
  let at = 0;
  let depth = 0;
  /** The depth of the braces at which each open substitution of a template began. */
  const substitutions = [];
  let last = "";
  while (at < source.length) {
    const [one, two] = [source[at], source[at + 1]];
    if (one === "/" && (two === "/" || two === "*")) {
      const end = two === "/" ? source.indexOf("\n", at) : source.indexOf("*/", at + 2) + 2;
      const stop = end < at + 2 ? source.length : end;
      out += blank(source.slice(at, stop));
      at = stop;
    } else if (one === '"' || one === "'") {
      let end = at + 1;
      while (end < source.length && source[end] !== one && source[end] !== "\n") end += source[end] === "\\" ? 2 : 1;
      out += `${one}${blank(source.slice(at + 1, end))}${one}`;
      [at, last] = [end + 1, one];
    } else if (one === "`" || (one === "}" && substitutions.at(-1) === depth)) {
      // A template, or what is left of one after a substitution.
      if (one === "}") substitutions.pop();
      let end = at + 1;
      while (end < source.length && source[end] !== "`" && !(source[end] === "$" && source[end + 1] === "{")) end += source[end] === "\\" ? 2 : 1;
      const closed = source[end] === "`";
      out += `${one}${blank(source.slice(at + 1, end))}${closed ? "`" : "${"}`;
      if (!closed) substitutions.push(depth);
      [at, last] = [end + (closed ? 1 : 2), "`"];
    } else if (one === "/" && (last === "" || /[(,=:[!&|?{};+\-*%<>~^]/.test(last) || /\b(return|typeof|case|of|in|void|throw|new)$/.test(out.trimEnd()))) {
      let end = at + 1;
      let inClass = false;
      while (end < source.length && source[end] !== "\n" && (source[end] !== "/" || inClass)) {
        if (source[end] === "\\") end += 1;
        else if (source[end] === "[") inClass = true;
        else if (source[end] === "]") inClass = false;
        end += 1;
      }
      out += `/${blank(source.slice(at + 1, end))}/`;
      [at, last] = [end + 1, "/"];
    } else {
      if (one === "{") depth += 1;
      if (one === "}") depth -= 1;
      out += one;
      if (!/\s/.test(one)) last = one;
      at += 1;
    }
  }
  return out;
}

/**
 * The functions of `node:child_process` that start a process, each with the place of its options
 * among its arguments.
 */
const STARTERS = { execFileSync: 2, spawnSync: 2, execSync: 1, execFile: 2, exec: 1, spawn: 2, fork: 2 };

/**
 * The arguments of a call, as code and as the source wrote them, each cut at a comma outside every
 * bracket, and trimmed.
 * @param {{ code: string, text: string }} call
 * @returns {{ code: string, text: string }[]}
 */
function argumentsOf(call) {
  /** @type {{ code: string, text: string }[]} */
  const found = [];
  let depth = 0;
  let from = 0;
  for (let at = 0; at <= call.code.length; at++) {
    const one = call.code[at];
    if (at === call.code.length || (one === "," && depth === 0)) {
      const [code, text] = [call.code.slice(from, at), call.text.slice(from, at)];
      const lead = code.length - code.trimStart().length;
      if (code.trim() !== "") found.push({ code: code.trim(), text: text.slice(lead, lead + code.trim().length) });
      from = at + 1;
    } else if ("([{".includes(one)) depth += 1;
    else if (")]}".includes(one)) depth -= 1;
  }
  return found;
}

/**
 * Each call in a source of a function of `node:child_process` that starts a process, by its name,
 * with its arguments: as code ([`codeOf`]), and as the source wrote them. A call is read from its
 * opening bracket to the one that closes it, over as many lines as it takes.
 * @param {string} source
 * @returns {{ name: keyof typeof STARTERS, code: string, text: string }[]}
 */
function startsIn(source) {
  const code = codeOf(source);
  return [...code.matchAll(/(?<![\w$])(execFileSync|spawnSync|execSync|execFile|exec|spawn|fork)\s*\(/g)].map((found) => {
    const from = /** @type {number} */ (found.index) + found[0].length;
    let depth = 1;
    let end = from;
    for (; end < code.length && depth > 0; end++) {
      if ("([{".includes(code[end])) depth += 1;
      else if (")]}".includes(code[end])) depth -= 1;
    }
    return { name: /** @type {keyof typeof STARTERS} */ (found[1]), code: code.slice(from, end - 1), text: source.slice(from, end - 1) };
  });
}

/**
 * Each import of a source whose module is named by a string, read from the code ([`codeOf`]) with
 * its name read from the source: what it takes (`null` for a call of `import` or `require`), and
 * the module. An `export ... from` is an import too. A call of `import` or `require` whose module is
 * not a string is given with the module `null`.
 * @param {string} source
 * @returns {{ clause: string | null, module: string | null }[]}
 */
function importsIn(source) {
  const code = codeOf(source);
  const named = (/** @type {number} */ quote) => source.slice(quote + 1, source.indexOf(source[quote], quote + 1));
  return [
    ...[...code.matchAll(/\b(?:import|export)\s*([^;"'`]*?)\s*\bfrom\s*(["'])/g)].map((found) => ({ clause: found[1].trim(), module: named(/** @type {number} */ (found.index) + found[0].length - 1) })),
    ...[...code.matchAll(/\bimport\s*(["'])/g)].map((found) => ({ clause: "", module: named(/** @type {number} */ (found.index) + found[0].length - 1) })),
    ...[...code.matchAll(/(?<![\w$.])(?:import|require)\s*\(\s*(["'`]?)/g)].map((found) => ({ clause: null, module: found[1] === "" ? null : named(/** @type {number} */ (found.index) + found[0].length - 1) })),
  ];
}

/** A `timeout` among the options of a call, as code. */
const TIMEOUT = /\btimeout\b\s*[:,}]/;

/**
 * What the rule of the kill signal refuses in a source of the canary:
 * - a call that starts a process with a `timeout`, which ends it at that bound by `killSignal`, and
 *   whose options name no `killSignal: "SIGKILL"` as code: Node's default is SIGTERM, which a
 *   program may ignore and so outlive its bound, and a signal in a comment or a string is no code;
 * - a call whose options are not an object written in its brackets, or are one that spreads
 *   another: options passed by a name may hold a `timeout` that the rule does not see. A call of a
 *   function that takes its arguments before its options, given two of them, the second no array,
 *   is refused too, since its second may be its options;
 * - an import of `node:child_process` but by the names of its functions, so that a call of one of
 *   them under another name, or through a namespace, is no call that the rule does not see; and a
 *   function of it named but not called, as a name given to another.
 * The rule guards the forms in which the canary's code writes its calls, and a review holds the
 * rest: a call through a name that a value of another module gives, or a call written in the text
 * of a script that a test writes and runs.
 * @param {string} source
 * @returns {string[]}
 */
function unkilled(source) {
  /** @type {string[]} */
  const refused = [];
  for (const call of startsIn(source)) {
    const said = `${call.name}(${call.text.trim().slice(0, 60)}`;
    const given = argumentsOf(call);
    const place = STARTERS[call.name];
    const options = given[place] ?? (place === 2 && given.length === 2 && !given[1].code.startsWith("[") ? given[1] : undefined);
    if (options !== undefined && (!options.code.startsWith("{") || spreads(options.code))) {
      refused.push(`its options are passed by a name: ${said}`);
      continue;
    }
    if (!TIMEOUT.test(call.code)) continue;
    const signal = options === undefined ? -1 : fieldOf(options.code, "killSignal");
    if (signal < 0 || !/^killSignal\s*:\s*(["'])SIGKILL\1/.test(/** @type {{ text: string }} */ (options).text.slice(signal))) refused.push(`it is bounded and not ended by SIGKILL: ${said}`);
  }
  for (const { clause, module } of importsIn(source)) {
    if (module === null || !/^(node:)?child_process$/.test(module)) continue;
    if (clause === null || !/^\{[\w$\s,]*\}$/.test(clause) || /\bas\b/.test(clause)) refused.push(`it imports node:child_process but by the names of its functions: ${clause ?? "a call"}`);
  }
  const code = codeOf(source).replace(/\bimport\s*\{[^}]*\}\s*from\s*["']\s*["']/g, "");
  for (const found of code.matchAll(/(?<![\w$.])(execFileSync|spawnSync|execSync|execFile|exec|spawn|fork)\b(?!\s*[(:])/g)) refused.push(`it names ${found[1]} and does not call it`);
  return refused;
}

/**
 * Whether an object, as code, spreads another among its own fields.
 * @param {string} object
 */
const spreads = (object) => atTop(object, /\.\.\./y) >= 0;

/**
 * Where an object, as code, names a field of its own by a name followed by a value, or -1.
 * @param {string} object
 * @param {string} name
 */
const fieldOf = (object, name) => atTop(object, new RegExp(`(?<![\\w$])${name}\\s*:`, "y"));

/**
 * Where a pattern of the sticky kind first fits an object, as code, among its own fields and not
 * inside one of them, or -1.
 * @param {string} object
 * @param {RegExp} pattern
 */
function atTop(object, pattern) {
  let depth = 0;
  for (let at = 0; at < object.length; at++) {
    if ("([{".includes(object[at])) depth += 1;
    else if (")]}".includes(object[at])) depth -= 1;
    else if (depth === 1) {
      pattern.lastIndex = at;
      if (pattern.test(object)) return at;
    }
  }
  return -1;
}

/** The calls of `gh` that wait on a bound of their own, one in each module that may hold one. */
const GH_BOUNDS = { "report.mjs": 1, "smoke.mjs": 1 };

/** The line of `record.mjs` that starts the recorder's own program, the one line of it that takes the real clock. */
const RECORDER_PROGRAM = /^if \(isMain\(import\.meta\.url\)\) process\.exitCode = await recorder\(process\.argv\.slice\(2\), \{ .*\bclock: \(await import\("\.\/clock\.mjs"\)\)\.CLOCK \}\);$/;

/**
 * What the rule of the one clock refuses in a module of the canary other than `main.mjs` and
 * `clock.mjs`:
 * - a reading of the real clock or a wait on a timer, as code: `Date.now`, called or not, `Date()`
 *   and a `new Date` with no argument, `performance.now`, `process.hrtime`, `process.uptime`,
 *   `setTimeout`, `setInterval`, `setImmediate`, `scheduler` and `AbortSignal.timeout`;
 * - an import of `timers` or of `timers/promises`, of `main.mjs` of the canary, which waits on
 *   timers, and an import whose module is not written as a string, with each name read from the
 *   source;
 * - a `timeout` of a call, which waits on a timer, but in the one call of `gh` of the modules that
 *   run it ([`GH_BOUNDS`]);
 * - a line that names `CLOCK` or `clock.mjs`, but in `record.mjs` the line that starts its program.
 * The rule guards the forms in which the canary's code reads time, and a review holds the rest: a
 * field of `Date` or of `process` read by a computed name, or a clock that a module of another
 * folder gives.
 * @param {string} file
 * @param {string} source
 * @returns {string[]}
 */
function unclocked(file, source) {
  const code = codeOf(source);
  /** @type {string[]} */
  const refused = [];
  const read = /\bDate\.now\b|(?<!\bnew\s+)\bDate\s*\(|\bnew\s+Date\b(?!\s*\(\s*[^\s)])|\bperformance\.now\b|\bprocess\.(hrtime|uptime)\b|\b(setTimeout|setInterval|setImmediate|scheduler)\b|\bAbortSignal\.timeout\b/.exec(code);
  if (read) refused.push(`it reads the real clock or waits on a timer: ${read[0]}`);
  for (const { module } of importsIn(source)) {
    if (module === null) refused.push("it imports a module whose name is not written");
    else if (/^(node:)?timers(\/|$)/.test(module) || (module.startsWith(".") && path.resolve(here, path.dirname(file), module) === path.join(here, "main.mjs"))) refused.push(`it imports ${module}, which waits on timers`);
  }
  const count = (/** @type {string} */ text) => (text.match(new RegExp(TIMEOUT, "g")) ?? []).length;
  const bounds = count(code);
  const ofGh = startsIn(source).filter((call) => call.name === "execFileSync").reduce((sum, call) => sum + count(call.code), 0);
  const allowed = /** @type {Record<string, number>} */ (GH_BOUNDS)[file] ?? 0;
  if (bounds !== ofGh || ofGh > allowed) refused.push(`it holds ${bounds} timeouts, of which ${ofGh} on its call of gh, where it may hold ${allowed} there and none elsewhere`);
  for (const line of source.split(/\r?\n/)) {
    if (/\bCLOCK\b|clock\.mjs/.test(line) && !(file === "record.mjs" && RECORDER_PROGRAM.test(line))) refused.push(`it names the real clock: ${line.trim().slice(0, 80)}`);
  }
  return refused;
}

/** Every module of the canary, by its path from the folder of the canary: its tests and the stand-ins of fixtures/ too. */
const everyModule = () => /** @type {string[]} */ (fs.readdirSync(here, { recursive: true })).filter((name) => name.endsWith(".mjs")).map((name) => name.split(path.sep).join("/")).sort();

// The rule guards the forms in which the canary reads time, and a review holds the rest ([`unclocked`]).
test("only main.mjs and clock.mjs read the real clock and wait on a timer, and only main.mjs and the program of the recorder take the real clock: every other module of the canary takes its time as a value", async () => {
  assert.deepEqual(Object.keys(await import("./clock.mjs")), ["CLOCK"], "clock.mjs holds the clock alone");
  const modules = fs.readdirSync(here).filter((name) => name.endsWith(".mjs") && !name.endsWith(".test.mjs") && name !== "main.mjs" && name !== "clock.mjs");
  for (const file of modules) assert.deepEqual(unclocked(file, fs.readFileSync(path.join(here, file), "utf8")), [], file);
  assert.equal(fs.readFileSync(path.join(here, "record.mjs"), "utf8").split(/\r?\n/).filter((line) => RECORDER_PROGRAM.test(line)).length, 1, "record.mjs starts its program with the real clock, on one line");
  // What the rule refuses: the probe of the narrow check, a wait on a timer through a call, and a
  // clock of record.mjs beside the line of its program.
  const session = fs.readFileSync(path.join(here, "session.mjs"), "utf8");
  const probe = 'import { CLOCK } from "./clock.mjs"; export const startedAt = CLOCK.now();';
  assert.deepEqual(unclocked("session.mjs", `${session}\n${probe}\n`), [`it names the real clock: ${probe}`], "the probe of the narrow check");
  assert.notDeepEqual(unclocked("session.mjs", `${session}\nexport const listed = () => execFileSync("gh", ["--version"], {\n  timeout: 5_000,\n  killSignal: "SIGKILL",\n});\n`), [], "a call of gh with a timeout, in a module that runs none");
  assert.notDeepEqual(unclocked("report.mjs", `${fs.readFileSync(path.join(here, "report.mjs"), "utf8")}\nexport const second = () => spawnSync("git", [], { timeout: 5_000, killSignal: "SIGKILL" });\n`), [], "a second timeout beside the call of gh");
  assert.notDeepEqual(unclocked("record.mjs", `${fs.readFileSync(path.join(here, "record.mjs"), "utf8")}\nconst fallback = CLOCK;\n`), [], "the real clock of record.mjs beside the line of its program");
  assert.deepEqual(unclocked("session.mjs", `${session}\n// No timeout: a word, and "setTimeout(" in a string, are no code.\nconst word = "timeout: 5, Date.now()";\n`), [], "a word of a comment or a string is no code");
  // Each way past the rule that a review found, and its kin, added alone to session.mjs.
  const refusals = (/** @type {string} */ probe) => unclocked("session.mjs", `${session}\n${probe}\n`);
  for (const probe of [
    'import { within } from "./main.mjs";',
    'export { within } from "./main.mjs";',
    'const main = await import("./main.mjs");',
    'export const clock = { now: Date.now };',
    'import { scheduler } from "node:timers/promises";',
    'import { setTimeout as later } from "node:timers";',
    "const wait = (/** @type {any} */ timers) => timers.scheduler.wait(5);",
    "export const up = () => process.uptime();",
    "export const said = () => Date();",
    "export const now = () => new Date;",
    "export const now = () => new Date().getTime();",
    'const named = [".", "main.mjs"].join("/"); const main = await import(named);',
  ]) assert.notDeepEqual(refusals(probe), [], probe);
  assert.deepEqual(refusals("export const dayOf = (/** @type {number} */ ms) => new Date(ms).toISOString() + String(Date.parse(\"2030-01-07\"));"), [], "a time given as a value is no reading of the clock");
});

// The rule guards the forms in which the canary starts a process, and a review holds the rest ([`unkilled`]).
test("every command that the canary starts with a bound is ended at the bound by SIGKILL, which no program can ignore", () => {
  const modules = everyModule();
  assert.ok(modules.includes("report.mjs") && modules.includes("main.test.mjs") && modules.includes("fixtures/stand-in/pty.mjs"), "the modules, the tests and the stand-ins");
  for (const file of modules) assert.deepEqual(unkilled(fs.readFileSync(path.join(here, ...file.split("/")), "utf8")), [], file);
  const bounded = modules.flatMap((file) => startsIn(fs.readFileSync(path.join(here, ...file.split("/")), "utf8")).filter((call) => TIMEOUT.test(call.code)).map(() => file));
  for (const file of ["main.mjs", "report.mjs", "smoke.mjs"]) assert.ok(bounded.includes(file), `${file} starts a command with a bound`);
  // What the rule refuses: a bound with Node's default signal, over lines too, and a signal that a program may ignore.
  assert.equal(unkilled('const a = spawnSync("x", [], {\n  timeout: 5_000,\n});\n').length, 1);
  assert.equal(unkilled('const b = execFileSync("gh", args, { encoding: "utf8", timeout: FORGE_LIMIT_MS, maxBuffer: 1 << 26 });\n').length, 1);
  assert.equal(unkilled('const c = spawnSync("x", [`a ${["b`c"].join(")")}`], { timeout: 5_000, killSignal: "SIGTERM" });\n').length, 1, "past a template that holds a bracket");
  assert.equal(unkilled('const d = spawnSync("x", [/\\)"/.source], { timeout: 5_000, killSignal: "SIGKILL" });\nconst e = spawnSync("y", []); // timeout: none\n').length, 0, "past a regular expression and a comment");
  // Each way past the rule that a review found, and its kin.
  for (const probe of [
    'const BOUNDED = { timeout: 5_000 };\nconst f = spawnSync("x", [], BOUNDED);\n',
    'const g = spawnSync("x", BOUNDED);\n',
    'const h = execSync("x", BOUNDED);\n',
    'const i = spawnSync("x", [], { ...BOUNDED, windowsHide: true });\n',
    'const j = spawnSync("x", [], bounded());\n',
    'import { execFileSync as run } from "node:child_process";\n',
    'import * as processes from "node:child_process";\n',
    'import processes from "child_process";\n',
    'import processes, { spawn } from "node:child_process";\n',
    'export { spawnSync } from "node:child_process";\n',
    'const processes = require("node:child_process");\n',
    'const { spawnSync: run } = await import("node:child_process");\n',
    'const run = spawnSync;\n',
    'const k = spawnSync("x", [], { timeout: 5_000, /* killSignal: "SIGKILL" */ windowsHide: true });\n',
    'const l = spawnSync("x", [], { timeout: 5_000, note: \'killSignal: "SIGKILL"\' });\n',
    'const m = spawnSync("x", [], { timeout: 5_000, env: { killSignal: "SIGKILL" } });\n',
  ]) assert.notDeepEqual(unkilled(probe), [], probe);
  assert.deepEqual(unkilled('import { spawn, spawnSync } from "node:child_process";\nconst n = spawnSync("x", args, {\n  timeout: 5_000,\n  // The end at the bound.\n  killSignal: "SIGKILL",\n});\nconst o = { spawn: null };\n'), [], "a call in the form that the canary writes, and a field of the name of a function");
});

const node = process.execPath;
/** A text as a pattern that matches it alone: every character that a pattern reads as more is escaped. */
const literally = (/** @type {string} */ text) => text.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&");

const standIn = (/** @type {string} */ name) => path.join(here, "fixtures", "stand-in", name);
/** An invented key of an API account. */
const KEY = "hive-canary-invented-key-0003-ghijklmnopqrstuv";
/** The lines of a file of JSON lines, or none where it is not there. */
const linesOf = (/** @type {string} */ file) => (fs.existsSync(file) ? fs.readFileSync(file, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)) : []);
/** Whether a process still runs. */
const alive = (/** @type {number} */ pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
/** Waits until every process of the list has ended, within a bound, and gives those that still run. */
async function endedAll(/** @type {number[]} */ pids, /** @type {number} */ bound = 60_000) {
  const until = Date.now() + bound;
  while (pids.some(alive) && Date.now() < until) await new Promise((done) => setTimeout(done, 100));
  return pids.filter(alive);
}
/** A port of 127.0.0.1 that nothing holds now. */
const freePort = () =>
  new Promise((/** @type {(port: number) => void} */ done) => {
    const server = net.createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = /** @type {import("node:net").AddressInfo} */ (server.address());
      server.close(() => done(port));
    });
  });

/**
 * The variables of the run that the canary reads to know a re-run of a night. A test that means
 * that path sets them itself; the environment of the tests holds none of the outer run, so that a
 * re-run of the job of the tests takes no path of a re-run.
 */
const RUN_VARIABLES = ["GITHUB_RUN_ATTEMPT"];

/** An environment without the variables of the run. */
const ofNoRun = (/** @type {NodeJS.ProcessEnv} */ env) => Object.fromEntries(Object.entries(env).filter(([name]) => !RUN_VARIABLES.includes(name.toUpperCase())));

/**
 * A bench as `install` leaves it, of stand-ins: the harness, Hive and the pseudo-terminal are the
 * programs of fixtures/stand-in/, and the profile holds the settings that setup writes, with the
 * export of telemetry to the daemon's port.
 * @param {import("node:test").TestContext} t
 * @param {string} mode the mode of the stand-in harness
 */
async function installed(t, mode) {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-main-"));
  t.after(() => fs.rmSync(temporary, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  // The test's own folder alone is looked at: a home above the temporary folder of Windows may hold
  // the harness's own files, which the canary refuses to sit below.
  const within = { exists: (/** @type {string} */ p) => !path.relative(temporary, p).startsWith("..") && fs.existsSync(p), real: (/** @type {string} */ p) => fs.realpathSync.native(p) };
  const bench = benchAt(path.join(temporary, "canary"), temporary, within);
  for (const name of FOLDERS) fs.mkdirSync(/** @type {Record<string, string>} */ (bench)[name], { recursive: true });
  for (const file of data()) {
    fs.mkdirSync(path.dirname(path.join(bench.workspace, file.path)), { recursive: true });
    fs.writeFileSync(path.join(bench.workspace, file.path), file.text);
  }
  const port = await freePort();
  const hive = [node, standIn("hive.mjs")].map(shellWord).join(" ");
  const handler = { type: "command", command: node, args: [standIn("hive.mjs"), "hook", "claude-code", "--home", bench.hive], timeout: 5 };
  const settings = {
    hooks: Object.fromEntries(["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "SubagentStop", "Stop", "StopFailure", "SessionEnd"].map((point) => [point, [{ hooks: [handler] }]])),
    statusLine: { type: "command", command: `${hive} statusline --profile k1 --home ${shellWord(bench.hive)}` },
    env: { CLAUDE_CODE_ENABLE_TELEMETRY: "1", OTEL_LOGS_EXPORTER: "otlp", OTEL_EXPORTER_OTLP_LOGS_PROTOCOL: "http/json", OTEL_EXPORTER_OTLP_LOGS_ENDPOINT: `http://127.0.0.1:${port}/telemetry/claude-code/v1/logs` },
    otelHeadersHelper: `${hive} telemetry headers --port ${port} --home ${shellWord(bench.hive)}`,
  };
  fs.writeFileSync(path.join(bench.profile, "settings.json"), JSON.stringify(settings, null, 2));
  const programs = { harness: { program: node, args: [standIn("harness.mjs")] }, hive: { program: node, args: [standIn("hive.mjs")] }, pty: { program: node, args: [standIn("pty.mjs")] } };
  fs.writeFileSync(path.join(bench.root, "bench.json"), JSON.stringify({ release: "2.1.348", system: systemOf(process.platform), ...programs }));
  const logs = { harness: path.join(temporary, "stand-in.jsonl"), hive: path.join(temporary, "hive.jsonl") };
  const cost = path.join(here, "fixtures", "cost");
  const env = { ...ofNoRun(process.env), [KEY_VARIABLE]: KEY, CAP: "300000" };
  // What the stand-ins read, which the canary gives every process of the bench beside its own.
  const given = { STAND_IN_MODE: mode, STAND_IN_LOG: logs.harness, STAND_IN_HIVE_LOG: logs.hive, STAND_IN_HIVE_PORT: String(port), STAND_IN_HIVE_COST: path.join(cost, "filed.json"), STAND_IN_HIVE_CHECK: path.join(cost, "check-unknown.txt"), STAND_IN_HIVE_CHECK_CODE: "1" };
  const io = { fetch: /** @type {typeof fetch} */ (async () => assert.fail("no step of a session asks the network")), root: here, given };
  return { bench, env, logs, io, temporary };
}

/** Every file under a folder, by its path. */
const everyFile = (/** @type {string} */ folder) => (fs.existsSync(folder) ? fs.readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name)) : []);

test("the step of a session runs it under the guard beside Hive's daemon, records it whole, and leaves its findings in out/", async (t) => {
  const { bench, env, logs, io } = await installed(t, "script");
  const runner = { GITHUB_ENV: path.join(bench.root, "set_env"), GITHUB_PATH: path.join(bench.root, "add_path"), GITHUB_STEP_SUMMARY: path.join(bench.root, "summary"), GITHUB_OUTPUT: path.join(bench.root, "output"), RUNNER_TEMP: path.dirname(bench.root), ACTIONS_RUNTIME_TOKEN: "an-invented-token", CI: "true" };
  assert.equal(await main(["session", bench.root], { ...env, ...runner }, io), 0);
  const out = JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8"));
  assert.deepEqual(out.ending, { ended: "script", step: "end", awaited: null, code: 0 });
  assert.deepEqual([out.release, out.system], ["2.1.348", systemOf(process.platform)]);
  assert.match(out.day, /^\d{4}-\d{2}-\d{2}$/);
  assert.ok(out.endDay >= out.day && /^\d{4}-\d{2}-\d{2}$/.test(out.endDay), "the day on which the session ended, which the smoke reads");
  assert.equal(typeof out.statusLine, "number");
  assert.deepEqual(out.check, { passed: false, unknown: [{ shape: "system/a_new_note", count: 5 }, { shape: "a-kind-whose-name-is-longer-than-its-column", count: 2 }, { shape: "no line", count: 1 }] }, "Hive's check of the transcripts, as hive import check printed it");
  assert.deepEqual(out.cost, { money: 41_250, unpriced: false, elsewhere: 0, requests: 7 }, "the cost that Hive filed, once it settled");
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(bench.out, "cost.json"), "utf8")), { money: 41_250, input: 2150, output: 1840, cacheRead: 61_200, cacheWrite: 10_000, requests: 7 }, "and its totals for the smoke, with the requests that tell whether the session made one");
  assert.deepEqual(out.calls.failed, [], "every command of Hive's under the recorder ended with 0 and answered JSON or nothing");
  assert.ok(out.calls.ran >= 15, `${out.calls.ran} calls of Hive's commands`);
  assert.deepEqual(fs.readdirSync(bench.out).sort(), ["cost.json", SAID.commands, SAID.daemon, "session.json"].sort(), "out/ holds the findings of the session, and what Hive's processes printed");
  for (const [name, file] of [[SAID.commands, saidIn(bench).commands], [SAID.daemon, saidIn(bench).daemon]]) {
    assert.equal(path.dirname(file), bench.root, `Hive prints ${name} at the root of the bench, outside out/`);
    assert.ok(fs.readFileSync(path.join(bench.out, name)).equals(fs.readFileSync(file)), `out/${name} is the bytes that the search read`);
  }
  assert.equal(fs.existsSync(bench.recording), false, "the recording, once searched, is no longer where the recorder writes");
  const recording = fs.readdirSync(bench.searched).sort();
  assert.deepEqual(recording, ["hooks.jsonl", "recording.json", "status-line.jsonl", "telemetry.jsonl", "transcript.jsonl"]);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(bench.searched, "recording.json"), "utf8")).surfaces, ["hook_command", "status_line", "transcript", "telemetry"]);
  assert.ok(linesOf(path.join(bench.searched, "transcript.jsonl")).length >= 6, "the transcript of the session is copied into the recording");
  const telemetry = linesOf(path.join(bench.searched, "telemetry.jsonl"));
  assert.equal(telemetry.length, 3, "each export request of the session is a line");
  assert.ok(telemetry.every((request) => Array.isArray(request.resourceLogs)));
  const hive = linesOf(logs.hive);
  const requests = hive.filter((line) => line.request === "POST /telemetry/claude-code/v1/logs");
  assert.equal(requests.length, 3, "and reaches Hive through the relay");
  assert.ok(requests.every((line) => line.carried), "with the token that the helper of setup gave");
  assert.ok(hive.some((line) => line.serves) && hive.some((line) => line.stopped), "Hive's daemon ran beside the session and stopped after it");
  const asked = hive.filter((line) => line.request === "GET /v1/cost");
  assert.ok(asked.length >= 3, "the guard asked Hive for its cost during the session, and the step after it");
  assert.ok(asked.every((line) => line.carried && line.query === `by=project&from=${out.day}`), "with the token, by project, from the day of the session");
  const imports = hive.filter((line) => line.words[0] === "import").map((line) => line.words.slice(0, 2).concat(line.words.slice(3)));
  assert.deepEqual(imports, [["import", "transcripts", "--no-wait"], ["import", "check"]], "the transcripts are imported and then checked");
  assert.ok(hive.filter((line) => line.words[0] === "import").every((line) => line.words[2] === path.join(bench.profile, "projects")), "both read the projects of the bench's profile");
  assert.ok(hive.findIndex((line) => line.words[0] === "import") < hive.findIndex((line) => line.stopped), "while the daemon runs");
  assert.equal(fs.existsSync(path.join(bench.hive, "api.json")), false);
  assert.ok(hive.every((line) => line.keyed === false), "no process of Hive got the key");
  const settings = JSON.parse(fs.readFileSync(path.join(bench.harness, "settings.json"), "utf8"));
  assert.match(settings.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT, /^http:\/\/127\.0\.0\.1:\d+\/telemetry\/claude-code\/v1\/logs$/);
  assert.notEqual(settings.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT, JSON.parse(fs.readFileSync(path.join(bench.profile, "settings.json"), "utf8")).env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT, "the harness sends its telemetry to the relay");
  const start = linesOf(logs.harness).find((line) => line.event === "start");
  assert.deepEqual(start.names, ["ANTHROPIC_API_KEY", "CLAUDE_CONFIG_DIR", "HIVE_HOME", "OTEL_LOGS_EXPORT_INTERVAL"], "the harness got the key, and nothing of the harness, of telemetry or of Hive from the runner");
  assert.deepEqual(start.all.filter((/** @type {string} */ name) => /^(GITHUB|RUNNER|ACTIONS)_|^CI$/i.test(name)), [], "nor a variable of the forge's runner, by which a process of the session could write a later step");
  for (const file of Object.values(runner).filter((value) => path.isAbsolute(value) && value.startsWith(bench.root))) assert.equal(fs.existsSync(file), false, `${path.basename(file)} was not written`);
  for (const file of everyFile(bench.root)) assert.ok(!holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.relative(bench.root, file)} holds no key`);
});

test("a session that did not run its script fails the step once its findings are in out/, and says what the screen showed in the program's own words alone", async (t) => {
  const { bench, env, io, temporary } = await installed(t, "unknown");
  // The program of the harness holds a part of the question, as a text of its own.
  const programs = JSON.parse(fs.readFileSync(path.join(bench.root, "bench.json"), "utf8"));
  const texts = path.join(temporary, "texts.txt");
  fs.writeFileSync(texts, 'say("Tell the stand-in how to go on with "+folder,["Go on","Stop"])');
  programs.harness.args.push(texts);
  fs.writeFileSync(path.join(bench.root, "bench.json"), JSON.stringify(programs));
  const ran = spawnSync(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given: io.given, ends: { session: { firstScreen: 120_000, stillScreen: 1_500 } } }) }, encoding: "utf8", timeout: 300_000, killSignal: "SIGKILL", windowsHide: true });
  assert.equal(ran.status, 1, "a night without a session is no green job");
  assert.match(ran.stdout, /\n::error title=The canary::the session did not run its script: it ended by still at the step start, waiting for the point SessionStart of the hooks\. The screen showed a list of answers with a pointer at one, which the canary does not know: Tell the stand-in how to go on with \.\.\. \/ Go on \/ Stop\n/);
  const out = JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8"));
  assert.deepEqual(out.ending, { ended: "still", step: "start", awaited: "SessionStart", code: 1, screen: { kind: "list", name: null, words: ["Tell the stand-in how to go on with ...", "Go on", "Stop"] } }, "the steps after it and the report read how it ended");
  for (const text of [ran.stdout, ran.stderr, ...everyFile(bench.out).map((file) => fs.readFileSync(file, "utf8"))]) {
    for (const word of ["hive-screen-only-0001", "no table of screens holds", KEY.slice(-8), path.basename(temporary)]) assert.ok(!text.includes(word), `no text of the screen but the program's: ${word}`);
  }
});

test("a session that the guard ended at its cap, and that Hive measured, passes with a warning on the page of the run", async (t) => {
  const { bench, env, io, temporary } = await installed(t, "spin");
  const ran = spawnSync(node, [stepDriver(temporary), bench.root], { env: { ...env, CAP: "1", CANARY_TEST_IO: JSON.stringify({ root: io.root, given: io.given, ends: { session: { firstScreen: 120_000 } } }) }, encoding: "utf8", timeout: 300_000, killSignal: "SIGKILL", windowsHide: true });
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /\n::warning title=The canary::the guard ended the session at its cap, before its script ended\n/);
  assert.doesNotMatch(ran.stdout, /::error/);
});

test("a request that the provider refused fails the step in plain words, and the report keeps a ticket of its own for it", async (t) => {
  const { bench, env, io, temporary } = await installed(t, "ready");
  const given = { ...io.given, STAND_IN_REFUSED: "billing_error", STAND_IN_HIVE_COST: path.join(here, "fixtures", "cost", "empty.json") };
  const since = Date.now();
  const ran = spawnSync(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given, ends: { session: { firstScreen: 120_000 } } }) }, encoding: "utf8", timeout: 300_000, killSignal: "SIGKILL", windowsHide: true });
  assert.equal(ran.status, 1, ran.stderr);
  assert.match(ran.stdout, /\n::error title=The canary::the provider refused the request: billing_error\. The account of the canary's key has no credit left: add credit to it\. The session ended there, at the step read\n/);
  assert.equal(JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8")).ending.refusal, "billing_error", "the report reads the kind");
  assert.ok(Date.now() - since < SETTLE.most, "the step waits for no cost of a session that made none");
  const ending = (/** @type {import("./session.mjs").Ending["ended"]} */ ended) => ({ ended, step: "command", awaited: "Stop", code: 1 });
  assert.deepEqual([costWait(ending("refused"), 0), costWait(ending("refused"), null)], [SETTLE.quiet, SETTLE.quiet]);
  assert.deepEqual([costWait(ending("refused"), 900), costWait(ending("script"), 0)], [SETTLE.most, SETTLE.most], "but for that of the requests before the refusal, and of a session that ran");
});

test("a night measures nothing where its session did not run its script or made no request, and only then", () => {
  const cost = { money: 40_500, unpriced: false, elsewhere: 0, requests: 9 };
  const ending = (/** @type {import("./session.mjs").Ending["ended"]} */ ended, more = {}) => ({ ended, step: "read", awaited: "Stop", code: 1, ...more });
  assert.equal(nothingMeasured({ ending: ending("script"), cost }), null);
  assert.match(nothingMeasured({ ending: ending("script"), cost: { ...cost, requests: 0 } }) ?? "", /Hive counted no request of it, though the harness reported a cost$/);
  assert.match(nothingMeasured({ ending: ending("script"), cost: { ...cost, money: 0, requests: 0 } }) ?? "", /Hive counted no request of it$/);
  assert.match(nothingMeasured({ ending: ending("script"), cost: null }) ?? "", /Hive gave no figure/);
  for (const ended of /** @type {const} */ (["bound", "still", "harness"])) assert.match(nothingMeasured({ ending: ending(ended), cost }) ?? "", new RegExp(`did not run its script: it ended by ${ended} at the step read, waiting for the point Stop`));
  assert.equal(nothingMeasured({ ending: ending("cap"), cost }), null, "a session that Hive measured up to its cap, and its ticket says so");
  assert.equal(nothingMeasured({ ending: ending("cap"), cost: { ...cost, requests: 0 } }), "the guard ended the session at its cap, and Hive counted no request of it, though the harness reported a cost");
  assert.equal(nothingMeasured({ ending: ending("cap"), cost: null }), "the guard ended the session at its cap, and Hive gave no figure for it");
  for (const refusal of REFUSALS) {
    const said = nothingMeasured({ ending: ending("refused", { refusal }), cost }) ?? "";
    assert.ok(said.startsWith(`${["max_output_tokens", "unknown"].includes(refusal) ? "the request failed" : "the provider refused the request"}: ${refusal}.`), said);
    assert.equal(said.includes("has no credit left"), refusal === "billing_error", said);
  }
  assert.equal(nothingMeasured({ ending: ending("refused", { refusal: null }), cost: null }), "the request failed: a kind that the canary does not know. The session ended there, at the step read");
  assert.equal(nothingMeasured({ ending: ending("key"), cost: null }), null, "a session in which the key was found fails by itself");
  assert.equal(nothingMeasured({ ending: ending("re-run"), cost: null }), null, "a re-run starts no session, and says so");
  assert.equal(annotation("error", "50% of\r\ntwo"), "::error title=The canary::50%25 of%0D%0Atwo\n", "one line of the log, whatever the text holds");
});

test("a text is the program's own where a file of the harness holds it", (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-words-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  const file = path.join(folder, "program");
  fs.writeFileSync(file, Buffer.concat([Buffer.from([0, 255, 254]), Buffer.from("Do you want to use this API key?"), Buffer.from([0]), Buffer.from("A text in pairs of bytes", "utf16le")]));
  const own = wordsOf({ program: file, args: ["--no-file"] });
  assert.ok(own("use this API key?"));
  assert.ok(own("in pairs of bytes"));
  assert.ok(!own("use this other key"));
  assert.ok(!own(""), "an empty text says nothing");
  assert.ok(!wordsOf({ program: path.join(folder, "absent"), args: [] })("use this"), "a program that does not read holds nothing");
  // The program of the harness stores its texts one behind another, some as bytes and some as pairs.
  const stored = "press enter to confirm itSecurity notes:No, maybe laterClaude can make mistakes.Use men\u00fc to go onwards7 of the days are4now the last one";
  for (const form of /** @type {const} */ (["utf8", "utf16le", "latin1"])) {
    fs.writeFileSync(file, Buffer.from(stored, form));
    const whole = wordsOf({ program: file, args: [] });
    for (const words of ["enter to confirm it", "press enter to", "Security notes:", "No, maybe later", "Claude can make mistakes.", "the last one", "of the days"]) assert.ok(whole(words), `${form}: ${words}`);
    for (const words of ["r to confirm it", "enter to conf", "aude can make", "ter to confirm", "to go on", "of the days are", "now the last"]) assert.ok(!whole(words), `${form}: a piece of a word may be a piece of a name: ${words}`);
  }
  fs.writeFileSync(file, "a men\u00fcto go on and\u00e9 more. ato go on, to go on.");
  assert.ok(wordsOf({ program: file, args: [] })("to go on"), "one place where it stands whole is enough");
  for (const form of /** @type {const} */ (["utf8", "utf16le", "latin1"])) {
    for (const text of ["a men\u00fcto go on.", "a to go on\u00e9."]) {
      fs.writeFileSync(file, Buffer.from(text, form));
      assert.ok(!wordsOf({ program: file, args: [] })("to go on"), `${form}: a letter beyond those of English is one: ${text}`);
    }
  }
});

test("a session whose recording holds the key leaves no recording, out/ says so, and the step fails", async (t) => {
  const { bench, env, io } = await installed(t, "leak");
  // A key stored with a line end, as a secret pasted into the forge may be.
  assert.equal(await main(["session", bench.root], { ...env, [KEY_VARIABLE]: `${KEY}\r\n` }, io), 1);
  assert.equal(fs.existsSync(bench.recording), false, "the recording is removed");
  assert.equal(fs.existsSync(bench.searched), false, "and nothing is left to scrub");
  const out = JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8"));
  assert.deepEqual(out.ending, { ended: "key", step: "end", awaited: null, code: 0 });
  for (const file of everyFile(bench.out)) assert.ok(!holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.relative(bench.root, file)} holds no key`);
});

/**
 * A program that runs the step of the session as the workflow runs it, in a process of its own
 * whose two streams are the log of the job, which every process that it starts and gives no stream
 * of its own prints into. Where what it is given names `unended`, the step ends a process by force
 * with a stand-in that does nothing, as for a process that does not end even so.
 * @param {string} temporary
 * @returns {string}
 */
function stepDriver(temporary) {
  const driver = path.join(temporary, "driver.mjs");
  fs.writeFileSync(driver, [`import { main } from ${JSON.stringify(pathToFileURL(path.join(here, "main.mjs")).href)};`, "const io = JSON.parse(process.env.CANARY_TEST_IO);", "if (io.unended) io.ends = { ...io.ends, force: () => {} };", 'process.exitCode = await main(["session", process.argv[2]], process.env, { ...io, fetch: async () => { throw new Error("no step of a session asks the network"); } });', ""].join("\n"));
  return driver;
}

test("no word that Hive's commands or its daemon print reaches the log of the job, nor out/ where it holds the key, and the step fails", async (t) => {
  const { bench, env, io, temporary } = await installed(t, "script");
  // Hive prints the key beside its answers, on the standard error of its commands, in what its
  // daemon prints and in a shape that its check names, as a Hive that printed what it read would.
  const said = path.join(temporary, "said.txt");
  fs.writeFileSync(said, `a line of Hive's\nthe key: ${KEY}\n`);
  const daemon = path.join(temporary, "daemon.txt");
  fs.writeFileSync(daemon, `a line of Hive's daemon, and the key: ${KEY}\n`);
  const check = path.join(temporary, "check.txt");
  fs.writeFileSync(check, `${fs.readFileSync(io.given.STAND_IN_HIVE_CHECK, "utf8")}unknown  ${KEY}  2.1.348      1\nthe key: ${KEY}\n`);
  const given = { ...io.given, STAND_IN_HIVE_SAY: said, STAND_IN_HIVE_DAEMON_SAY: daemon, STAND_IN_HIVE_CHECK: check };
  const ran = spawnSync(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given }) }, encoding: "utf8", timeout: 300_000, killSignal: "SIGKILL", windowsHide: true });
  assert.equal(ran.error, undefined, "the step ran within its bound");
  assert.equal(ran.status, 1, "the step of the session fails, since the key was found where it should not be");
  const printed = `${ran.stdout}${ran.stderr}`;
  assert.ok(!holdsValue(printed, KEY), "the log of the job holds no key");
  for (const word of ["a line of Hive's", "transcripts read:"]) assert.ok(!printed.includes(word), `nor any word that Hive printed: ${word}`);
  assert.match(printed, /Hive's check of the transcripts did not pass: 4 shapes that it does not know, over 9 lines\n/, "the census of the check, as the canary parsed it");
  assert.match(printed, new RegExp(`${literally(SAID.commands)} and ${literally(SAID.daemon)} of the bench held the key, and nothing of them is in out/\n`));
  assert.match(printed, /out\/session\.json held the key in what Hive's check or its commands named, and is written without them\n/);
  for (const file of everyFile(bench.out)) assert.ok(!holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.relative(bench.root, file)} holds no key`);
  assert.deepEqual(fs.readdirSync(bench.out).sort(), ["cost.json", "session.json"], "neither file of what Hive printed reaches out/");
  for (const file of [saidIn(bench).commands, saidIn(bench).daemon]) assert.ok(holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.basename(file)} held the key at the root of the bench, where the job keeps nothing`);
  const out = JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8"));
  assert.equal(out.ending.ended, "key", "the session ends as one that found the key where it should not be");
  assert.deepEqual([out.check, out.calls], [null, null], "and out/session.json holds nothing that Hive's check or its commands named");
});

test("a step of the session that is cut leaves nothing that Hive printed in out/, where the job keeps it", async (t) => {
  const { bench, env, io, temporary, logs } = await installed(t, "script");
  // The daemon prints the key once it serves, and the step is ended by force after that, as an
  // OOM kill or a crash would end it: its finally does not run.
  const daemon = path.join(temporary, "daemon.txt");
  fs.writeFileSync(daemon, `a line of Hive's daemon, and the key: ${KEY}\n`);
  const given = { ...io.given, STAND_IN_HIVE_DAEMON_SAY: daemon };
  const step = spawn(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given }) }, stdio: "ignore", windowsHide: true, detached: process.platform !== "win32" });
  const gone = new Promise((done) => step.on("exit", done));
  const said = saidIn(bench).daemon;
  const until = Date.now() + 120_000;
  while (Date.now() < until && !(fs.existsSync(said) && holdsValue(fs.readFileSync(said, "latin1"), KEY))) await new Promise((done) => setTimeout(done, 50));
  if (process.platform === "win32") spawnSync("taskkill", ["/PID", String(step.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true, timeout: 60_000, killSignal: "SIGKILL" });
  else process.kill(-(/** @type {number} */ (step.pid)), "SIGKILL");
  let cut = false;
  const cutBy = Date.now() + 60_000;
  void gone.then(() => (cut = true));
  while (!cut && Date.now() < cutBy) await new Promise((done) => setTimeout(done, 50));
  assert.ok(cut, "the step ended within a minute of its end by force");
  // What the step started ends with it, or once its input is gone.
  const pids = [...linesOf(logs.harness).filter((line) => line.event === "start"), ...linesOf(logs.hive).filter((line) => line.serves)].map((line) => line.pid);
  assert.deepEqual(await endedAll(pids), [], "no process of the bench outlives the cut step");
  assert.ok(holdsValue(fs.readFileSync(said, "latin1"), KEY), "the daemon printed the key before the step was cut");
  assert.deepEqual(fs.readdirSync(bench.out).filter((name) => Object.values(SAID).includes(name)), [], "nothing that Hive printed is in out/");
  for (const file of everyFile(bench.out)) assert.ok(!holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.relative(bench.root, file)} holds no key`);
});

test("what Hive printed reaches out/ only as the bytes that a clean search read, and a file whose search finds the key or fails puts nothing there", (t) => {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-said-"));
  t.after(() => {
    if (process.platform !== "win32") fs.chmodSync(path.join(temporary, "canary", "out"), 0o755);
    fs.rmSync(temporary, { recursive: true, force: true });
  });
  const bench = benchIn(path.join(temporary, "canary"));
  fs.mkdirSync(bench.out, { recursive: true });
  const from = saidIn(bench);
  assert.deepEqual([path.dirname(from.commands), path.dirname(from.daemon)], [bench.root, bench.root], "Hive prints outside out/");
  const clean = Buffer.from("a line of Hive's daemon\r\né\u0000ÿ\n", "latin1");
  fs.writeFileSync(from.commands, `Hive printed ${Buffer.from(KEY).toString("base64")}\n`);
  fs.writeFileSync(from.daemon, clean);
  assert.deepEqual(searchedSaid(bench, KEY), [SAID.commands], "the file that holds the key, in base64 too");
  assert.deepEqual(fs.readdirSync(bench.out), [SAID.daemon]);
  assert.ok(fs.readFileSync(path.join(bench.out, SAID.daemon)).equals(clean), "the copy is the bytes that the search read");
  // A search that fails: a file that cannot be read whole.
  fs.rmSync(from.daemon);
  fs.mkdirSync(from.daemon);
  assert.throws(() => searchedSaid(bench, KEY));
  assert.deepEqual(fs.readdirSync(bench.out), [], "a file whose search failed puts nothing into out/, and an earlier copy goes");
  // A removal that fails: something under the name in out/ that cannot be removed.
  fs.rmSync(from.daemon, { recursive: true });
  fs.writeFileSync(from.daemon, clean);
  fs.mkdirSync(path.join(bench.out, SAID.commands));
  fs.writeFileSync(path.join(bench.out, SAID.commands, "kept"), "a file of the person's");
  fs.writeFileSync(from.commands, `the key: ${KEY}\n`);
  assert.throws(() => searchedSaid(bench, KEY));
  for (const file of everyFile(bench.out)) assert.ok(!holdsValue(fs.readFileSync(file, "latin1"), KEY), `${path.relative(bench.root, file)} holds no key`);
  assert.equal(fs.existsSync(path.join(bench.out, SAID.daemon)), false, "and nothing after it was searched or written");
  // A write that fails: an out/ that cannot be written, where the system can say so of a folder.
  if (process.platform !== "win32" && process.getuid?.() !== 0) {
    fs.rmSync(path.join(bench.out, SAID.commands), { recursive: true });
    fs.writeFileSync(from.commands, "a line of Hive's\n");
    fs.chmodSync(bench.out, 0o555);
    assert.throws(() => searchedSaid(bench, KEY), /EACCES/);
    assert.deepEqual(fs.readdirSync(bench.out), []);
  }
});

test("an earlier copy in out/ of a file of what Hive printed that the search does not read, since its writer was not seen to end or it is not there, is taken out", (t) => {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-said-"));
  t.after(() => fs.rmSync(temporary, { recursive: true, force: true }));
  const bench = benchIn(path.join(temporary, "canary"));
  fs.mkdirSync(bench.out, { recursive: true });
  const from = saidIn(bench);
  for (const name of [SAID.commands, SAID.daemon]) fs.writeFileSync(path.join(bench.out, name), "a copy that an earlier step left\n");
  // The daemon's file is loose, and Hive's commands printed nothing.
  fs.writeFileSync(from.daemon, "a line of Hive's daemon\n");
  assert.equal(fs.existsSync(from.commands), false);
  assert.deepEqual(searchedSaid(bench, KEY, new Set([from.daemon])), [], "neither file is read");
  assert.deepEqual(fs.readdirSync(bench.out), [], "and neither earlier copy stays in out/");
});

test("the step stops Hive's daemon and waits for its end, by force where it does not end when asked, so that it prints nothing after the search", async (t) => {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-daemon-"));
  const log = path.join(temporary, "hive.jsonl");
  /** @type {number | undefined} */
  let pid;
  t.after(async () => {
    if (pid !== undefined && (await endedAll([pid], 0)).length > 0) killIfRunning(pid);
    fs.rmSync(temporary, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  });
  const home = path.join(temporary, "hive");
  fs.mkdirSync(home);
  const said = path.join(temporary, SAID.daemon);
  const plain = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(CLAUDE|ANTHROPIC|OTEL|HIVE)/i.test(name)));
  const env = { ...plain, HIVE_HOME: home, STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_PORT: String(await freePort()), STAND_IN_HIVE_DAEMON_DEAF: "1" };
  const daemon = await daemonOn({ program: node, args: [standIn("hive.mjs")] }, env, home, said, { end: { asked: 500, forced: 30_000 } });
  pid = linesOf(log).find((line) => line.serves)?.pid;
  assert.ok(Number.isInteger(pid));
  const ended = await daemon.stop();
  assert.ok(ended !== undefined && ended !== null && (ended.code !== null || ended.signal !== null), "stop returns once the daemon has ended, and says how");
  assert.deepEqual(await endedAll([/** @type {number} */ (pid)], 0), [], "the daemon has ended when stop returns");
  const size = fs.statSync(said).size;
  assert.ok(size > 0, "the daemon printed while it ran");
  await new Promise((done) => setTimeout(done, 300));
  assert.equal(fs.statSync(said).size, size, "and prints nothing after stop");
  assert.ok(!linesOf(log).some((line) => line.stopped), "it did not end when asked, so it was ended by force");
});

test("a daemon that does not end even when ended by force is let go: nothing of what it may still write reaches out/, the step ends, and it fails", async (t) => {
  const { bench, env, io, temporary, logs } = await installed(t, "script");
  // The daemon prints the first part of the key once it serves, and the rest only after the step has
  // ended, where it outlives the step, as a daemon that still writes while the step would read its
  // file: a read then holds the first part, which is no key that a search finds.
  const cut = 24;
  const first = path.join(temporary, "daemon.txt");
  fs.writeFileSync(first, `a line of Hive's daemon, and the key: ${KEY.slice(0, cut)}`);
  const later = path.join(temporary, "later.txt");
  const given = { ...io.given, STAND_IN_HIVE_DAEMON_SAY: first, STAND_IN_HIVE_DAEMON_DEAF: "1", STAND_IN_HIVE_DAEMON_LATER: later };
  const part = KEY.slice(0, 12);
  /** @type {number | undefined} */
  let pid;
  try {
    const ran = spawnSync(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given, ends: { daemon: { asked: 300, forced: 500 } }, unended: true }) }, encoding: "utf8", timeout: 300_000, killSignal: "SIGKILL", windowsHide: true });
    pid = linesOf(logs.hive).find((line) => line.serves)?.pid;
    assert.equal(ran.error, undefined, "the step ended within its bound, though it did not see the daemon end");
    assert.equal(ran.status, 1, "and failed, so that the run is red");
    assert.ok(pid !== undefined);
    const printed = `${ran.stdout}${ran.stderr}`;
    assert.match(printed, new RegExp(`${literally(SAID.daemon)} of the bench is not searched: Hive's daemon, which writes it, did not end even when ended by force, so nothing of it is in out/\n`));
    assert.match(printed, /canary session: Hive's daemon did not end within 0\.5 s of being ended by force, and is let go\n/);
    assert.ok(!printed.includes(part), "the log holds no part of the key");
    for (const file of everyFile(bench.out)) assert.ok(!fs.readFileSync(file, "latin1").includes(part), `${path.relative(bench.root, file)} holds no first part of the key`);
    assert.deepEqual(fs.readdirSync(bench.out), [SAID.commands], "out/ holds nothing of the daemon's file, and no session.json of a step that failed so");
    const said = saidIn(bench).daemon;
    assert.ok(fs.readFileSync(said, "latin1").includes(`key: ${KEY.slice(0, cut)}`), "the daemon's file at the root of the bench, where the job keeps nothing, held the first part of the key while the step ran");
    if (process.platform === "win32") {
      // Node starts its processes on Windows in a job of the system that ends them with it.
      assert.deepEqual(await endedAll([/** @type {number} */ (pid)]), [], "the daemon ends with the process of the step that let it go");
    } else {
      // The daemon, which the step let go, runs on and writes the rest: its file held the key cut in two.
      assert.ok(alive(/** @type {number} */ (pid)), "the daemon was let go, and runs on");
      fs.writeFileSync(`${later}.new`, `${KEY.slice(cut)}\n`);
      fs.renameSync(`${later}.new`, later);
      const until = Date.now() + 60_000;
      while (Date.now() < until && !holdsValue(fs.readFileSync(said, "latin1"), KEY)) await new Promise((done) => setTimeout(done, 50));
      assert.ok(holdsValue(fs.readFileSync(said, "latin1"), KEY), "the daemon wrote the key whole after the step ended");
    }
  } finally {
    if (pid !== undefined && alive(pid)) killIfRunning(pid);
  }
  if (pid !== undefined) assert.deepEqual(await endedAll([pid]), [], "the daemon that the step let go ends once the test ends it");
});

test("a harness whose pseudo-terminal does not end even when ended by force is let go: its recording is searched by nothing and reaches no later step, and the step fails", async (t) => {
  const { bench, env, io, temporary, logs } = await installed(t, "spin");
  // Hive's cost reaches the cap once the harness has logged its start, and not before, so that the
  // guard of the step ends the session through Hive's figure only once the harness runs, however long
  // a loaded machine takes to start it. The wait has no bound of its own but the test's deadline, and
  // the bound of the first screen stays large. The logs are read as text, since a line may be half
  // written when the test looks.
  const cost = path.join(temporary, "cost.json");
  fs.copyFileSync(path.join(here, "fixtures", "cost", "empty.json"), cost);
  const capped = JSON.parse(fs.readFileSync(path.join(here, "fixtures", "cost", "filed.json"), "utf8"));
  capped.total.cost.money = Number(env.CAP);
  const given = { ...io.given, STAND_IN_PTY_DEAF: "1", STAND_IN_HIVE_COST: cost };
  const textOf = (/** @type {string} */ file) => (fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "");
  /** How often the step has asked Hive's cost so far. */
  const asked = () => textOf(logs.hive).split('"request":"GET /v1/cost"').length - 1;
  /** @type {number[]} */
  let pids = [];
  /** @type {number | null | undefined} */
  let code;
  /** How often the step had asked Hive's cost when the harness's start was seen, before the cap. */
  /** @type {number | null} */
  let before = null;
  let printed = "";
  const step = spawn(node, [stepDriver(temporary), bench.root], { env: { ...env, CANARY_TEST_IO: JSON.stringify({ root: io.root, given, ends: { session: { firstScreen: 120_000, ending: 1_000 } }, unended: true }) }, stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
  for (const stream of [step.stdout, step.stderr]) stream.on("data", (chunk) => (printed += chunk));
  step.on("close", (ended) => (code = ended));
  try {
    const until = Date.now() + 300_000;
    while (code === undefined && Date.now() < until) {
      if (before === null && textOf(logs.harness).includes('"event":"start"')) {
        before = asked();
        fs.writeFileSync(cost, JSON.stringify(capped));
      }
      await new Promise((done) => setTimeout(done, 100));
    }
    const start = linesOf(logs.harness).find((line) => line.event === "start");
    // The harness, and the pseudo-terminal that started it.
    pids = start ? [start.pid, start.ppid] : [];
    assert.notEqual(code, undefined, "the step ended within the test's deadline, though it did not see the pseudo-terminal end");
    assert.equal(code, 1, "and failed, so that the run is red");
    assert.equal(pids.length, 2, "the harness had started");
    assert.ok(before !== null && asked() > before, `the step asked Hive's cost after the harness had logged its start, so that its session ended after the start, through the guard: ${before} and ${asked()} asks`);
    assert.ok(fs.existsSync(path.join(bench.recording, "recording.json")), "the recording stays where the recorder writes, unsearched");
    assert.equal(fs.existsSync(bench.searched), false, "and nothing of it is moved to searched");
    assert.match(printed, /the recording is not searched: the harness and its hooks, which write it, were not seen to end, since their pseudo-terminal was ended by force or by a signal, ended with a code that says so, or did not end at all, so nothing of it is moved to searched, and the scrub reads none of it\n/);
    assert.match(printed, /canary session: the pseudo-terminal of the harness did not end within 1 s of being ended by force, and is let go\n/);
    assert.deepEqual(fs.readdirSync(bench.out), [SAID.daemon], "out/ holds what the daemon, which ended, printed, and no session.json of a step that failed so");
    const cargo = cargoStandIn(temporary);
    assert.equal(await main(["scrub", bench.root], cargo.env), 0);
    assert.equal(fs.existsSync(cargo.noted), false, "the scrub after it starts no test");
    assert.deepEqual(JSON.parse(fs.readFileSync(path.join(bench.out, "scrub.json"), "utf8")), { passed: false, why: "no searched recording" });
  } finally {
    if (code === undefined) step.kill("SIGKILL");
    for (const pid of pids.filter(alive)) killIfRunning(pid);
  }
  assert.deepEqual(await endedAll(pids), [], "what the step let go ends, by its screen gone or by the test");
});

test("a command of Hive's that outlives its bound is ended by force at the bound, though it ignores SIGTERM, and the step goes on", (t) => {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-bound-"));
  t.after(() => fs.rmSync(temporary, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  const log = path.join(temporary, "hive.jsonl");
  // The command runs in a process of its own, so that a bound that does not hold fails the test at
  // the test's own bound, and holds up no runner of the tests.
  const driver = path.join(temporary, "driver.mjs");
  const command = { program: node, args: [standIn("hive.mjs"), "import", "transcripts", "projects", "--no-wait"] };
  fs.writeFileSync(driver, [`import { runOnce } from ${JSON.stringify(pathToFileURL(path.join(here, "main.mjs")).href)};`, "try {", `  runOnce(${JSON.stringify(command)}, { env: process.env, limit: Number(process.argv[3]), said: process.argv[2] });`, '  process.stdout.write("it ended within its bound\\n");', "} catch (error) {", "  process.stdout.write(`${error.message}\\n`);", "}", ""].join("\n"));
  // A bound that passes before a loaded machine has started the command, and the command its
  // handler of SIGTERM, tells nothing: the test goes again with a longer one.
  /** @type {ReturnType<typeof spawnSync> | undefined} */
  let ran;
  /** @type {number | undefined} */
  let pid;
  for (const limit of [5_000, 20_000, 60_000]) {
    fs.rmSync(log, { force: true });
    ran = spawnSync(node, [driver, path.join(temporary, "said.txt"), String(limit)], { env: { ...process.env, STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_DEAF: "1" }, encoding: "utf8", timeout: limit + 60_000, killSignal: "SIGKILL", windowsHide: true });
    pid = linesOf(log).find((line) => line.deaf)?.pid;
    if (pid !== undefined || ran.error !== undefined) break;
  }
  ran = /** @type {ReturnType<typeof spawnSync>} */ (ran);
  try {
    assert.equal(ran.error, undefined, "the command was ended at its bound, so the step went on");
    assert.ok(Number.isInteger(pid), "the command had started, and ignored SIGTERM");
    assert.match(String(ran.stdout), /did not run: spawnSync .+ ETIMEDOUT\n$/, "and the step says that it did not run");
    assert.equal(alive(/** @type {number} */ (pid)), false, "nothing of it runs on");
  } finally {
    if (pid !== undefined && alive(pid)) killIfRunning(pid);
  }
});

test("an answer of Hive's cost that is no JSON is named so, and the failure quotes no word of it", async (t) => {
  const http = await import("node:http");
  const server = http.createServer((_, answer) => answer.writeHead(200, { "content-type": "application/json" }).end(`the key: ${KEY}`));
  await new Promise((/** @type {(value: void) => void} */ done) => server.listen(0, "127.0.0.1", () => done()));
  t.after(() => server.close());
  const { port } = /** @type {import("node:net").AddressInfo} */ (server.address());
  await assert.rejects(costTable({ port, token: "an-invented-token" }, "2030-01-07"), (/** @type {Error} */ error) => {
    assert.equal(error.message, "Hive answered GET /v1/cost with no JSON");
    return true;
  });
});

/**
 * A stand-in of cargo for the scrub: a copy of node that a preload makes note where it was started,
 * and on what recording, and end.
 * @param {string} temporary
 */
function cargoStandIn(temporary) {
  const bin = path.join(temporary, "bin");
  fs.mkdirSync(bin);
  fs.copyFileSync(node, path.join(bin, process.platform === "win32" ? "cargo.exe" : "cargo"));
  const noted = path.join(temporary, "noted.json");
  const preload = path.join(temporary, "preload.cjs");
  fs.writeFileSync(preload, `require("fs").writeFileSync(${JSON.stringify(noted)}, JSON.stringify({ args: process.argv.slice(1), recording: process.env.HIVE_CANARY_RECORDING })); process.exit(0);\n`);
  const plain = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toUpperCase() !== "PATH" && name !== KEY_VARIABLE));
  return { env: { ...plain, PATH: bin, NODE_OPTIONS: `--require ${preload}` }, noted };
}

test("a session whose search of its recording does not end leaves nothing that the scrub reads, and the scrub starts no test", async (t) => {
  const { bench, env, io, temporary } = await installed(t, "leak");
  // An entry of the recording that is neither a file nor a folder ends the search unfinished, as any
  // failure of the search or of the removal would.
  fs.mkdirSync(path.join(temporary, "elsewhere"));
  fs.symlinkSync(path.join(temporary, "elsewhere"), path.join(bench.recording, "linked"), "junction");
  /** @type {string[]} */
  const said = [];
  const write = process.stderr.write;
  process.stderr.write = /** @type {any} */ ((/** @type {string} */ text) => said.push(text) > 0);
  try {
    assert.equal(await main(["session", bench.root], env, io), 1, "the step of the session fails");
  } finally {
    process.stderr.write = write;
  }
  assert.match(said.join(""), /linked, which is no file and no folder, and is not searched/);
  assert.equal(fs.existsSync(bench.searched), false, "nothing was moved to searched");
  const cargo = cargoStandIn(temporary);
  assert.equal(await main(["scrub", bench.root], cargo.env), 0);
  assert.equal(fs.existsSync(cargo.noted), false, "the adapter's test was not started");
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(bench.out, "scrub.json"), "utf8")), { passed: false, why: "no searched recording" });
  assert.equal(fs.existsSync(path.join(bench.out, "fixture")), false);
});

test("the scrub reads the searched recording alone, and of a night without one makes no fixture, and out/ says why", async (t) => {
  const { bench, env, temporary } = await installed(t, "script");
  fs.writeFileSync(path.join(bench.recording, "recording.json"), "{}");
  const cargo = cargoStandIn(temporary);
  assert.equal(await main(["scrub", bench.root], cargo.env), 0);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(bench.out, "scrub.json"), "utf8")), { passed: false, why: "no searched recording" }, "a recording that no search moved is not read");
  assert.equal(fs.existsSync(cargo.noted), false);
  assert.equal(fs.existsSync(path.join(bench.out, "fixture")), false);
  fs.renameSync(bench.recording, bench.searched);
  fs.rmSync(path.join(bench.out, "scrub.json"));
  await main(["scrub", bench.root], cargo.env);
  assert.equal(JSON.parse(fs.readFileSync(cargo.noted, "utf8")).recording, bench.searched, "the adapter's test is started on the searched recording");
  void env;
});

test("the bench of the tests takes no attempt of the run from the environment of a re-run of their job", async (t) => {
  const outer = process.env.GITHUB_RUN_ATTEMPT;
  process.env.GITHUB_RUN_ATTEMPT = "2";
  try {
    const { env } = await installed(t, "script");
    assert.equal(env.GITHUB_RUN_ATTEMPT, undefined);
    assert.equal(attemptOf(env), 1, "the step of a session runs it, as on a first attempt");
  } finally {
    if (outer === undefined) delete process.env.GITHUB_RUN_ATTEMPT;
    else process.env.GITHUB_RUN_ATTEMPT = outer;
  }
});

test("a re-run of a night starts no session and says so, before it reads the key", async (t) => {
  assert.deepEqual([attemptOf({}), attemptOf({ GITHUB_RUN_ATTEMPT: "1" }), attemptOf({ GITHUB_RUN_ATTEMPT: "3" }), attemptOf({ GITHUB_RUN_ATTEMPT: "x" })], [1, 1, 3, 1]);
  const { bench, env, io, logs } = await installed(t, "script");
  /** @type {string[]} */
  const printed = [];
  const write = process.stdout.write;
  // What the process prints is read on its way, and still printed: the runner of the tests reads
  // the results of this file from it.
  process.stdout.write = /** @type {any} */ ((/** @type {any} */ text, /** @type {any[]} */ ...rest) => printed.push(String(text)) > 0 && write.call(process.stdout, text, ...rest));
  try {
    assert.equal(await main(["session", bench.root], { ...env, [KEY_VARIABLE]: undefined, GITHUB_RUN_ATTEMPT: "2" }, io), 0);
  } finally {
    process.stdout.write = write;
  }
  assert.match(printed.join(""), /attempt 2 of the run, a re-run of a night, and it starts no session/);
  const out = JSON.parse(fs.readFileSync(path.join(bench.out, "session.json"), "utf8"));
  assert.deepEqual(out, { release: "2.1.348", system: systemOf(process.platform), day: out.day, endDay: out.day, ending: { ended: "re-run", step: null, awaited: null, code: null }, statusLine: null, check: null, cost: null, calls: null });
  assert.equal(fs.existsSync(logs.harness), false, "the harness did not start");
  assert.equal(fs.existsSync(logs.hive), false, "nor Hive's daemon");
});

test("the steps of the shapes, of the provider and of the report run through main, each on the one folder that it is given", async (t) => {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "canary-steps-"));
  t.after(() => fs.rmSync(temporary, { recursive: true, force: true }));
  // A checkout whose adapter is the invented one of fixtures/shapes, in the adapter's folders.
  const checkout = path.join(temporary, "checkout");
  for (const folder of ["hooks", "transcripts", "telemetry"]) fs.cpSync(path.join(here, "fixtures", "shapes", folder), path.join(checkout, "crates", "hive-claude", "fixtures", folder), { recursive: true });
  fs.mkdirSync(path.join(checkout, ...path.dirname(TESTED_FILE).split("/")), { recursive: true });
  fs.writeFileSync(path.join(checkout, ...TESTED_FILE.split("/")), "0.1.0 fixtures\n0.2.0 fixtures\n");
  // A bench as the steps of the session and of the scrub leave it.
  const root = path.join(temporary, "canary");
  const out = path.join(root, "out");
  fs.mkdirSync(out, { recursive: true });
  const programs = { harness: { program: node, args: [standIn("harness.mjs")] }, hive: { program: node, args: [standIn("hive.mjs")] }, pty: { program: node, args: [standIn("pty.mjs")] } };
  fs.writeFileSync(path.join(root, "bench.json"), JSON.stringify({ release: "0.3.0", system: "linux", ...programs }));
  const ending = { ended: "script", step: "end", code: 0 };
  fs.writeFileSync(path.join(out, "session.json"), JSON.stringify({ release: "0.3.0", system: "linux", day: "2030-01-07", ending, statusLine: 41_000, check: { passed: true, unknown: [] }, cost: { money: 40_500, unpriced: false, elsewhere: 0, requests: 9 } }));
  fs.writeFileSync(path.join(out, "scrub.json"), JSON.stringify({ passed: true }));
  fs.cpSync(path.join(here, "fixtures", "shapes", "night"), path.join(out, "fixture"), { recursive: true });
  const io = {
    fetch: /** @type {typeof fetch} */ (async () => {
      throw new Error("no step here asks the network");
    }),
    root: checkout,
  };
  const written = [];
  const write = process.stderr.write;
  process.stderr.write = /** @type {any} */ ((/** @type {string} */ text) => written.push(text) > 0);
  try {
    assert.equal(await main(["shapes", root], { STANDING: "new" }, io), 0);
    const night = JSON.parse(fs.readFileSync(path.join(out, "night.json"), "utf8"));
    assert.deepEqual([night.release, night.system, night.standing, night.ending, night.changes, night.like], ["0.3.0", "linux", "new", ending, [], "0.2.0"], "the night of the bench, against the adapter of the checkout");
    assert.ok(fs.existsSync(path.join(out, "diff.md")));
    // Without the ids of federation, the provider's step skips, asks nothing, and keeps its comparison in out/.
    const provider = path.join(temporary, "provider");
    assert.equal(await main(["provider", provider], {}, io), 0);
    assert.deepEqual(fs.readdirSync(provider), ["out"]);
    assert.equal(JSON.parse(fs.readFileSync(path.join(provider, "out", COMPARISON), "utf8")).skipped, federationOf(undefined).reason);
    // Without the plan, the report refuses before it asks the forge anything.
    assert.equal(await main(["report", path.join(temporary, "night")], {}, io), 1);
    for (const command of ["shapes", "provider", "report"]) assert.equal(await main([command], {}, io), 1, command);
  } finally {
    process.stderr.write = write;
  }
  const said = written.join("");
  assert.match(said, /canary report: the plan named no session/);
  for (const command of ["shapes", "provider", "report"]) assert.match(said, new RegExp(`canary ${command}: ${command} takes one folder`));
});
