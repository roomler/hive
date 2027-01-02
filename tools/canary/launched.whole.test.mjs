// Tests of the job of the launched steps, whole: the command `launched` with the stand-in of Hive, its
// daemon and real processes, and the command that keeps its ticket. Run: node --test tools/canary/*.test.mjs
// No test calls a model, needs a network or finds a home of the person's: the bench, its home folder and
// its home of Hive lie in a temporary folder of the test, and the one address asked is 127.0.0.1.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { STEER_LOST, STEER_OFF, STEER_UNKNOWN, STEER_WHY, STEPS, UNPLACED, homeFiles, linesOf, notRun, unready } from "./launched.mjs";
import { main, named, within } from "./main.mjs";
import { startOf } from "./fixtures/stand-in/start.mjs";
import { TESTED_FILE, testedOf } from "./release.mjs";
import { FINDINGS, LAUNCHED_FILE, MARKERS, artifactOf, launchedArtifactOf, launchedStep, launchedTicketsOf, reportStep } from "./report.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const checkout = path.resolve(here, "..", "..");
const release = testedOf(fs.readFileSync(path.join(checkout, TESTED_FILE), "utf8")).at(-1)?.version ?? "";
const system = { linux: "linux", darwin: "macos", win32: "windows" }[/** @type {"linux"} */ (process.platform)];
/** What no file that leaves the job and no line of its log may hold: a word that the stand-in prints. */
const PRIVATE = "a_private_word";
/**
 * The bound of each wait for what a good run brings, wide, since a good run does not wait for it. A runner may be slow: the first
 * PowerShell of one took 18 s to start, and the stand-in of Hive answers nothing while it asks it for the start of a process.
 */
const WIDE = 300_000;

const scratch = (/** @type {import("node:test").TestContext} */ t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-launched-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  return folder;
};

/** Whether a process that the stand-in started runs: by its id and its start, since a system may give the id of one that ended to another program at once. */
const alive = (/** @type {{ id: number, start: string }} */ one) => {
  try {
    process.kill(one.id, 0);
    return startOf(one.id) === one.start;
  } catch {
    return false;
  }
};

/**
 * Runs the command `launched` with the stand-in of Hive, and gives its code, what it printed, what it left in
 * `out/`, the calls of Hive, the releases that it installed, and which processes that the stand-in started run on.
 * With `linked` the temporary folder of the run is a link to the one in which the bench lies.
 * @param {import("node:test").TestContext} t
 * @param {Record<string, string>} given
 * @param {{ env?: Record<string, string>, install?: (root: string) => void, bounds?: Partial<typeof import("./launched.mjs").BOUNDS>, ends?: import("./main.mjs").Ends, settle?: () => Promise<unknown>, linked?: boolean }} [how] `settle` is waited for before the processes are looked at
 */
async function night(t, given, how = {}) {
  const real = scratch(t);
  const temporary = how.linked ? path.join(scratch(t), "link") : real;
  if (how.linked) fs.symlinkSync(real, temporary, "junction");
  const root = path.join(temporary, "launched");
  const log = path.join(temporary, "hive.jsonl");
  /** @type {string[]} */
  const installs = [];
  const logged = () => (fs.existsSync(log) ? fs.readFileSync(log, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)) : []);
  /** The processes that this test's stand-in started, its daemons with them: those of its session, and one that no record names. */
  const started = () => logged().flatMap((call) => call.starts ?? []);
  /** Those that the run started, read before the folder of the test and its log go. */
  let ours = /** @type {{ id: number, start: string }[]} */ ([]);
  t.after(() => ours.filter(alive).forEach(({ id }) => process.kill(id, "SIGKILL")));
  /** @type {string[]} */
  const printed = [];
  const write = process.stdout.write;
  process.stdout.write = /** @type {any} */ ((/** @type {any} */ text, /** @type {any[]} */ ...rest) => {
    // The runner of the tests writes its own lines there too, in bytes, and with no end of a line between.
    if (typeof text === "string") printed.push(text);
    return write.call(process.stdout, text, ...rest);
  });
  /** @type {number} */
  let code;
  try {
    code = await main(["launched", root], { ...process.env, RUNNER_TEMP: temporary, GITHUB_RUN_ATTEMPT: "1", ANTHROPIC_API_KEY: "an-invented-key", ...how.env }, {
      fetch: /** @type {typeof fetch} */ (async () => assert.fail("the launched steps ask no network")),
      root: checkout,
      given: { STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_SAY: path.join(here, "fixtures", "README.txt"), ...given },
      bounds: { turn: WIDE, running: WIDE, record: WIDE, figure: WIDE, interrupt: WIDE, stop: WIDE, ...how.bounds },
      ends: { ask: WIDE, ...how.ends },
      programs: {
        hive: { program: process.execPath, args: [path.join(here, "fixtures", "stand-in", "hive.mjs")] },
        look: { exists: (p) => [temporary, real].some((at) => !path.relative(at, p).startsWith("..")) && fs.existsSync(p), real: (p) => fs.realpathSync.native(p) },
        install: (_, version) => {
          installs.push(version);
          how.install?.(root);
        },
      },
    });
  } finally {
    process.stdout.write = write;
    ours = started();
  }
  const out = path.join(root, "out");
  await how.settle?.();
  const calls = logged();
  const left = ours.filter(alive).map(({ id }) => id);
  assert.deepEqual(calls.filter((call) => call.serves && left.includes(call.pid)), [], "no daemon is left");
  assert.ok(calls.every((call) => call.keyed === false), "no process of Hive got a key of the runner's");
  return { code, printed: printed.join(""), files: fs.existsSync(out) ? fs.readdirSync(out) : [], found: JSON.parse(fs.readFileSync(path.join(out, LAUNCHED_FILE), "utf8")), calls, installs, root, left, pids: calls.flatMap((call) => call.pids ?? []), strangers: calls.flatMap((call) => call.strangers ?? []) };
}

