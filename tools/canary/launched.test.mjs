// Tests of the launched steps of the canary. Run: node --test tools/canary/*.test.mjs
// Hive and the harness are the stand-in of fixtures/stand-in/launching.mjs, and the clock is moved by
// the waits of the steps themselves, so no test waits for real time, calls a model or needs a network.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { PROJECT } from "./bench.mjs";
import { BOUNDS, EVERY, KEYLESS, LAUNCHED_CAP, RECORD_EVERY, STEER_LOST, STEER_OFF, STEER_UNKNOWN, STEER_WHY, STEPS, TOLD, UNPLACED, UNSTORED, homeFiles, isFinding, launched, linesOf, notRun } from "./launched.mjs";
import { Launching, SESSION, decided } from "./fixtures/stand-in/launching.mjs";

const WORKSPACE = "/bench/workspace";

/**
 * Runs the steps against the stand-in, and gives what they found, the stand-in, the processes that
 * they ended by force and the time that they took on their clock. `named` are the processes that name a
 * folder of the bench, by whether the launch came, and `recorded` the times from and until which Hive's record stands.
 * @param {ConstructorParameters<typeof Launching>[0] & { bounds?: Partial<typeof BOUNDS>, over?: Partial<import("./launched.mjs").Stage>, recorded?: [number, number], named?: (launched: boolean) => import("./processes.mjs").Named[] }} [how]
 */
async function run(how = {}) {
  const hive = new Launching(how);
  let now = 0;
  /** @type {number[]} */
  const forced = [];
  const same = (/** @type {{ id: number, start: string }} */ a, /** @type {{ id: number, start: string }} */ b) => a.id === b.id && a.start === b.start;
  const found = await launched({
    ask: async (path) => hive.get(path),
    run: (words) => hive.run(words),
    recorded: () => (how.recorded && (now < how.recorded[0] || now >= how.recorded[1]) ? [] : /** @type {any[]} */ (hive.record)),
    running: (known) => known.filter((one) => hive.tree.list().some((runs) => same(one, runs))),
    end: (one) => {
      forced.push(one.id);
      if (!hive.faults.has("process-stuck")) hive.tree.end(one.role);
    },
    naming: () => [...(how.named?.(hive.state !== null) ?? []), ...hive.tree.list().filter((one) => one.role === "harness").map((one) => ({ id: one.id, line: "/bench/harness/bin/claude -p" }))],
    transcript: (id) => hive.transcript(id),
    written: () => hive.file.read(),
    workspace: WORKSPACE,
    day: "2030-01-07",
    clock: { now: () => now, after: async (ms) => void (now += ms) },
    bounds: how.bounds,
    ...how.over,
  });
  return { found, hive, forced, took: now };
}

const stepsOf = (/** @type {import("./launched.mjs").Launched} */ found) => Object.fromEntries(found.steps.map((step) => [step.name, step.ok]));
const allGood = { launch: true, prompt: true, permission: true, interrupt: true, stop: true };

test("a session is launched, prompted, answered once, interrupted and stopped by the commands of a person, and nothing of it is left", async () => {
  const { found, hive, forced } = await run();
  assert.deepEqual(found, { skipped: null, steps: STEPS.map((name) => ({ name, ok: true, why: null })), left: 0, stuck: 0, others: [], cost: 0 });
  assert.equal(isFinding(found), false);
  assert.deepEqual(hive.commands.map((words) => words.slice(0, words[0] === "steer" ? 2 : 1).join(" ")), ["steer launch", "steer prompt", "steer prompt", "answer", "steer prompt", "steer pause", "steer stop"]);
  assert.deepEqual(hive.commands[0], ["steer", "launch", WORKSPACE, "--brief", TOLD.launch, "--tier", "bulk", "--yes", "--json"]);
  assert.ok(hive.commands.filter((words) => ["prompt", "pause", "stop"].includes(words[1])).every((words) => words[2] === SESSION), "each by the id of the one session");
  assert.ok(!hive.commands.some((words) => words[0] === "steer" && ["on", "off"].includes(words[1])), "no step turns steer");
  assert.deepEqual(forced, []);
});

