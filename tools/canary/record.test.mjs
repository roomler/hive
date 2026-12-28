// Tests of the recording of a session. Run: node --test tools/canary/*.test.mjs
// No harness and no Hive: their commands are the stand-ins of fixtures/stand-in/.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import { EventEmitter } from "node:events";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { Readable, Writable } from "node:stream";
import { fileURLToPath } from "node:url";
import { recordingFile, hookLine, callsOf, looseLine, recorder as recorderOf, ENDING, transcriptOf, FILES, wrapped, shellWord, telemetryRelay, holdsKey, clearedOfKey, sessionOf, commandEnvironment, STATUS_LINE, HEADERS_HELPER } from "./record.mjs";
import { guard, statusLineCost, SESSION_CAP } from "./session.mjs";
import { searched } from "./main.mjs";
import { benchIn } from "./bench.mjs";
import { killIfRunning } from "./fixtures/kill.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const node = process.execPath;
const recorder = path.join(here, "record.mjs");
const hive = path.join(here, "fixtures", "stand-in", "hive.mjs");
/** An invented key of an API account, in the form of none. */
const KEY = "hive-canary-invented-key-0001-abcdefghijklmnop";

/** A folder of the test, removed after it. */
const scratch = (/** @type {import("node:test").TestContext} */ t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-record-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  return folder;
};