test("the job launches a session through Hive on the newest tested release, takes it through each step, and leaves nothing of it", async (t) => {
  const { code, found, files, printed, calls, installs, root, left, pids } = await night(t, { STAND_IN_HIVE_STEER: "on" });
  assert.equal(code, 0);
  assert.deepEqual([pids.length, left], [2, []], "the keeper and the harness ended with the session");
  const daemons = calls.filter((call) => call.serves);
  assert.deepEqual([daemons.length, daemons.at(-1).first], [2, path.join(root, "harness", "bin")], "the daemon that launches started with the harness on its path");
  assert.ok(daemons.every((daemon) => daemon.updates === false), "the release does not change under the night");
  assert.deepEqual(found.steps, STEPS.map((name) => ({ name, ok: true, why: null })), printed);
  assert.deepEqual([found.release, found.system, found.skipped, found.left, found.others], [release, system, null, 0, []]);
  assert.deepEqual(files, [LAUNCHED_FILE], "what Hive printed stays on the runner");
  assert.deepEqual(installs, [release]);
  assert.doesNotMatch(printed, /::(warning|error)/);
  const words = calls.filter((call) => !call.request && call.words[0] !== "daemon" && !call.pids).map((call) => call.words.slice(0, call.words[0] === "answer" ? 1 : 2).join(" "));
  assert.deepEqual(words, ["setup claude", "import transcripts", "steer launch", "steer prompt", "steer prompt", "answer", "steer prompt", "steer pause", "steer stop"]);
  assert.deepEqual(calls.find((call) => call.words[0] === "setup").words, ["setup", "claude", "--config-dir", path.join(root, "home", ".claude")], "setup writes into the night's own profile, in which Hive launches");
  assert.ok(!calls.some((call) => /steer\/(on|off)/.test(call.request ?? "") || (call.words[0] === "steer" && ["on", "off"].includes(call.words[1]))), "nothing turns steer");
  assert.deepEqual(fs.readdirSync(path.join(root, "workspace")), ["notes"], "the home alone keeps the project: Hive launches nothing on an account where the workspace names it too");
  for (const file of homeFiles(fs.realpathSync.native(path.join(root, "workspace")), path.join(root, "home", ".claude"))) assert.equal(fs.readFileSync(path.join(root, "hive", ...file.path.split("/")), "utf8"), file.text);
});

test("where steer is off the job says so in plain words, installs nothing, and raises no warning", async (t) => {
  const { code, found, printed, calls, installs } = await night(t, { STAND_IN_HIVE_STEER: "off" });
  assert.equal(code, 0);
  assert.equal(found.skipped, STEER_OFF);
  assert.match(printed, /^steer is off, so the launched steps did not run$/m);
  assert.doesNotMatch(printed, /::(warning|error)/);
  assert.deepEqual(installs, []);
  assert.deepEqual(calls.filter((call) => !call.request && call.words[0] !== "daemon"), [], "no command of Hive's ran");
});