test("where steer is off the steps do not run, and that is no finding", async () => {
  const { found, hive } = await run({ steer: { holds: false, next: false, why: "never" } });
  assert.equal(found.skipped, STEER_OFF);
  assert.deepEqual(linesOf(found), ["steer is off, so the launched steps did not run"]);
  assert.equal(isFinding(found), false);
  assert.deepEqual(hive.commands, [], "no command of Hive's ran");
});

test("steer that is off by no word of the person is a finding, and so is steer that was on before", async () => {
  /** @type {[any, boolean, string][]} */
  const cases = [
    [{ holds: false, next: false, why: "unread" }, false, STEER_WHY.unread],
    [{ holds: false, next: false, why: "elsewhere" }, false, STEER_WHY.elsewhere],
    [{ holds: false, next: false, why: "a_private_word" }, false, STEER_WHY.other],
    [{ holds: false, next: false }, false, STEER_WHY.other],
    [{ holds: false, next: false, why: "never" }, true, STEER_LOST],
    [{ holds: false, next: false, why: "unread" }, true, STEER_LOST],
    [null, true, STEER_UNKNOWN],
  ];
  for (const [steer, was, why] of cases) {
    const { found, hive } = await run({ steer, over: { was } });
    assert.deepEqual([found.skipped, found.steps[0].ok, found.steps[0].why, isFinding(found)], [null, false, why, true], why);
    assert.deepEqual(hive.commands, [], "nothing is launched");
    assert.ok(!JSON.stringify(found).includes("a_private_word"));
  }
  const off = await run({ steer: { holds: false, next: false, why: "off" } });
  assert.deepEqual([off.found.skipped, isFinding(off.found)], [STEER_OFF, false], "what the person turned off is their word");
  const on = await run({ over: { was: true } });
  assert.deepEqual(stepsOf(on.found), allGood);
});

test("where Hive does not say how steer stands nothing is launched, and that is a finding", async () => {
  for (const steer of [null, {}, { holds: "yes" }]) {
    const { found, hive } = await run({ steer });
    assert.deepEqual(stepsOf(found), { launch: false, prompt: null, permission: null, interrupt: null, stop: null });
    assert.match(linesOf(found)[0], /^launch: failed: Hive does not say whether steer is on$/);
    assert.equal(isFinding(found), true);
    assert.deepEqual(hive.commands, []);
  }
});

const SIGNED = "the session did not start, or Hive does not name its keeper and its harness by id and start";

test("where a session of the night can have no login the steps did not run, which each night reads from what Hive did at its launch, and that is no finding", async () => {
  for (const [fault, why] of /** @type {const} */ ([["no-key", KEYLESS], ["no-handle", UNSTORED]])) {
    const { found, hive } = await run({ faults: [fault] });
    assert.deepEqual([found, isFinding(found)], [notRun(why), false], fault);
    assert.equal(hive.state, null, "Hive refused the launch");
  }
  for (const fault of ["no-account", "unlisted-account"]) {
    const { found, hive } = await run({ faults: [fault] });
    assert.deepEqual([found, isFinding(found)], [notRun(UNPLACED), false], `${fault}: an account that Hive read of the harness is none of the night's`);
    assert.deepEqual([hive.state, hive.tree.list(), hive.commands.map((words) => words[1])], ["ended", [], ["launch", "stop"]], "the session that it started is stopped, and gets no prompt");
  }
  assert.equal((await run({ faults: [] })).found.skipped, null, "with an account the same night runs the steps");
});

test("a session without a login that says so before the canary looks is no finding", async () => {
  const { found } = await run({ faults: ["no-account", "no-login"] });
  assert.deepEqual([found, isFinding(found)], [notRun(UNPLACED), false]);
  // With an account of the night the same refusal is one.
  const refused = await run({ faults: ["no-login"] });
  assert.match(refused.found.steps[0].why ?? "", /^the provider refused the request: authentication_failed/);
  assert.equal(isFinding(refused.found), true);
});