/** The lines of a file of JSON lines, or none where it is not there. */
const linesOf = (/** @type {string} */ file) => (fs.existsSync(file) ? fs.readFileSync(file, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)) : []);
/** Whether a process still runs. */
const running = (/** @type {number} */ pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
/** A pause of the real clock, in a test that looks again after it. */
const pause = (/** @type {number} */ ms) => new Promise((done) => setTimeout(done, ms));
/** What a wait gives where what it waits for did not come within its bound. */
const NOT_WITHIN = Symbol("not within its bound");
/**
 * What a promise gives, raced against a deadline of a minute, so that no wait of a test is without
 * a bound: `NOT_WITHIN` where it gives nothing by then.
 * @template T
 * @param {Promise<T>} promise
 * @returns {Promise<T | typeof NOT_WITHIN>}
 */
async function withinAMinute(promise) {
  /** @type {NodeJS.Timeout | undefined} */
  let timer;
  const deadline = new Promise((/** @type {(value: typeof NOT_WITHIN) => void} */ done) => {
    timer = setTimeout(() => done(NOT_WITHIN), 60_000);
  });
  try {
    return await Promise.race([promise, deadline]);
  } finally {
    clearTimeout(timer);
  }
}
/** The id of the process of the stand-in of Hive that logged that it ignores SIGTERM, once it has, within a minute. */
async function deafIn(/** @type {string} */ log) {
  const until = Date.now() + 60_000;
  for (;;) {
    const pid = linesOf(log).find((line) => line.deaf)?.pid;
    if (pid !== undefined || Date.now() > until) return pid;
    await pause(50);
  }
}

test("a recording has the files that the scrubber of the test kit takes, and recording.json names its surfaces", () => {
  assert.deepEqual(FILES, ["recording.json", "hooks.jsonl", "status-line.jsonl", "stream.jsonl", "transcript.jsonl", "telemetry.jsonl"]);
  assert.deepEqual(JSON.parse(recordingFile("2.1.348", "linux")), { harness: "claude-code", surfaces: ["hook_command", "status_line", "transcript", "telemetry"], system: "linux", version: "2.1.348" });
  assert.deepEqual(JSON.parse(recordingFile("2.1.348", "windows", ["hook_command", "status_line"])).surfaces, ["hook_command", "status_line"]);
});

test("a line of hooks.jsonl holds the point, the input and the answer, or null where Hive answered nothing or no JSON", () => {
  assert.deepEqual(JSON.parse(hookLine("Stop", '{"a":1}', "")), { point: "Stop", input: { a: 1 }, answer: null });
  assert.deepEqual(JSON.parse(hookLine("PreToolUse", '{"a":1}', '{"b":2}\n')), { point: "PreToolUse", input: { a: 1 }, answer: { b: 2 } });
  assert.deepEqual(JSON.parse(hookLine("PreToolUse", '{"a":1}', "thread 'main' panicked\n")), { point: "PreToolUse", input: { a: 1 }, answer: null }, "an answer that is no JSON keeps the line of the call");
  assert.throws(() => hookLine("Stop", "no JSON", ""), "an input that is no JSON is no line");
});

test("how Hive's commands ended is counted from calls.jsonl, a failure by where, code and answer", () => {
  const lines = [
    { at: "SessionStart", code: 0, parsed: true },
    { at: "PreToolUse", code: 0, parsed: false },
    { at: "PreToolUse", code: 0, parsed: false },
    { at: "Stop", code: 2, parsed: true },
    { at: STATUS_LINE, code: null, parsed: true },
    { at: STATUS_LINE, code: 0, parsed: true },
    { at: "Stop", code: null, parsed: false, loose: true },
    { at: "Stop", code: null, parsed: false },
  ];
  const text = `${lines.map((line) => JSON.stringify(line)).join("\n")}\n{"at":"cut`;
  assert.deepEqual(callsOf(text), {
    ran: 8,
    failed: [
      { at: "PreToolUse", code: 0, parsed: false, count: 2 },
      { at: "Stop", code: 2, parsed: true, count: 1 },
      { at: STATUS_LINE, code: null, parsed: true, count: 1 },
      { at: "Stop", code: null, parsed: false, count: 1, loose: true },
      { at: "Stop", code: null, parsed: false, count: 1 },
    ],
  });
  assert.equal(looseLine("Stop"), `${JSON.stringify({ at: "Stop", code: null, parsed: false, loose: true })}\n`, "a command that the recorder let go is named loose");
  assert.deepEqual(callsOf(""), { ran: 0, failed: [] });
});

test("the transcript of a session is its one file under projects of the profile", () => {
  assert.equal(transcriptOf(["projects/x/s1.jsonl", "projects/x/s2.jsonl", "settings.json"], "s1"), "projects/x/s1.jsonl");
  assert.throws(() => transcriptOf(["projects/x/s1/subagents/s1.jsonl"], "s1"), /0 transcripts/);
  assert.throws(() => transcriptOf(["projects/x/s1.jsonl", "projects/y/s1.jsonl"], "s1"), /2 transcripts/);
  const hooks = `${JSON.stringify({ point: "UserPromptSubmit", input: { session_id: "s0" }, answer: null })}\n${JSON.stringify({ point: "SessionStart", input: { session_id: "s1" }, answer: null })}\n`;
  assert.equal(sessionOf(hooks), "s1");
  assert.equal(sessionOf(""), null);
  assert.equal(sessionOf(`${JSON.stringify({ point: "SessionStart", input: { session_id: "../s1" }, answer: null })}\n`), null, "an id that is no plain name names no file");
});

/** The settings that setup writes into a fresh profile, of an invented binary and home. */
const SETUP = {
  hooks: {
    SessionStart: [{ hooks: [{ type: "command", command: "/opt/hive/bin/hive", args: ["hook", "claude-code", "--home", "/runner/temp/canary/hive"], async: true, timeout: 5 }] }],
    Stop: [{ hooks: [{ type: "command", command: "/opt/hive/bin/hive", args: ["hook", "claude-code", "--home", "/runner/temp/canary/hive"], timeout: 5 }] }],
    SessionEnd: [{ hooks: [{ type: "command", command: "/opt/hive/bin/hive", args: ["hook", "claude-code", "--home", "/runner/temp/canary/hive"] }] }],
  },
  statusLine: { type: "command", command: "/opt/hive/bin/hive statusline --profile 0193a5b2-7c00-7abc-8def-0123456789ab --home /runner/temp/canary/hive", padding: 0 },
  env: { CLAUDE_CODE_ENABLE_TELEMETRY: "1", OTEL_LOGS_EXPORTER: "otlp", OTEL_EXPORTER_OTLP_LOGS_PROTOCOL: "http/json", OTEL_EXPORTER_OTLP_LOGS_ENDPOINT: "http://127.0.0.1:47011/telemetry/claude-code/v1/logs" },
  otelHeadersHelper: "/opt/hive/bin/hive telemetry headers --port 47011 --home /runner/temp/canary/hive",
};

test("the settings of setup are wrapped hook by hook and at the status line, and nothing else of them changes", () => {
  const recording = path.resolve("/runner/temp/canary/recording");
  const calls = path.resolve("/runner/temp/canary/calls.jsonl");
  const wrap = { node: "/opt/node/bin/node", recorder: "/checkout/tools/canary/record.mjs", recording, calls, relay: 47012 };
  const before = structuredClone(SETUP);
  const after = wrapped(SETUP, wrap);
  assert.deepEqual(SETUP, before, "the settings given stay as they were");
  for (const [point, groups] of Object.entries(SETUP.hooks)) {
    const [handler] = groups[0].hooks;
    assert.deepEqual(after.hooks[point], [{ hooks: [{ ...handler, command: wrap.node, args: [wrap.recorder, "hook", point, path.join(recording, "hooks.jsonl"), calls, "--", handler.command, ...handler.args] }] }], point);
    assert.deepEqual(Object.keys(after.hooks[point][0].hooks[0]), Object.keys(handler), "the members keep their order");
  }
  assert.equal(after.statusLine.command, `/opt/node/bin/node /checkout/tools/canary/record.mjs status-line ${shellWord(path.join(recording, "status-line.jsonl"))} ${shellWord(calls)} -- ${SETUP.statusLine.command}`);
  assert.equal(after.statusLine.padding, 0);
  assert.equal(after.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT, "http://127.0.0.1:47012/telemetry/claude-code/v1/logs");
  assert.equal(after.otelHeadersHelper, `/opt/node/bin/node /checkout/tools/canary/record.mjs pass ${shellWord(calls)} -- ${SETUP.otelHeadersHelper}`, "Hive's helper of the headers runs without the key, and a helper let go is noted with the calls");
  const rest = structuredClone(after);
  rest.hooks = SETUP.hooks;
  rest.statusLine = SETUP.statusLine;
  rest.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT = SETUP.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT;
  rest.otelHeadersHelper = SETUP.otelHeadersHelper;
  assert.deepEqual(rest, SETUP, "nothing else of the settings changes");
  const without = structuredClone(SETUP);
  delete without.env;
  assert.equal(wrapped(without, wrap).env, undefined, "settings without telemetry get none");

  const refused = (/** @type {(settings: any) => void} */ change, /** @type {RegExp} */ why) => {
    const settings = structuredClone(SETUP);
    change(settings);
    assert.throws(() => wrapped(settings, wrap), why);
  };
  refused((s) => s.hooks.Stop[0].hooks.push({ type: "command", command: "/usr/bin/logger", args: ["stop"] }), /hooks\.Stop\[0\]\.hooks\[1\] is a hook that setup does not write/);
  refused((s) => (s.hooks.Stop[0].matcher = "*"), /hooks\.Stop\[0\] is a group that setup does not write/);
  refused((s) => (s.hooks.Stop[0].hooks[0] = { type: "http", url: "http://127.0.0.1:1/hooks/claude-code" }), /a hook that setup does not write/);
  refused((s) => (s.hooks.Stop[0].hooks[0].once = true), /a hook that setup does not write/);
  refused((s) => (s.hooks.Stop[0].hooks[0].args = ["hook", "other-harness"]), /a hook that setup does not write/);
  refused((s) => (s.hooks.Stop[0].hooks[0] = { type: "command", command: "/opt/hive/bin/hive hook claude-code" }), /a hook that setup does not write/);
  refused((s) => (s.hooks = {}), /no hooks/);
  refused((s) => delete s.statusLine, /no status line of Hive/);
  refused((s) => (s.statusLine.command = "/usr/bin/printf x"), /no status line of Hive/);
  refused((s) => (s.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT = "https://collector.example/v1/logs"), /not Hive's on 127\.0\.0\.1/);
  refused((s) => (s.otelHeadersHelper = "/usr/local/bin/print-headers"), /helper of the headers of telemetry that is not Hive's/);
});

test("a word of the status line is written for the shell of the harness, bare where it may be and quoted where it must be", () => {
  assert.equal(shellWord("/opt/node/bin/node"), "/opt/node/bin/node");
  assert.equal(shellWord("C:\\hostedtoolcache\\node\\x64\\node.exe"), "C:/hostedtoolcache/node/x64/node.exe");
  assert.equal(shellWord("C:\\Program Files\\nodejs\\node.exe"), "'C:/Program Files/nodejs/node.exe'");
  assert.equal(shellWord("/tmp/it's here"), "'/tmp/it'\\''s here'");
  const sh = process.platform === "win32" ? null : "/bin/sh";
  if (sh) {
    const said = spawnSync(sh, ["-c", `printf '%s|' ${["/tmp/it's here", "a b", "$HOME", "`x`"].map(shellWord).join(" ")}`], { encoding: "utf8", timeout: 60_000, killSignal: "SIGKILL" });
    assert.equal(said.stdout, "/tmp/it's here|a b|$HOME|`x`|", "the shell reads each word back as it was");
  }
});

/**
 * Runs the recorder as the harness runs it, with an input, and says what it printed and how it
 * ended.
 * @param {string[]} words
 * @param {string} input
 * @param {Record<string, string>} env
 */
const recorded = (words, input, env) => {
  const ran = spawnSync(node, [recorder, ...words], { input, encoding: "utf8", env: { ...process.env, ...env }, timeout: 60_000, killSignal: "SIGKILL", windowsHide: true });
  assert.equal(ran.error, undefined);
  return { out: ran.stdout, code: ran.status };
};

test("the recorder passes on what Hive printed and how it ended, and records one line", (t) => {
  const folder = scratch(t);
  const [hooks, status, log, calls] = ["hooks.jsonl", "status-line.jsonl", "hive.jsonl", "calls.jsonl"].map((name) => path.join(folder, name));
  const input = JSON.stringify({ session_id: "s1", hook_event_name: "Stop", cwd: "/work" });
  const answer = '{"decision":"block","reason":"invented"}\n';
  const hook = recorded(["hook", "Stop", hooks, calls, "--", node, hive, "hook", "claude-code"], input, { STAND_IN_HIVE_ANSWER: answer, STAND_IN_HIVE_CODE: "2", STAND_IN_HIVE_LOG: log, ANTHROPIC_API_KEY: KEY });
  assert.deepEqual(hook, { out: answer, code: 2 });
  assert.deepEqual(linesOf(hooks), [{ point: "Stop", input: JSON.parse(input), answer: { decision: "block", reason: "invented" } }]);
  const quiet = recorded(["hook", "SessionStart", hooks, calls, "--", node, hive, "hook", "claude-code"], input, { STAND_IN_HIVE_LOG: log });
  assert.deepEqual(quiet, { out: "", code: 0 });
  assert.equal(linesOf(hooks)[1].answer, null);
  const state = JSON.stringify({ session_id: "s1", cost: { total_cost_usd: 0.012 } }, null, 2);
  const line = recorded(["status-line", status, calls, "--", node, hive, "statusline", "--profile", "k1"], state, { STAND_IN_HIVE_LOG: log, ANTHROPIC_API_KEY: KEY });
  assert.deepEqual(line, { out: "stand-in of Hive\n", code: 0 });
  assert.equal(fs.readFileSync(status, "utf8"), `${JSON.stringify(JSON.parse(state))}\n`, "the input of the status line is one line");
  const seen = linesOf(log);
  assert.deepEqual(seen.map((one) => [one.words[0], one.input, one.keyed]), [["hook", input.length, false], ["hook", input.length, false], ["statusline", state.length, false]], "Hive's command got the input whole, and never the key");
  assert.deepEqual(linesOf(calls), [{ at: "Stop", code: 2, parsed: true }, { at: "SessionStart", code: 0, parsed: true }, { at: STATUS_LINE, code: 0, parsed: true }], "each call says how Hive's command ended, and holds no value");
  assert.deepEqual(fs.readdirSync(folder).sort(), ["calls.jsonl", "hive.jsonl", "hooks.jsonl", "status-line.jsonl"]);
  const api = path.join(folder, "home");
  fs.mkdirSync(api);
  fs.writeFileSync(path.join(api, "api.json"), JSON.stringify({ api: 1, port: 47011, token: "invented-token", proof: "invented-proof" }));
  const helper = recorded(["pass", calls, "--", node, hive, "telemetry", "headers", "--port", "47011", "--home", api], "", { STAND_IN_HIVE_LOG: log, ANTHROPIC_API_KEY: KEY });
  assert.deepEqual(helper, { out: `${JSON.stringify({ Authorization: "Bearer invented-token" })}\n`, code: 0 }, "the helper of the headers is passed on, and records nothing");
  assert.equal(linesOf(log).at(-1).keyed, false, "without the key");
  assert.equal(linesOf(calls).length, 3, "and a helper that ended is noted nowhere");
  assert.equal(recorded(["hook", "Stop", hooks, calls, "--", path.join(folder, "no-such-program")], input, {}).code, 1, "a command that does not start ends the recorder with 1");
  assert.equal(linesOf(hooks).length, 3, "and its call is recorded with no answer");
  assert.deepEqual(linesOf(calls).at(-1), { at: "Stop", code: null, parsed: true }, "and as a command that did not start");
  const panicked = recorded(["hook", "PreToolUse", hooks, calls, "--", node, hive, "hook", "claude-code"], input, { STAND_IN_HIVE_ANSWER: "thread 'main' panicked\n", STAND_IN_HIVE_CODE: "0" });
  assert.deepEqual(panicked, { out: "thread 'main' panicked\n", code: 0 }, "an answer that is no JSON is passed on as it was");
  assert.deepEqual(linesOf(hooks).at(-1), { point: "PreToolUse", input: JSON.parse(input), answer: null }, "and the call keeps its line");
  assert.deepEqual(linesOf(calls).at(-1), { at: "PreToolUse", code: 0, parsed: false }, "which says that Hive's answer was no JSON");
  assert.deepEqual(commandEnvironment({ PATH: "/bin", anthropic_api_key: KEY, ANTHROPIC_BASE_URL: "x" }), { PATH: "/bin", ANTHROPIC_BASE_URL: "x" });
});

test("a recorder that cannot write its line still passes the command on", (t) => {
  const folder = scratch(t);
  const input = JSON.stringify({ session_id: "s1", hook_event_name: "Stop" });
  for (const file of [folder, path.join(folder, "gone", "hooks.jsonl")]) {
    const ran = recorded(["hook", "Stop", file, file, "--", node, hive, "hook", "claude-code"], input, { STAND_IN_HIVE_ANSWER: '{"continue":true}', STAND_IN_HIVE_CODE: "0" });
    assert.deepEqual(ran, { out: '{"continue":true}', code: 0 }, file);
  }
  const calls = path.join(folder, "calls.jsonl");
  const notJson = recorded(["hook", "Stop", path.join(folder, "hooks.jsonl"), calls, "--", node, hive, "hook", "claude-code"], "no JSON", { STAND_IN_HIVE_ANSWER: "plain words", STAND_IN_HIVE_CODE: "1" });
  assert.deepEqual(notJson, { out: "plain words", code: 1 }, "an input that is no JSON is passed on, and not recorded");
  assert.equal(fs.existsSync(path.join(folder, "hooks.jsonl")), false);
  assert.deepEqual(linesOf(calls), [{ at: "Stop", code: 1, parsed: false }], "though how Hive's command ended is");
});

test("the line of the status line is written before Hive's command starts, so the guard reads a cost that a cut command never printed", async (t) => {
  const folder = scratch(t);
  const [file, calls, pid] = ["status-line.jsonl", "calls.jsonl", "pid"].map((name) => path.join(folder, name));
  // A command of Hive's that never ends by itself, as one that the harness cuts when it is slow or
  // when a newer update of the status line replaces it.
  const slow = `require("fs").writeFileSync(${JSON.stringify(pid)}, String(process.pid)); setInterval(() => {}, 1000);`;
  const child = spawn(node, [recorder, "status-line", file, calls, "--", node, "-e", slow], { stdio: ["pipe", "ignore", "inherit"], windowsHide: true });
  /** @type {number | null} */
  let started = null;
  // The folder of the test, and the file of the pid with it, is removed by a hook registered
  // before this one, so the pid is kept here.
  t.after(() => {
    try {
      if (started !== null) process.kill(started);
    } catch {
      // It has ended.
    }
  });
  child.stdin.end(JSON.stringify({ cost: { total_cost_usd: 0.5 } }));
  const until = Date.now() + 60_000;
  while (!fs.existsSync(pid) && Date.now() < until) await new Promise((done) => setTimeout(done, 50));
  assert.ok(fs.existsSync(pid), "Hive's command started");
  started = Number(fs.readFileSync(pid, "utf8"));
  child.kill();
  const how = await withinAMinute(new Promise((done) => (child.exitCode === null && child.signalCode === null ? child.on("exit", done) : done(undefined))));
  assert.notEqual(how, NOT_WITHIN, "the recorder ended within a minute of SIGTERM");
  // The harness ended the recorder, and the recorder's command ended with it.
  const alive = () => {
    try {
      process.kill(/** @type {number} */ (started), 0);
      return true;
    } catch {
      return false;
    }
  };
  while (alive() && Date.now() < until) await new Promise((done) => setTimeout(done, 50));
  assert.equal(alive(), false, "Hive's command does not outlive the recorder that the harness ended");
  const reading = { statusLine: statusLineCost(fs.readFileSync(file, "utf8")), hive: null };
  assert.equal(reading.statusLine, 500_000, "the cost that the harness gave is there though the command never ended");
  assert.deepEqual(guard(reading, SESSION_CAP), { end: true, by: "status line" }, "so the guard ends the session at its cap");
  assert.equal(fs.existsSync(calls), false, "and a call that was cut says nothing of how it ended");
});

test("a recorder that the harness ends ends Hive's command first, by SIGKILL past a bound where it ignores SIGTERM, and ends only once the command has ended", async (t) => {
  const folder = scratch(t);
  const [hooks, calls, log] = ["hooks.jsonl", "calls.jsonl", "hive.jsonl"].map((name) => path.join(folder, name));
  const child = spawn(node, [recorder, "hook", "Stop", hooks, calls, "--", node, hive, "hook", "claude-code"], { env: { ...process.env, STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_DEAF: "1" }, stdio: ["pipe", "ignore", "inherit"], windowsHide: true });
  const exited = new Promise((/** @type {(how: { code: number | null, signal: string | null }) => void} */ done) => child.on("exit", (code, signal) => done({ code, signal })));
  child.stdin.end(JSON.stringify({ session_id: "s1", hook_event_name: "Stop" }));
  const pid = await deafIn(log);
  t.after(() => {
    if (pid !== undefined && running(pid)) killIfRunning(pid);
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
  });
  assert.ok(Number.isInteger(pid), "Hive's command started, and ignores SIGTERM");
  child.kill("SIGTERM");
  const how = await withinAMinute(exited);
  assert.notEqual(how, NOT_WITHIN, "the recorder ended within a minute of SIGTERM");
  const runsOn = running(/** @type {number} */ (pid));
  if (process.platform === "win32") {
    // The system ends the recorder, and the job in which Node started Hive's command ends that too.
    const until = Date.now() + 60_000;
    while (running(/** @type {number} */ (pid)) && Date.now() < until) await pause(50);
    assert.equal(running(/** @type {number} */ (pid)), false, "Hive's command does not outlive the recorder");
  } else {
    assert.deepEqual(how, { code: ENDING.SIGTERM, signal: null }, "the recorder ends with the code of the signal");
    assert.equal(runsOn, false, "only once Hive's command, which ignored SIGTERM, has ended by SIGKILL");
  }
  assert.equal(fs.existsSync(hooks), false, "a call that was cut has no line of a hook");
  assert.equal(fs.existsSync(calls), false, "and says nothing of how it ended");
});

test("a command of Hive's that does not end even when the recorder ended it by force is let go, and the recorder names it loose before it ends", async (t) => {
  const folder = scratch(t);
  const [hooks, calls, log] = ["hooks.jsonl", "calls.jsonl", "hive.jsonl"].map((name) => path.join(folder, name));
  const ends = new EventEmitter();
  /** @type {Buffer[]} */
  const printed = [];
  const output = new Writable({
    write(chunk, _, next) {
      printed.push(chunk);
      next();
    },
  });
  /** @type {(number | undefined)[]} */
  const forced = [];
  const clock = { now: () => Date.now(), after: pause };
  // The end by force is a stand-in that does nothing, as for a process that SIGKILL does not end.
  const input = Readable.from([Buffer.from(JSON.stringify({ session_id: "s1", hook_event_name: "Stop" }))]);
  const ending = recorderOf(["hook", "Stop", hooks, calls, "--", node, hive, "hook", "claude-code"], { input, output, env: { ...process.env, STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_DEAF: "1" }, ends, clock, end: { asked: 1_000, forced: 300 }, force: (child) => void forced.push(child.pid) });
  const pid = await deafIn(log);
  t.after(() => {
    if (pid !== undefined && running(pid)) killIfRunning(pid);
  });
  assert.ok(Number.isInteger(pid), "Hive's command started, and ignores SIGTERM");
  ends.emit("SIGTERM");
  ends.emit("SIGTERM");
  const ended = await withinAMinute(ending);
  assert.notEqual(ended, NOT_WITHIN, "the recorder ended within a minute of SIGTERM");
  assert.equal(ended, ENDING.SIGTERM, "the recorder ends with the code of the signal, once, whatever more come");
  if (process.platform === "win32") {
    // SIGTERM ends a process on Windows, which cannot ignore it.
    assert.equal(fs.existsSync(calls), false, "a command seen to end is named nothing");
  } else {
    assert.deepEqual(forced, [pid], "the recorder ended it by force once it outlived the bound of SIGTERM");
    assert.ok(running(/** @type {number} */ (pid)), "and let it go when that did not end it");
    assert.deepEqual(linesOf(calls), [{ at: "Stop", code: null, parsed: false, loose: true }], "the recorder named it loose");
  }
  assert.deepEqual(ends.eventNames(), [], "and listens for no signal once it has ended");
  assert.equal(fs.existsSync(hooks), false, "a call that was cut has no line of a hook");
  assert.deepEqual(printed, [], "and nothing of it is passed on");
});

test("a helper of the headers that the recorder's mode pass let go is named loose with the calls of Hive's commands, which the night reads", async (t) => {
  const folder = scratch(t);
  const [calls, log] = ["calls.jsonl", "hive.jsonl"].map((name) => path.join(folder, name));
  const ends = new EventEmitter();
  /** @type {Buffer[]} */
  const printed = [];
  const output = new Writable({
    write(chunk, _, next) {
      printed.push(chunk);
      next();
    },
  });
  /** @type {(number | undefined)[]} */
  const forced = [];
  const clock = { now: () => Date.now(), after: pause };
  // The harness gives the helper no input, and ends it where it is slow. The end by force is a
  // stand-in that does nothing, as for a process that SIGKILL does not end.
  const ending = recorderOf(["pass", calls, "--", node, hive, "telemetry", "headers", "--port", "47011"], { input: Readable.from([]), output, env: { ...process.env, STAND_IN_HIVE_LOG: log, STAND_IN_HIVE_DEAF: "1" }, ends, clock, end: { asked: 1_000, forced: 300 }, force: (child) => void forced.push(child.pid) });
  const pid = await deafIn(log);
  t.after(() => {
    if (pid !== undefined && running(pid)) killIfRunning(pid);
  });
  assert.ok(Number.isInteger(pid), "the helper started, and ignores SIGTERM");
  ends.emit("SIGTERM");
  const ended = await withinAMinute(ending);
  assert.notEqual(ended, NOT_WITHIN, "the recorder ended within a minute of SIGTERM");
  assert.equal(ended, ENDING.SIGTERM, "with the code of the signal");
  if (process.platform === "win32") {
    // SIGTERM ends a process on Windows, which cannot ignore it.
    assert.equal(fs.existsSync(calls), false, "a helper seen to end is named nothing");
  } else {
    assert.deepEqual(forced, [pid], "the recorder ended it by force once it outlived the bound of SIGTERM");
    assert.ok(running(/** @type {number} */ (pid)), "and let it go when that did not end it");
    assert.deepEqual(linesOf(calls), [{ at: HEADERS_HELPER, code: null, parsed: false, loose: true }], "the recorder named it loose with the calls");
    assert.deepEqual(callsOf(fs.readFileSync(calls, "utf8")), { ran: 1, failed: [{ at: HEADERS_HELPER, code: null, parsed: false, count: 1, loose: true }] }, "as the step of the session reads them into the night");
  }
  assert.deepEqual(printed, [], "and nothing of it is passed on");
});

test("a recording that holds the key, plainly, in hex or in base64, is removed before the session step ends", (t) => {
  const folder = scratch(t);
  const key = Buffer.from(KEY);
  const spellings = {
    plain: `{"env":"${KEY}"}`,
    capitals: KEY.toUpperCase(),
    hex: key.toString("hex").toUpperCase(),
    ...Object.fromEntries([0, 1, 2].flatMap((before) => [
      [`base64 at ${before}`, Buffer.concat([Buffer.alloc(before, 0xff), key]).toString("base64")],
      [`base64url at ${before}`, Buffer.concat([Buffer.alloc(before, 0xfb), key]).toString("base64url")],
    ])),
  };
  for (const [name, text] of Object.entries(spellings)) {
    const recording = path.join(folder, name.replace(/ /g, "-"));
    fs.mkdirSync(path.join(recording, "deeper"), { recursive: true });
    fs.writeFileSync(path.join(recording, "recording.json"), "{}");
    fs.writeFileSync(path.join(recording, "deeper", "telemetry.jsonl"), `{"line":1}\n${text}\n`);
    assert.ok(holdsKey(text, KEY), name);
    assert.deepEqual(clearedOfKey(recording, KEY), { removed: true, holding: ["deeper/telemetry.jsonl"] }, name);
    assert.equal(fs.existsSync(recording), false, `${name}: the recording is gone`);
  }
  const clean = path.join(folder, "clean");
  fs.mkdirSync(clean);
  fs.writeFileSync(path.join(clean, "hooks.jsonl"), `{"key":"${KEY.slice(0, -1)}"}\n`);
  assert.deepEqual(clearedOfKey(clean, KEY), { removed: false, holding: [] });
  assert.ok(fs.existsSync(path.join(clean, "hooks.jsonl")), "a recording without the key stays");
  assert.deepEqual(clearedOfKey(path.join(folder, "gone"), KEY), { removed: false, holding: [] });
  const main = fs.readFileSync(path.join(here, "main.mjs"), "utf8");
  const body = main.slice(main.indexOf("async function session("), main.indexOf("async function recorded("));
  assert.match(body, /\} finally \{\n(?:[^\n]*\n)*?[ \t]+const cleared = searched\(bench, key\);/, "the step of the session searches its recording in a finally, before out/session.json is written");
  // A session writes its findings into out/ through the search for the key alone, after the search
  // of its recording and of what Hive printed.
  for (const name of ["session.json", "cost.json"]) {
    for (const search of ["searched(bench, key)", "searchedSaid(bench, key, loose)"]) {
      const at = body.lastIndexOf(search);
      assert.ok(at >= 0 && at < body.indexOf(`keptOut(bench, "${name}"`), `${name} after ${search}`);
    }
    assert.ok(!body.includes(`put(bench, "${name}", out)`), `${name} is written through the search alone`);
  }
});

test("the scrub reads a recording only once its search has ended clean, from the folder that the search moved it to", (t) => {
  const folder = scratch(t);
  const bench = benchIn(path.join(folder, "canary"));
  const write = (/** @type {string} */ text) => {
    fs.mkdirSync(path.join(bench.recording, "deeper"), { recursive: true });
    fs.writeFileSync(path.join(bench.recording, "recording.json"), "{}");
    fs.writeFileSync(path.join(bench.recording, "deeper", "transcript.jsonl"), text);
  };
  write('{"clean":true}\n');
  assert.deepEqual(searched(bench, KEY), { removed: false, holding: [] });
  assert.deepEqual([fs.existsSync(bench.recording), fs.existsSync(path.join(bench.searched, "deeper", "transcript.jsonl"))], [false, true], "a clean recording is moved whole to searched");
  fs.rmSync(bench.searched, { recursive: true });
  write(`{"key":"${Buffer.from(KEY).toString("base64")}"}\n`);
  assert.deepEqual(searched(bench, KEY), { removed: true, holding: ["deeper/transcript.jsonl"] });
  assert.deepEqual([fs.existsSync(bench.recording), fs.existsSync(bench.searched)], [false, false], "one that holds the key is removed, and nothing is searched");
  // An entry that is neither a file nor a folder, as a link to a folder, ends the search unfinished.
  write('{"clean":true}\n');
  fs.mkdirSync(path.join(folder, "elsewhere"));
  fs.symlinkSync(path.join(folder, "elsewhere"), path.join(bench.recording, "linked"), "junction");
  assert.throws(() => searched(bench, KEY), /linked, which is no file and no folder, and is not searched/);
  assert.equal(fs.existsSync(bench.searched), false, "a search that did not end leaves nothing that the scrub reads");
  assert.deepEqual(searched(benchIn(path.join(folder, "none")), KEY), { removed: false, holding: [] }, "a bench with no recording has none to search");
});

test("the relay of telemetry records each export request and passes it on to Hive with its headers", async (t) => {
  const folder = scratch(t);
  const file = path.join(folder, "telemetry.jsonl");
  /** @type {{ method?: string, url?: string, authorization?: string, body: string }[]} */
  const got = [];
  const hiveServer = http.createServer((request, answer) => {
    let body = "";
    request.on("data", (chunk) => (body += chunk));
    request.on("end", () => {
      got.push({ method: request.method, url: request.url, authorization: request.headers.authorization, body });
      answer.writeHead(got.length === 3 ? 401 : 200, { "content-type": "application/json" });
      answer.end('{"partialSuccess":{}}');
    });
  });
  await new Promise((done) => hiveServer.listen(0, "127.0.0.1", () => done(undefined)));
  t.after(() => hiveServer.close());
  const port = /** @type {import("node:net").AddressInfo} */ (hiveServer.address()).port;
  const relay = await telemetryRelay({ file, forward: `http://127.0.0.1:${port}/telemetry/claude-code/v1/logs` });
  t.after(() => relay.close());
  const token = "invented-token-of-hive-0001";
  const bodies = [{ resourceLogs: [{ scopeLogs: [{ logRecords: [{ attributes: [{ key: "event.name", value: { stringValue: "user_prompt" } }] }] }] }] }, { resourceLogs: [] }];
  const post = (/** @type {string} */ body) =>
    new Promise((/** @type {(value: { status: number | undefined, body: string }) => void} */ done, fail) => {
      const request = http.request({ host: "127.0.0.1", port: relay.port, path: "/telemetry/claude-code/v1/logs", method: "POST", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" } }, (answer) => {
        let text = "";
        answer.on("data", (chunk) => (text += chunk));
        answer.on("end", () => done({ status: answer.statusCode, body: text }));
      });
      request.on("error", fail);
      request.end(body);
    });
  for (const body of bodies) assert.deepEqual(await post(JSON.stringify(body, null, 2)), { status: 200, body: '{"partialSuccess":{}}' });
  assert.deepEqual(await post("\x0a\x0bno JSON"), { status: 401, body: '{"partialSuccess":{}}' }, "Hive's answer comes back as it was");
  assert.deepEqual(got.map((one) => [one.method, one.url, one.authorization]), Array(3).fill(["POST", "/telemetry/claude-code/v1/logs", `Bearer ${token}`]));
  assert.deepEqual(got.slice(0, 2).map((one) => JSON.parse(one.body)), bodies);
  assert.deepEqual(linesOf(file), bodies, "each request that is JSON is one line, and the one that is not is no line");
  assert.ok(!fs.readFileSync(file, "utf8").includes(token), "no header is recorded");
  await assert.rejects(telemetryRelay({ file, forward: "http://collector.example:4318/v1/logs" }), /127\.0\.0\.1 alone/);
});