test("where Hive places the session on no account of the night the job says so, stops it with its processes, and raises no warning", async (t) => {
  const { code, found, printed, pids, left } = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_FAULTS: "no-account,no-login" });
  assert.deepEqual([code, found.skipped, found.left, pids.length, left], [0, UNPLACED, 0, 2, []], printed);
  assert.doesNotMatch(printed, /::(warning|error)/);
});

test("a process that Hive names is ended by its id and its start together, and another one that has the id now runs on", async (t) => {
  const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1_000)"], { stdio: "ignore", windowsHide: true });
  t.after(() => child.kill("SIGKILL"));
  const over = new Promise((done) => child.once("exit", done));
  const one = { role: /** @type {const} */ ("harness"), id: child.pid ?? 0, start: startOf(child.pid ?? 0) };
  // Two seconds in the count of each system: on macOS the canary sees the seconds alone.
  const other = { ...one, start: `${BigInt(one.start) + { linux: 200n, darwin: 2_000_000n, win32: 20_000_000n }[/** @type {"linux"} */ (process.platform)]}` };
  const { running, end } = named((command, given) => ({ out: spawnSync(command.program, command.args, { encoding: "utf8", windowsHide: true, env: { ...process.env, ...given } }).stdout }));
  assert.deepEqual(running([one, other]), [one]);
  end(other);
  assert.deepEqual(running([one]), [one], "the process with another start runs on");
  end(one);
  await over;
  assert.deepEqual(running([one]), []);
});

test("a session that runs on is ended with its processes, the job ends with 0, and its warning holds no word of Hive's", async (t) => {
  const { code, found, printed, files, left } = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_FAULTS: "pause-command-refused,process-stays" }, { bounds: { stop: 3_000 } });
  assert.equal(code, 0);
  assert.deepEqual(left, [], "the keeper, whose command line names no folder, and the harness were ended by the record");
  assert.deepEqual(found.steps.map((/** @type {any} */ step) => step.ok), [true, true, true, false, false]);
  assert.deepEqual([found.left, found.stuck], [2, 0]);
  assert.match(printed, /^::warning title=The canary::a launched step on Claude Code [\d.]+ did not go as it has to: interrupt: failed: hive steer pause ended with 1, and Hive refused it with 422 command_refused; stop: failed/m);
  assert.ok(!printed.includes(PRIVATE) && !JSON.stringify(found).includes(PRIVATE));
  assert.deepEqual(files, [LAUNCHED_FILE]);
});

test("the canary ends no process that Hive's record does not name by its id and its start, and names one that came with the launch", async (t) => {
  /** @type {import("node:child_process").ChildProcess | null} */
  let editor = null;
  t.after(() => editor?.kill("SIGKILL"));
  const install = (/** @type {string} */ root) => void (editor = spawn(process.execPath, ["-e", "setInterval(() => {}, 1_000)", path.join(root, "hive", "accounts.toml")], { stdio: "ignore", windowsHide: true }));
  const stranger = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_FAULTS: "stranger" }, { bounds: { stop: 3_000 }, install, linked: true });
  assert.deepEqual([stranger.found.left, stranger.found.others, stranger.left], [0, stranger.strangers, stranger.strangers], "it runs on, and the one from before the launch is not named");
  assert.equal(/** @type {any} */ (editor).exitCode ?? /** @type {any} */ (editor).signalCode, null, "the editor runs on");
  assert.match(stranger.printed, new RegExp(`^::warning .*the canary ended none of it: the process ${stranger.strangers[0]}$`, "m"));
  const workspace = fs.realpathSync.native(path.join(stranger.root, "workspace"));
  assert.notEqual(path.join(stranger.root, "workspace"), workspace);
  const project = homeFiles(workspace, "")[0];
  assert.equal(fs.readFileSync(path.join(stranger.root, "hive", ...project.path.split("/")), "utf8"), project.text, "the project names its folder by no link, or Hive gives it no key");
});

// The steps wait out their bounds here, since no process is the one that the record names, and the turn has to end within its own.
test("the canary ends neither the keeper nor the harness where Hive's record names their ids with the starts of other processes, as where the system gave the ids again", async (t) => {
  const again = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_FAULTS: "wrong-start,process-stays" }, { bounds: { stop: 3_000, turn: 20_000, interrupt: 5_000 } });
  assert.deepEqual(again.left, again.pids, "both run on");
  assert.deepEqual([again.found.steps[0].why, again.found.left, again.found.others], ["the keeper or the harness of the session does not run", 0, [again.pids[1]]]);
});