test("a decision in shadow is not taken for that of the launch, since it names no account whatever login the session has", async () => {
  const { found } = await run({ faults: ["in-shadow"] });
  assert.equal(found.skipped, null);
  assert.equal(found.steps[0].why, "the log does not hold the decision by which Hive placed the launch");
  assert.equal(isFinding(found), true);
  // Each look reads the record, so the processes of a launch that failed are known also where the record is gone by the stop.
  const stays = await run({ faults: ["in-shadow", "process-stays"], recorded: [0, 5 * EVERY] });
  assert.deepEqual([stays.found.left, stays.hive.tree.list()], [2, []]);
});

test("where the steps are skipped the keeper and the harness are known all the same, so that one which runs on is a finding, and so is a session of which Hive names neither", async () => {
  const stays = await run({ faults: ["no-account", "process-stays"] });
  assert.deepEqual(linesOf(stays.found), [UNPLACED, "2 processes of the session ran on after the stop, and the canary ended them by force"]);
  assert.equal(isFinding(stays.found), true);
  for (const faults of [["no-account", "no-record", "keeper-stays"], ["no-account", "no-record-of-harness"]]) {
    const { found, hive } = await run({ faults });
    assert.deepEqual([found.skipped, found.steps[0].why, isFinding(found)], [null, SIGNED, true], faults.join());
    assert.deepEqual([found.steps.slice(1).map((step) => step.ok), hive.state], [[null, null, null, null], "ended"], "a session without a login gets no prompt");
  }
  // A harness without a login ends soon, and its record with it.
  const soon = await run({ faults: ["no-account"], recorded: [3 * RECORD_EVERY, 5 * RECORD_EVERY] });
  assert.equal(soon.found.skipped, UNPLACED);
  const late = await run({ recorded: [BOUNDS.record - EVERY, Infinity] });
  assert.deepEqual(stepsOf(late.found), allGood, "the record has a bound of its own");
});

/** The types of a value by its keys, as far down as the two go together. @param {any} one @param {any} other @param {string} at @returns {string[]} */
function unlike(one, other, at = "") {
  const typeOf = (/** @type {any} */ value) => (Array.isArray(value) ? "list" : value === null ? "null" : typeof value);
  // What may be null is null in some events of the kind, and the kinds of a reason have keys of their own.
  if (one === null || other === null) return [];
  if (typeOf(one) !== typeOf(other)) return [`${at}: ${typeOf(one)} and ${typeOf(other)}`];
  if (typeOf(one) !== "object" || "kind" in one) return [];
  const keys = [Object.keys(one).sort().join(), Object.keys(other).sort().join()];
  return keys[0] !== keys[1] ? [`${at}: ${keys.join(" and ")}`] : Object.keys(one).flatMap((key) => unlike(one[key], other[key], `${at}.${key}`));
}

test("the stand-in says a decision of the router in the form of the golden events of the kind, whose accounts are listed, read of the harness, or none", () => {
  const text = fs.readFileSync(new URL("../../crates/hive-core/golden/placement.decided/v2.jsonl", import.meta.url), "utf8");
  const golden = text.split("\n").filter(Boolean).map((line) => JSON.parse(line).data);
  assert.ok(golden.some((data) => data.level === "advise" && data.placement.account?.kind === "listed") && golden.some((data) => data.placement.account === null));
  for (const said of [decided(null), decided({ kind: "listed", account: PROJECT.id }), decided(null, "shadow")]) {
    for (const data of golden) assert.deepEqual(unlike(said, data), []);
    for (const data of golden.filter((one) => one.placement.account?.kind === said.placement.account?.kind)) assert.deepEqual(Object.keys(said.placement.account ?? {}), Object.keys(data.placement.account ?? {}));
  }
});

test("a turn of which Hive gives no figure, has no price or counted no request ends the steps, since nothing holds them to their cap then", async () => {
  for (const [fault, why] of [
    ["cost-unread", "Hive gives no figure for what the steps cost"],
    ["cost-unpriced", "Hive has no price for a request of the steps"],
    ["cost-uncounted", "Hive counted no request of the turn"],
  ]) {
    const { found, hive } = await run({ faults: [fault] });
    assert.deepEqual([stepsOf(found), found.steps[0].why], [{ launch: false, prompt: null, permission: null, interrupt: null, stop: null }, why]);
    assert.deepEqual([hive.state, hive.commands.filter((words) => words[1] === "prompt").length, isFinding(found)], ["ended", 0, true], "no prompt follows");
  }
  // A step that failed by another rule, after which the cost is not known either.
  const both = await run({ faults: ["launch-by-agent", "cost-unread"], bounds: { turn: 5_000 } });
  assert.deepEqual([both.found.steps[1].why, both.hive.commands.some((words) => words[1] === "prompt")], ["Hive gives no figure for what the steps cost", false]);
});

/**
 * What each fault of Hive or of the harness leads to: the step that fails, its words, and the steps
 * beside it that do not go as they have to.
 * @type {[string, (typeof STEPS)[number], string, Partial<Record<(typeof STEPS)[number], boolean | null>>?][]}
 */
const FAULTS = [
  ["launch-command-refused", "launch", "hive steer launch ended with 1, and Hive refused it with 422 command_refused", { prompt: null, permission: null, interrupt: null, stop: null }],
  ["launch-command-hangs", "launch", "hive steer launch did not end within its bound, or did not start", { prompt: null, permission: null, interrupt: null, stop: null }],
  ["launch-without-session", "launch", "Hive took the launch and named no session of it", { prompt: null, permission: null, interrupt: null, stop: null }],
  ["launch-by-agent", "launch", "the log does not hold the launch once as the person's"],
  ["never-placed", "launch", "the log does not hold the decision by which Hive placed the launch"],
  ["never-starts", "launch", SIGNED, { prompt: false, permission: false, interrupt: false }],
  ["launch-not-in-file", "launch", "the harness's own file does not hold the brief once"],
  ["launch-hangs", "launch", "the turn did not end once, or Hive does not say so", { prompt: false, permission: false }],
  ["launch-ends-session", "launch", "the session ended before its first turn did", { prompt: false, permission: false, interrupt: false, stop: false }],
  ["launch-without-process", "launch", "the keeper or the harness of the session does not run", { interrupt: false }],
  ["launch-without-keeper", "launch", "the keeper or the harness of the session does not run", { interrupt: false }],
  ["launch-without-harness", "launch", "the keeper or the harness of the session does not run", { interrupt: false }],
  ["no-record-of-harness", "launch", SIGNED, { interrupt: false }],
  ["no-record", "launch", SIGNED, { interrupt: false }],
  ["starts-twice", "launch", "the session did not start once"],
  ["launch-twice-in-file", "launch", "the harness's own file does not hold the brief once"],
  ["turn-ends-twice", "launch", "the turn did not end once, or Hive does not say so", { prompt: false, permission: false, interrupt: false }],
  ["never-idle", "launch", "Hive does not say that the session waits for a prompt", { prompt: false, permission: false, interrupt: false }],
  ["prompt-command-refused", "prompt", "hive steer prompt ended with 1, and Hive refused it with 422 command_refused", { permission: false, interrupt: false }],
  ["prompt-command-hangs", "prompt", "hive steer prompt did not end within its bound, or did not start", { permission: false, interrupt: false }],
  ["prompt-by-agent", "prompt", "the log does not hold the prompt once as the person's"],
  ["interrupt-by-agent", "interrupt", "the log does not hold the prompt once as the person's"],
  ["prompt-twice", "prompt", "the log does not hold the prompt once as the person's"],
  ["prompt-twice-in-file", "prompt", "the harness's own file does not hold the prompt once"],
  ["prompt-not-in-file", "prompt", "the harness's own file does not hold the prompt once"],
  ["prompt-hangs", "prompt", "the turn did not end once, or Hive does not say so", { permission: false }],
  ["prompt-ends-session", "prompt", "the session ended by itself", { permission: false, interrupt: false, stop: false }],
  ["prompt-unshown", "prompt", "Hive does not show the prompt as the person's in the conversation"],
  ["written-before", "permission", "the file of the step was there before it"],
  ["not-asked", "permission", "the file was written and nobody was asked"],
  ["turn-without-question", "permission", "the turn ended and nobody was asked"],
  ["permission-hangs", "permission", "Hive shows no question of permission of the session"],
  ["permission-ends-session", "permission", "the session ended by itself", { interrupt: false, stop: false }],
  ["other-call", "permission", "the question that Hive shows is not that of the one call that the step asks for, so the canary answered nothing"],
  ["question-cut", "permission", "the question that Hive shows is not that of the one call that the step asks for, so the canary answered nothing"],
  ["two-questions", "permission", "the question that Hive shows is not that of the one call that the step asks for, so the canary answered nothing"],
  ["written-early", "permission", "the file was written before the permission was given"],
  ["answer-command-refused", "permission", "hive answer ended with 1, and Hive refused it with 422 command_refused"],
  ["answer-command-hangs", "permission", "hive answer did not end within its bound, or did not start"],
  ["answer-lost", "permission", "Hive does not say that the person's answer reached the session"],
  ["answered-by-rule", "permission", "Hive does not say that the person's answer reached the session"],
  ["answered-twice", "permission", "the log does not hold one question of permission and one answer of the person"],
  ["file-of-another-word", "permission", "the file of the step does not hold its word"],
  ["result-of-error", "permission", "the harness's own file does not hold one result of the call, and that without an error"],
  ["result-of-another-call", "permission", "the harness's own file does not hold one result of the call, and that without an error"],
  ["result-twice", "permission", "the harness's own file does not hold one result of the call, and that without an error"],
  ["turn-goes-on", "permission", "the turn did not end once, or Hive does not say so"],
  ["asks-again", "permission", "the session asked for a permission again after the answer"],
  ["pause-command-refused", "interrupt", "hive steer pause ended with 1, and Hive refused it with 422 command_refused"],
  ["pause-command-hangs", "interrupt", "hive steer pause did not end within its bound, or did not start"],
  ["turn-too-fast", "interrupt", "the turn ended before the canary could interrupt it"],
  ["pause-by-agent", "interrupt", "the log does not hold the interrupt once as the person's"],
  ["pause-ignored", "interrupt", "the turn did not end once, or Hive does not say so"],
  ["pause-as-finished", "interrupt", "the log does not say that the turn was interrupted"],
  ["pause-not-in-file", "interrupt", "the harness's own file does not hold the interrupt"],
  ["pause-kills", "interrupt", "the keeper or the harness of the session does not run after the interrupt"],
  ["pause-ends-session", "interrupt", "the interrupt ended the session", { stop: false }],
  ["stop-command-refused", "stop", "hive steer stop ended with 1, and Hive refused it with 422 command_refused"],
  ["stop-command-hangs", "stop", "hive steer stop did not end within its bound, or did not start"],
  ["stop-stays", "stop", "Hive does not say that the session ended"],
  ["end-crashed", "stop", "the log does not hold one end of the session as a stop of the person"],
  ["end-by-nobody", "stop", "the log does not hold one end of the session as a stop of the person"],
  ["ends-twice", "stop", "the log does not hold one end of the session as a stop of the person"],
  ["process-stays", "stop", "the keeper or the harness of the session runs on after the stop"],
  ["keeper-stays", "stop", "the keeper or the harness of the session runs on after the stop"],
];