test("the night makes its home anew: a folder that is there already, and so a home in which steer may be on, is refused, and so is one below a folder of the harness's", async (t) => {
  for (const [make, words] of /** @type {[(temporary: string) => void, RegExp][]} */ ([
    [(temporary) => fs.mkdirSync(path.join(temporary, "launched", "hive"), { recursive: true }), /a folder that does not exist yet/],
    [(temporary) => fs.writeFileSync(path.join(temporary, "CLAUDE.md"), ""), /below no file of the harness's own/],
  ])) {
    const temporary = scratch(t);
    make(temporary);
    const before = fs.readdirSync(temporary, { recursive: true });
    const programs = { hive: { program: process.execPath, args: ["-e", "process.exit(9)"] }, look: { exists: (/** @type {string} */ p) => !path.relative(temporary, p).startsWith("..") && fs.existsSync(p), real: (/** @type {string} */ p) => fs.realpathSync.native(p) }, install: () => assert.fail("nothing is installed") };
    let said = "";
    const write = process.stderr.write;
    process.stderr.write = /** @type {any} */ ((/** @type {any} */ text) => ((said += text), true));
    try {
      assert.equal(await main(["launched", path.join(temporary, "launched")], { ...process.env, RUNNER_TEMP: temporary }, { fetch: /** @type {any} */ (null), root: checkout, programs }), 1);
    } finally {
      process.stderr.write = write;
    }
    assert.match(said, words);
    assert.deepEqual(fs.readdirSync(temporary, { recursive: true }), before, "nothing is written into it");
  }
});

test("steer that Hive holds off by no word of the person, or loses as its daemon starts again, is a finding of the night", async (t) => {
  const unread = await night(t, { STAND_IN_HIVE_STEER: "unread" });
  assert.deepEqual([unread.code, unread.found.skipped, unread.found.steps[0].why, unread.installs], [0, null, STEER_WHY.unread, []]);
  assert.match(unread.printed, /^::warning /m);
  const lost = await night(t, { STAND_IN_HIVE_STEER: "lost" });
  assert.deepEqual([lost.code, lost.found.skipped, lost.found.steps[0].why, lost.installs], [0, null, STEER_LOST, [release]]);
});

test("what fails before a launch is a finding in the canary's own words, and the job ends with 0", async (t) => {
  const failed = await night(t, { STAND_IN_HIVE_STEER: "on" }, { install: () => assert.fail(PRIVATE) });
  assert.deepEqual([failed.code, failed.found.steps[0].why], [0, `Claude Code ${release} was not installed`]);
  assert.ok(!failed.printed.includes(PRIVATE));
  for (const [command, why] of [["setup", "hive setup claude did not end with 0"], ["import", "hive import transcripts did not end with 0"]]) {
    const fails = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_FAILS: command });
    assert.deepEqual([fails.code, fails.found.steps[0].why, fails.pids], [0, why, []], "a home that Hive did not set up launches nothing");
  }
  const silent = await night(t, {});
  assert.deepEqual([silent.code, silent.found.steps[0].why, silent.installs], [0, STEER_UNKNOWN, []]);
});

test("a daemon that does not end changes nothing of what the steps found, and is ended by force", async (t) => {
  const deaf = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_DAEMON_DEAF: "1" }, { ends: { daemon: { asked: 500, forced: WIDE } } });
  assert.deepEqual([deaf.code, deaf.found.steps.map((/** @type {any} */ step) => step.ok)], [0, [true, true, true, true, true]], deaf.printed);
});