test("each way in which a step fails is named by the rule that does not hold, and the steps after it are tried where they can be", async (t) => {
  for (const [fault, name, words, beside] of FAULTS) {
    await t.test(fault, async () => {
      const { found, hive, took } = await run({ faults: [fault] });
      assert.deepEqual(stepsOf(found), { ...allGood, [name]: false, ...beside }, linesOf(found).join("\n"));
      assert.equal(found.steps.find((step) => step.name === name)?.why, words);
      assert.equal(isFinding(found), true);
      assert.deepEqual(hive.tree.list(), [], "nothing of the session runs on");
      assert.ok(took <= BOUNDS.whole + 2 * BOUNDS.stop, `the steps took ${took} ms of their clock`);
      assert.ok(!linesOf(found).join("\n").includes("a_private_word"), "no word of Hive's refusal is written down");
    });
  }
});

test("what is no fault of the session ends no step: a try that the harness sent again, a refusal from before the step, what others ask, and another call of the turn", async () => {
  for (const fault of ["tried-again", "refused-before", "others-ask", "another-call"]) {
    const { found, hive } = await run({ faults: [fault] });
    assert.deepEqual(stepsOf(found), allGood, `${fault}: ${linesOf(found).join("\n")}`);
    assert.ok(hive.faults.has(fault));
  }
});

test("a step that cannot be tried says why, and a turn that a step left open is the one that the interrupt ends", async () => {
  const none = await run({ faults: ["launch-command-refused"] });
  assert.deepEqual(none.found.steps.slice(1).map((step) => step.why), Array(4).fill("not tried: no session was launched"));
  assert.deepEqual(none.hive.commands.at(-1), ["steer", "stop", "--all", "--yes"], "a launch that Hive may have taken is stopped all the same");
  const open = await run({ faults: ["prompt-hangs"] });
  assert.equal(open.found.steps[2].why, "the session is still in the turn of an earlier step, so it takes no prompt");
  assert.equal(open.hive.commands.filter((words) => words[1] === "prompt").length, 1, "the interrupt sends no prompt into an open turn");
});

test("a question that is not that of the one call is answered by nobody", async () => {
  for (const fault of ["other-call", "question-cut", "two-questions", "written-early"]) {
    const { hive } = await run({ faults: [fault] });
    assert.ok(!hive.commands.some((words) => words[0] === "answer"), fault);
  }
  const again = await run({ faults: ["asks-again"] });
  assert.equal(again.hive.commands.filter((words) => words[0] === "answer").length, 1, "the first is answered, and the second is not");
});

test("a request that the provider refused ends the steps with its plain words, and the session is stopped", async () => {
  for (const [at, name] of ["launch", "prompt", "permission", "interrupt"].entries()) {
    const { found, hive } = await run({ faults: [`${name}-billing`] });
    assert.equal(found.steps[at].why, "the provider refused the request: billing_error. The account of the canary's key has no credit left: add credit to it.", name);
    assert.deepEqual(found.steps.map((step) => step.ok), STEPS.map((_, i) => (i < at ? true : i === at ? false : null)), name);
    assert.ok(found.steps.slice(at + 1).every((step) => step.why === "not tried: the steps ended before it"), name);
    assert.deepEqual([hive.state, hive.tree.list(), found.left], ["ended", [], 0], name);
  }
});

test("the steps end at their cap, by what Hive filed under any project, and the session is stopped", async () => {
  const below = await run({ money: LAUNCHED_CAP - 1 });
  assert.deepEqual(stepsOf(below.found), allGood);
  assert.equal(below.found.cost, LAUNCHED_CAP - 1);
  const { found, hive } = await run({ money: LAUNCHED_CAP });
  assert.equal(found.steps[0].why, "the steps reached their cap of 100000 micro-dollars");
  assert.deepEqual(stepsOf(found), { launch: false, prompt: null, permission: null, interrupt: null, stop: null });
  assert.deepEqual([found.cost, hive.state, hive.tree.list()], [LAUNCHED_CAP, "ended", []]);
});

test("what Hive's record names and runs on after the stop is ended, and is a finding, and so is what does not end even so", async () => {
  const stays = await run({ faults: ["process-stays"] });
  assert.deepEqual([stays.found.left, stays.found.stuck, stays.found.others, stays.forced.sort()], [2, 0, [], [101, 102]], "the record went with the session, and was read before");
  assert.match(linesOf(stays.found).join("\n"), /^2 processes of the session ran on after the stop, and the canary ended them by force$/m);
  const keeper = await run({ faults: ["keeper-stays"] });
  assert.deepEqual([keeper.found.left, keeper.found.stuck, keeper.forced], [1, 0, [101]], "a keeper names no folder of the bench, and is known by the record");
  const stuck = await run({ faults: ["process-stuck"] });
  assert.deepEqual([stuck.found.left, stuck.found.stuck], [2, 2]);
  assert.match(linesOf(stuck.found).join("\n"), /^2 of what the session started may still run$/m);
  assert.equal(isFinding(stuck.found), true);
});