test("a daemon that outlives its end by force is let go, and changes nothing of what the steps found", async (t) => {
  /** The daemons that the canary ended by force, and the end of each. @type {Promise<unknown>[]} */
  const ended = [];
  // The first ends at once. The one that launched outlives its end by force, as the canary sees it: it is let go, and ends then.
  const force = (/** @type {import("node:child_process").ChildProcess} */ child) => {
    ended.push(new Promise((done) => child.once("exit", done)));
    if (ended.length === 1) child.kill("SIGKILL");
    else setTimeout(() => child.kill("SIGKILL"), 1_500);
  };
  const daemon = {
    asked: 500,
    get forced() {
      return ended.length === 1 ? WIDE : 500;
    },
  };
  const stays = await night(t, { STAND_IN_HIVE_STEER: "on", STAND_IN_HIVE_DAEMON_DEAF: "1" }, { ends: { daemon, force }, settle: () => within(Promise.all(ended), WIDE) });
  assert.deepEqual([stays.code, stays.found.steps.map((/** @type {any} */ step) => step.ok)], [0, [true, true, true, true, true]]);
  assert.match(stays.printed, /^Hive's daemon did not end, and is let go$/m);
});

test("a re-run of a night launches nothing and says so", async (t) => {
  const { code, found, calls } = await night(t, { STAND_IN_HIVE_STEER: "on" }, { env: { GITHUB_RUN_ATTEMPT: "2" } });
  assert.deepEqual([code, found.skipped, calls], [0, "this is attempt 2 of the run, a re-run of a night, so the launched steps did not run", []]);
});

/** A stand-in of the forge with tickets that are open, which records what it was asked. */
function forgeOf(/** @type {{ number: number, body: string }[]} */ open = []) {
  /** @type {any[][]} */
  const calls = [];
  const noted = (/** @type {string} */ name) => async (/** @type {any[]} */ ...words) => {
    calls.push([name, ...words]);
    return 100;
  };
  const forge = /** @type {any} */ ({ open: async () => open.map((ticket) => ({ title: "", ...ticket })), create: noted("create"), edit: noted("edit"), comment: noted("comment"), close: noted("close") });
  return { forge, calls };
}

/** A folder with what each system left, as the job downloads it. */
function kept(/** @type {import("node:test").TestContext} */ t, /** @type {Record<string, import("./launched.mjs").Launched | string>} */ found) {
  const folder = scratch(t);
  for (const [name, one] of Object.entries(found)) {
    fs.mkdirSync(path.join(folder, launchedArtifactOf(name)));
    fs.writeFileSync(path.join(folder, launchedArtifactOf(name), LAUNCHED_FILE), typeof one === "string" ? one : JSON.stringify({ release: "2.1.354", system: name, day: "2030-01-07", ...one }));
  }
  return folder;
}
const good = { ...notRun(""), skipped: null, steps: STEPS.map((name) => ({ name, ok: true, why: null })) };
const bad = { ...good, steps: good.steps.map((step) => (step.name === "stop" ? { ...step, ok: false, why: "a process of the session runs on after the stop" } : step)), left: 2 };
const keeps = async (/** @type {string} */ folder, /** @type {string[]} */ systems, /** @type {any} */ forge) => launchedStep(folder, { MATRIX: JSON.stringify(systems.map((name) => ({ system: name }))), GITHUB_SERVER_URL: "https://example.invalid", GITHUB_REPOSITORY: "owner/name", GITHUB_RUN_ID: "1" }, { root: checkout, night: "2030-01-07", forge, print: () => {} });

test("the launched steps keep one ticket of their own: a finding opens it, a clean night closes it, and steps that did not run leave it", async (t) => {
  const first = forgeOf();
  assert.equal(await keeps(kept(t, { linux: good, windows: bad }), ["linux", "windows"], first.forge), 0);
  const [[, title, body]] = first.calls;
  assert.equal(title, "The canary: a session of Claude Code 2.1.354 that Hive launched did not go as it has to");
  assert.ok(body.startsWith(`${MARKERS.launched}\n<!-- canary: on 2.1.354 by windows -->\n`));
  for (const line of linesOf(bad)) assert.ok(body.includes(`- ${line}\n`), line);
  assert.doesNotMatch(body, /^linux:/m, "a system that went well is not named");
  const again = forgeOf([{ number: 7, body }]);
  await keeps(kept(t, { windows: bad }), ["windows"], again.forge);
  assert.deepEqual(again.calls.map(([name, number]) => [name, number]), [["edit", 7], ["comment", 7]]);
  const off = forgeOf([{ number: 7, body }]);
  await keeps(kept(t, { windows: notRun(STEER_OFF), linux: good }), ["linux", "windows"], off.forge);
  assert.deepEqual(off.calls, [], "steps that did not run say nothing of the finding");
  const clean = forgeOf([{ number: 7, body }]);
  await keeps(kept(t, { windows: good }), ["windows"], clean.forge);
  assert.deepEqual(clean.calls.map(([name, number]) => [name, number]), [["close", 7]]);
});

test("a system whose launched job left nothing to read has a ticket of its own, which holds no word of what it left, and which the next night that is read closes, steer off or on", async (t) => {
  const file = (/** @type {object} */ over) => JSON.stringify({ release: "2.1.354", system: "linux", ...good, ...over });
  let body = "";
  for (const left of [{}, { linux: PRIVATE }, { linux: file({ release: PRIVATE }) }, { linux: file({ steps: [] }) }, { linux: file({ system: "windows" }) }, { linux: file({ others: [PRIVATE] }) }]) {
    const { forge, calls } = forgeOf();
    await keeps(kept(t, left), ["linux"], forge);
    assert.equal(calls.length, 1);
    assert.equal(calls[0][1], `The canary: the launched steps on Claude Code ${release} left nothing to read`);
    body = calls[0][2];
    assert.ok(body.startsWith(`${MARKERS.unread}\n<!-- canary: on ${release} by linux -->\n`));
    assert.match(body, /took the launched steps to linux, where the job left nothing to read/);
    assert.ok(!body.includes(PRIVATE));
  }
  for (const found of [notRun(STEER_OFF), good]) {
    const { forge, calls } = forgeOf([{ number: 8, body }]);
    await keeps(kept(t, { linux: found }), ["linux"], forge);
    assert.deepEqual(calls.map(([name, number]) => [name, number]), [["close", 8]]);
  }
  const other = forgeOf([{ number: 8, body }]);
  await keeps(kept(t, { windows: notRun(STEER_OFF) }), ["windows"], other.forge);
  assert.deepEqual(other.calls, [], "a night that did not run the system says nothing of it");
  const both = launchedTicketsOf(new Map([["linux", null], ["windows", { release: "2.1.354", ...bad }]]), { release, night: "2030-01-07", link: "" });
  assert.ok(both.get("launched")?.body.includes("by windows -->") && both.get("unread")?.body.includes("by linux -->"), "each ticket names its own systems");
  assert.equal(launchedTicketsOf(new Map([["linux", null], ["windows", { release: "2.1.354", ...good }]]), { release, night: "2030-01-07", link: "" }).has("launched"), false, "a system that left nothing closes no ticket of the steps");
});

test("whatever the launched steps found, the report of the night says the same of the smoke, and does the same to its tickets", async (t) => {
  const green = { release: "2.1.358", system: "linux", standing: "new", ending: { ended: "script", step: "end", awaited: null, code: 0 }, changes: [], scrub: null, check: { passed: true, unknown: [] }, cost: { statusLine: 41_250, hive: 41_250, unpriced: false, elsewhere: 0, requests: 7 }, calls: { ran: 15, failed: [], unanswered: 0, ended: 0 }, like: release, bases: {} };
  const env = { MATRIX: '[{"system":"linux"}]', RELEASE: "2.1.358", STANDING: "new", GITHUB_SERVER_URL: "https://example.invalid", GITHUB_REPOSITORY: "owner/name", GITHUB_RUN_ID: "1" };
  const told = async (/** @type {import("./launched.mjs").Launched | string | null} */ found) => {
    const folder = scratch(t);
    fs.mkdirSync(path.join(folder, artifactOf("linux")));
    fs.writeFileSync(path.join(folder, artifactOf("linux"), "night.json"), JSON.stringify(green));
    const open = [{ number: 5, body: `${MARKERS.smoke}\n<!-- canary: on 2.1.358 by linux -->\n` }, { number: 9, body: `${MARKERS.launched}\n<!-- canary: on 2.1.358 by linux -->\n` }];
    const { forge, calls } = forgeOf(open);
    if (found !== null) await keeps(kept(t, { linux: found }), ["linux"], forgeOf(open).forge);
    /** @type {string[]} */
    const printed = [];
    await reportStep(folder, env, { root: checkout, night: "2030-01-07", forge, print: (line) => printed.push(line) });
    return { printed, calls };
  };
  const without = await told(null);
  assert.ok(without.printed.includes("linux: green") && without.printed.includes("smoke: closed #5"), without.printed.join("\n"));
  assert.ok(without.printed.some((line) => /^raise: opened/.test(line)), "an open ticket of the launched steps holds up no raise");
  assert.ok(!(/** @type {readonly string[]} */ (FINDINGS).includes("launched")));
  const fails = STEPS.map((name) => ({ ...good, steps: good.steps.map((step) => (step.name === name ? { ...step, ok: false, why: "it hung" } : step)) }));
  for (const found of [good, ...fails, { ...bad, stuck: 2 }, { ...good, others: [7] }, unready("Hive's daemon did not start or answer"), notRun(STEER_OFF), PRIVATE]) assert.deepEqual(await told(found), without);
});