test("a process that Hive's record does not name is ended by nobody, whatever its command line says", async () => {
  const shell = { id: 7, line: "bash -c node tools/canary/main.mjs launched /bench/" };
  const editor = { id: 8, line: "an-editor /bench/hive/accounts.toml" };
  const was = await run({ named: () => [shell] });
  assert.deepEqual([stepsOf(was.found), was.found.others, was.forced], [allGood, [], []], "what was there before the launch is none of the session's");
  const came = await run({ named: (launched) => (launched ? [shell, editor] : [shell]) });
  assert.deepEqual([stepsOf(came.found), came.found.others, came.forced, came.found.left], [{ ...allGood, stop: false }, [8], [], 0]);
  assert.equal(came.found.steps[4].why, "a process that names a folder of the bench, and that Hive does not name, runs on after the stop");
  assert.equal(linesOf(came.found).at(-1), "what names a folder of the bench, and is not named by Hive, runs on, and the canary ended none of it: the process 8");
  assert.ok(!JSON.stringify(came.found).includes("an-editor"), "its command line is written nowhere");
  assert.equal(isFinding({ ...notRun(STEER_OFF), others: [8] }), true);
  // The system gave the shell's id to another process after the baseline.
  const again = await run({ named: (launched) => [launched ? { ...editor, id: 7 } : shell] });
  assert.deepEqual(again.found.others, [7]);
  // A harness of which Hive's record holds no start is not known, so it is named and runs on.
  const unknown = await run({ faults: ["no-record", "process-stays"] });
  assert.deepEqual([unknown.found.others, unknown.found.left, unknown.forced], [[102], 0, []]);
});

test("the bound of all the steps ends them, whatever the bound of a step says", async () => {
  const { found, took, hive } = await run({ faults: ["prompt-hangs"], bounds: { whole: 60_000 } });
  assert.match(found.steps[1].why ?? "", /^the turn did not end once, or Hive does not say so, and the bound of all the steps was reached$/);
  assert.deepEqual(stepsOf(found), { launch: true, prompt: false, permission: null, interrupt: null, stop: null });
  assert.ok(took <= 60_000 + 3 * EVERY, `${took}`);
  assert.equal(hive.state, "ended");
});

test("no fault of the canary or of what it asks leaves the steps as an error, and no word of it is written down", async () => {
  const fails = () => {
    throw new Error("a_private_word");
  };
  for (const over of [{ ask: async () => fails() }, { recorded: fails }, { running: fails }, { naming: fails }, { transcript: fails }, { written: fails }, { run: fails }, { clock: { now: () => 0, after: async () => fails() } }, { clock: { now: fails, after: async () => {} } }]) {
    const { found } = await run({ over });
    assert.equal(isFinding(found), true, Object.keys(over)[0]);
    assert.ok(!JSON.stringify(found).includes("a_private_word"), Object.keys(over)[0]);
  }
});

test("the home of the night declares its workspace, one account that pays by a key which the file does not hold, the cap as a budget of both, and the level at which Hive launches under one", () => {
  const files = new Map(homeFiles("C:\\bench\\workspace", "C:\\bench\\profile").map(({ path, text }) => [path, text]));
  assert.deepEqual([...files.keys()], ["projects/hive/project.toml", "accounts.toml", "rules.toml"]);
  const project = files.get("projects/hive/project.toml") ?? "";
  const accounts = files.get("accounts.toml") ?? "";
  assert.ok(project.includes(`id = "${PROJECT.id}"`) && project.includes("path = 'C:/bench/workspace'"));
  assert.match(project, /^\[limits\]\nbudget_per_day_usd = 0\.1$/m);
  assert.match(accounts, /^kind = "api"\nkey = "vault:anthropic\/canary"\nbudget_per_day_usd = 0\.1$/m);
  assert.match(accounts, /^ {2}config_dir = 'C:\/bench\/profile'$/m, "the profile of the bench and no other");
  assert.doesNotMatch(accounts, /subscription/);
  assert.equal(files.get("rules.toml"), '[router]\nlevel = "advise"\n');
  assert.equal(LAUNCHED_CAP, 100_000);
});
