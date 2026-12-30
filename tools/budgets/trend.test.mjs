// Tests of the trend of the performance budgets, and of the record that keeps it. No forge and no
// runner: the reports, the history and the comments are given.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { linesOf, NIGHTS } from "../nightly/history.mjs";
import { SYSTEMS } from "../nightly/plan.mjs";
import { record, UNJUDGED } from "../nightly/record.mjs";
import { markerOf } from "../nightly/tickets.mjs";
import { acceptsOf, judgeNight, judgeNights, nightsOf, tableOf, trendOf } from "./trend.mjs";

const NIGHT = { night: "2027-03-20", run: "https://forge.example/runs/20", commit: "0123abc" };
const SYSTEM = "linux-x86_64";
const IMAGE = "ubuntu24-20270301.1";

/** A report of nextest with one test that passed, its seconds, and the lines that it printed. */
const reportOf = (binary, test, seconds, lines = []) =>
  `<testsuites><testsuite name="${binary}"><testcase name="${test}" classname="${binary}" time="${seconds}"><system-out>${lines.join("\n")}</system-out></testcase></testsuite></testsuites>`;
const line = (budget, measure, value, more = {}) => `hive-budget ${JSON.stringify({ budget, measure, unit: "ms", value, ...more })}`;

/** The lines of a measure on the nights before, one a night, each as the record wrote it. */
const pastOf = (budget, measure, values, more = {}) =>
  values.map((value, n) => ({ night: `2027-03-${String(n + 1).padStart(2, "0")}`, budget, measure, unit: "ms", value, verdict: "held", image: IMAGE, ...more }));
const steady = [100, 102, 98, 101, 99, 100, 103];
/** The same with one more night, which was worse. */
const worse = (budget, measure, values, more = {}) => [...pastOf(budget, measure, values, more), { ...pastOf(budget, measure, [150], more)[0], night: "2027-03-19", verdict: "once" }];
const measure = (budget, name, value, more = {}) => ({ ticket: "budgets", budget, measure: name, unit: "ms", better: "lower", judged: true, value, tries: 5, ...more });

test("the measures of a night come from the reports beside each result, the median of the tries of the budgets", () => {
  const files = new Map([
    [path.join("in", "budgets-linux-x86_64-1.xml"), reportOf("hive::load", "load::a_thousand_hooks", 61, [line("hook.load", "answers.p99", 150)])],
    [path.join("in", "budgets-linux-x86_64-2.xml"), reportOf("hive::load", "load::a_thousand_hooks", 63, [line("hook.load", "answers.p99", 170)])],
    [path.join("in", "budgets-linux-x86_64-3.xml"), reportOf("hive::load", "load::a_thousand_hooks", 62, [line("hook.load", "answers.p99", 160)])],
    [path.join("in", "soak-linux-x86_64.xml"), reportOf("hive::soak", "soak::a_simulated_week", 900)],
  ]);
  const results = [
    { lane: "budgets", system: SYSTEM, image: IMAGE, cpu: "AMD EPYC 7763", reports: ["budgets-linux-x86_64-1.xml", "budgets-linux-x86_64-2.xml", "budgets-linux-x86_64-3.xml"], folder: "in" },
    { lane: "soak", system: SYSTEM, image: IMAGE, reports: ["soak-linux-x86_64.xml"], folder: "in" },
    { lane: "tests", system: SYSTEM, reports: ["tests-linux-x86_64.xml"], folder: "in" },
  ];
  const nights = nightsOf(results, (file) => files.get(file) ?? assert.fail(`${file} was read`));
  const night = nights.get(SYSTEM);
  assert.equal(night?.image, IMAGE);
  assert.equal(night?.cpu, "AMD EPYC 7763");
  assert.deepEqual(
    night?.measures.map((m) => [m.ticket, m.budget, m.measure, m.value, m.tries]),
    [
      ["budgets", "hook.load", "answers.p99", 160, 3],
      ["budgets", "hive::load/load::a_thousand_hooks", "seconds", 62, 3],
      ["soak", "hive::soak/soak::a_simulated_week", "seconds", 900, 1],
    ],
  );
});

test("a measure that regresses fails the ticket of its lane with a line that stays the same from night to night", () => {
  const past = [...worse("hook.load", "answers.p99", steady), ...pastOf("hook.load", "answers.p50", steady)];
  const { lines, failures } = judgeNight({ ...NIGHT, system: SYSTEM, image: IMAGE }, [measure("hook.load", "answers.p99", 150), measure("hook.load", "answers.p50", 101)], past, []);
  assert.deepEqual(Object.fromEntries(failures), { budgets: [`${SYSTEM}: hook.load answers.p99 regressed`] });
  assert.deepEqual(lines[0], { ...NIGHT, image: IMAGE, cpu: null, budget: "hook.load", measure: "answers.p99", unit: "ms", value: 150, tries: 5, verdict: "regressed", median: 100, deviation: 1, limit: 120 });
  assert.equal(lines[1].verdict, "held");
  const again = judgeNight({ ...NIGHT, night: "2027-03-21", system: SYSTEM, image: IMAGE }, [measure("hook.load", "answers.p99", 170)], [...past, lines[0]], []);
  assert.deepEqual(again.failures, failures, "a night that regresses by more names the same failure, so that the ticket gets no comment");
});

/** The nights of systems that each measured one value of `answers.p99`. */
const nightOn = (values, cpu = null) => new Map(Object.entries(values).map(([system, value]) => [system, { image: IMAGE, cpu, measures: [measure("hook.load", "answers.p99", value)] }]));
/** The verdict of each system. */
const verdictsOf = (judged) => Object.fromEntries([...judged].map(([system, { lines }]) => [system, lines[0].verdict]));
const failing = (judged) => [...judged.values()].flatMap(({ failures }) => [...failures.values()].flat());

test("a measure that a night has for the first time is learning, and a night that lacks it is judged by the rest", () => {
  const soak = (name, value, more = {}) => measure("soak.week", name, value, { ticket: "soak", tries: 1, ...more });
  const before = pastOf("soak.week", "resident.last", steady);
  const judge = (measures, past) => judgeNights(NIGHT, new Map([[SYSTEM, { image: IMAGE, cpu: null, measures }]]), new Map([[SYSTEM, past]]), []).get(SYSTEM);
  const verdicts = (night) => night?.lines.map((l) => [l.measure, l.verdict]);
  // The first night that has it, beside a measure that the nights before had, and its context.
  const first = judge([soak("resident.last", 101), soak("resident.started", 500), soak("seconds.started", 9, { judged: false })], before);
  assert.deepEqual(verdicts(first), [["resident.last", "held"], ["resident.started", "learning"], ["seconds.started", "context"]]);
  assert.equal(first?.failures.size, 0);
  // A later night without it, as of an older branch, writes no line of it and judges the rest.
  const past = [...before, ...(first?.lines ?? [])];
  const without = judge([soak("resident.last", 150)], past);
  assert.deepEqual(verdicts(without), [["resident.last", "once"]]);
  assert.equal(without?.failures.size, 0);
  // Its window goes on over that night, and judges it once it holds enough nights.
  const learned = [...past, ...(without?.lines ?? []), ...pastOf("soak.week", "resident.started", [510, 505, 495, 500])];
  assert.deepEqual(verdicts(judge([soak("resident.started", 700)], learned)), [["resident.started", "once"]]);
});

test("a measure that is worse on one system in one night fails nothing, on three systems it regresses at once", () => {
  const pasts = new Map(SYSTEMS.map((system) => [system, pastOf("hook.load", "answers.p99", steady)]));
  const [a, b, c, d] = SYSTEMS;
  const two = judgeNights(NIGHT, nightOn({ [a]: 150, [b]: 150, [c]: 100, [d]: 100 }), pasts, []);
  assert.deepEqual(verdictsOf(two), { [a]: "once", [b]: "once", [c]: "held", [d]: "held" });
  assert.deepEqual(failing(two), []);
  const three = judgeNights(NIGHT, nightOn({ [a]: 150, [b]: 150, [c]: 100, [d]: 150 }), pasts, []);
  assert.deepEqual(verdictsOf(three), { [a]: "regressed", [b]: "regressed", [c]: "held", [d]: "regressed" });
  assert.deepEqual(failing(three), [a, b, d].map((system) => `${system}: hook.load answers.p99 regressed`));
  const learning = new Map([...pasts, [d, []]]);
  assert.deepEqual(failing(judgeNights(NIGHT, nightOn({ [a]: 150, [b]: 150, [d]: 150 }), learning, [])), [], "a system that learns is none of the three");
});

test("from its fifth worse night on a measure is a step, said with its first night in a line that stays the same", () => {
  let past = pastOf("hook.load", "answers.p99", steady);
  const said = [];
  for (let day = 20; day < 27; day += 1) {
    const judged = judgeNights({ ...NIGHT, night: `2027-03-${day}` }, nightOn({ [SYSTEM]: 150 + day }), new Map([[SYSTEM, past]]), []);
    said.push(failing(judged)[0] ?? null);
    past = [...past, ...(judged.get(SYSTEM)?.lines ?? [])];
  }
  const regressed = `${SYSTEM}: hook.load answers.p99 regressed`;
  const step = `${SYSTEM}: hook.load answers.p99 is a step since 2027-03-20`;
  assert.deepEqual(said, [null, regressed, regressed, regressed, step, step, step]);
  const accepts = acceptsOf([{ body: `accept: ${SYSTEM} hook.load answers.p99: it is wanted`, at: "2027-03-26T12:00:00Z", member: true }]);
  const accepted = judgeNights({ ...NIGHT, night: "2027-03-27" }, nightOn({ [SYSTEM]: 170 }), new Map([[SYSTEM, past]]), accepts);
  assert.deepEqual(verdictsOf(accepted), { [SYSTEM]: "accepted" });
  assert.deepEqual(failing(accepted), []);
});

test("a night on a slower processor is judged against the nights on that one", () => {
  const past = [...pastOf("hook.load", "answers.p99", steady, { cpu: "fast" }), ...pastOf("hook.load", "answers.p99", [150, 151, 149, 150, 152], { cpu: "slow" })];
  const verdict = (cpu) => verdictsOf(judgeNights(NIGHT, nightOn({ [SYSTEM]: 155 }, cpu), new Map([[SYSTEM, past]]), []))[SYSTEM];
  assert.equal(verdict("slow"), "held");
  assert.equal(verdict("fast"), "once");
  assert.equal(judgeNights(NIGHT, nightOn({ [SYSTEM]: 155 }, "slow"), new Map([[SYSTEM, past]]), []).get(SYSTEM)?.lines[0].cpu, "slow", "the line keeps it for the nights after");
});

test("a system that is slow by its processor alone is none of the three that make a measure regress at once", () => {
  const [a, b, c] = SYSTEMS;
  const steadily = pastOf("hook.load", "answers.p99", steady, { cpu: "fast" });
  const pasts = new Map([[a, [...steadily, ...pastOf("hook.load", "answers.p99", [150, 151, 149, 150, 152], { cpu: "slow" })]], [b, steadily], [c, steadily]]);
  const judged = judgeNights(NIGHT, nightOn({ [a]: 155, [b]: 150, [c]: 150 }, "slow"), pasts, []);
  assert.deepEqual(verdictsOf(judged), { [a]: "held", [b]: "once", [c]: "once" });
});

test("a slower processor that comes now and then gets a window of its own, and fails nothing on the way", () => {
  /** @type {any[]} */
  let past = [];
  const verdicts = [];
  for (let n = 0; n < 40; n += 1) {
    const slow = n % 3 === 2;
    const judged = judgeNights({ ...NIGHT, night: `night ${n}` }, nightOn({ [SYSTEM]: slow ? 150 : 100 }, slow ? "slow" : "fast"), new Map([[SYSTEM, past]]), []);
    assert.deepEqual(failing(judged), [], `night ${n}`);
    past = [...past, ...(judged.get(SYSTEM)?.lines ?? [])];
    if (slow) verdicts.push(past.at(-1).verdict);
  }
  assert.deepEqual(verdicts.slice(0, 6), ["learning", "once", "once", "once", "once", "held"]);
  assert.ok(verdicts.slice(6).every((verdict) => verdict === "held"), verdicts.join(", "));
  const slower = judgeNights(NIGHT, nightOn({ [SYSTEM]: 200 }, "slow"), new Map([[SYSTEM, past]]), []);
  assert.deepEqual(verdictsOf(slower), { [SYSTEM]: "once" }, "what is worse on it is still seen");
});

test("a step names the two processors where it began with another one", () => {
  let past = pastOf("hook.load", "answers.p99", steady, { cpu: "fast" });
  const said = [];
  for (let day = 20; day < 26; day += 1) {
    const judged = judgeNights({ ...NIGHT, night: `2027-03-${day}` }, nightOn({ [SYSTEM]: 150 }, "slow"), new Map([[SYSTEM, past]]), []);
    said.push(failing(judged)[0] ?? null);
    past = [...past, ...(judged.get(SYSTEM)?.lines ?? [])];
  }
  const regressed = `${SYSTEM}: hook.load answers.p99 regressed, on slow after fast`;
  const step = `${SYSTEM}: hook.load answers.p99 is a step since 2027-03-20, on slow after fast`;
  assert.deepEqual(said, [null, regressed, regressed, regressed, step, step]);
});

test("a regression names a new image of the runner, or a floor of the machine that moved with it", () => {
  const past = [...worse("hook.load", "answers.p99", steady), ...pastOf("hook.load", "floor.p50", [1, 1, 1, 1, 1, 1, 1], { verdict: "context" })];
  const night = (image, floor) => [measure("hook.load", "answers.p99", 150), measure("hook.load", "floor.p50", floor, { judged: false })];
  const failure = (image, floor) => judgeNight({ ...NIGHT, system: SYSTEM, image }, night(image, floor), past, []).failures.get("budgets");
  assert.deepEqual(failure(IMAGE, 1.1), [`${SYSTEM}: hook.load answers.p99 regressed`]);
  assert.deepEqual(failure("ubuntu24-20270315.2", 1.1), [`${SYSTEM}: hook.load answers.p99 regressed, on the new image ubuntu24-20270315.2`]);
  assert.deepEqual(failure(IMAGE, 1.5), [`${SYSTEM}: hook.load answers.p99 regressed, as its floor.p50 moved too`]);
  assert.deepEqual(failure(null, 1), [`${SYSTEM}: hook.load answers.p99 regressed`], "a machine that names no image names no new one");
});

test("a member accepts a regression from the night on which it began, and the next night that regresses is written as accepted", () => {
  const regressed = { ...pastOf("hook.load", "answers.p99", [150])[0], night: "2027-03-19", verdict: "regressed" };
  const past = [...pastOf("hook.load", "answers.p99", steady), regressed];
  const comments = [
    { body: "accept: linux-x86_64 hook.load answers.p99: the checkpoint moved, and each answer waits on it", at: "2027-03-19T09:00:00Z", member: true },
    { body: "accept: linux-x86_64 hook.load answers.p50: a reason", at: "2027-03-19T09:00:00Z", member: false },
    { body: "accept: linux-x86_64 hook.load answers.p90: an old reason", at: "2027-03-02T09:00:00Z", member: true },
  ];
  const accepts = acceptsOf(comments);
  assert.deepEqual(
    accepts.map((a) => a.measure),
    ["answers.p99", "answers.p90"],
    "a comment of one who is no member accepts nothing",
  );
  const judged = judgeNight({ ...NIGHT, system: SYSTEM, image: IMAGE }, [measure("hook.load", "answers.p99", 152)], past, accepts);
  assert.equal(judged.lines[0].verdict, "accepted");
  assert.equal(judged.failures.size, 0);
  const tooEarly = [...pastOf("hook.load", "answers.p90", steady), { ...regressed, measure: "answers.p90" }];
  assert.equal(judgeNight({ ...NIGHT, system: SYSTEM, image: IMAGE }, [measure("hook.load", "answers.p90", 152)], tooEarly, accepts).lines[0].verdict, "regressed", "a comment from before the regression began accepts none of it");
  const first = judgeNight({ ...NIGHT, system: SYSTEM, image: IMAGE }, [measure("hook.load", "answers.p99", 152)], worse("hook.load", "answers.p99", steady), accepts);
  assert.equal(first.lines[0].verdict, "accepted", "the row begins with the night that was worse once");
  const otherSystem = judgeNight({ ...NIGHT, system: "macos-arm64", image: IMAGE }, [measure("hook.load", "answers.p99", 152)], past, accepts);
  assert.equal(otherSystem.lines[0].verdict, "regressed", "an acceptance names its system");
});

test("the summary names each measure that moved, and counts the verdicts of the rest", () => {
  const trends = new Map([
    [SYSTEM, [
      { budget: "hook.load", measure: "answers.p99", unit: "ms", value: 150.123456, median: 100, limit: 120, verdict: "regressed" },
      { budget: "hook.load", measure: "answers.p90", unit: "ms", value: 130, median: 90, limit: 108, verdict: "once" },
      { budget: "hook.load", measure: "answers.p50", unit: "ms", value: 10, verdict: "held" },
      { budget: "hook.load", measure: "floor.p50", unit: "ms", value: 1, verdict: "context" },
    ]],
  ]);
  assert.deepEqual(tableOf(trends), [
    "The budgets: 1 context, 1 held, 1 once, 1 regressed.",
    "",
    "| system | budget | measure | value | median | limit | verdict |",
    "|---|---|---|---|---|---|---|",
    `| ${SYSTEM} | hook.load | answers.p99 | 150.1 ms | 100 | 120 | regressed |`,
    `| ${SYSTEM} | hook.load | answers.p90 | 130 ms | 90 | 108 | once |`,
  ]);
  assert.deepEqual(tableOf(new Map()), ["The budgets: no measure."]);
});

test("a slow query seeded on a branch regresses the soak on the second night", async (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-trend-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  const test = "soak::a_simulated_week_is_taken";
  for (const system of SYSTEMS) {
    const seconds = system === SYSTEM ? 1800 : 600;
    fs.writeFileSync(path.join(folder, `soak-${system}.xml`), reportOf("hive::soak", test, seconds, [line("soak.week", "queries.p99", system === SYSTEM ? 40 : 4)]));
    fs.writeFileSync(path.join(folder, `soak-${system}.json`), JSON.stringify({ lane: "soak", of: "measure", system, night: NIGHT.night, image: IMAGE, passed: true, failures: [], flaky: [], reports: [`soak-${system}.xml`] }));
    fs.writeFileSync(path.join(folder, `budgets-${system}.json`), JSON.stringify({ lane: "budgets", of: "measure", system, night: NIGHT.night, passed: true, failures: [], flaky: [], reports: [] }));
  }
  const trend = (system) => [...pastOf("hive::soak/" + test, "seconds", [600, 610, 590, 605, 600]), ...pastOf("soak.week", "queries.p99", [4, 4, 4, 4, 4])].map((l) => ({ ...l, unit: l.measure === "seconds" ? "seconds" : "ms", system }));
  const before = (system) => (system === trendOf(SYSTEM) ? ["seconds", "queries.p99"].map((measure) => ({ ...trend(system).findLast((l) => l.measure === measure), night: "2027-03-19", verdict: "once" })) : []);
  /** @type {Map<string, string>[]} */
  const written = [];
  /** @type {string[]} */
  const opened = [];
  const history = { head: async () => "h1", read: async (/** @type {string} */ file) => (file === NIGHTS ? "" : `${[...trend(file), ...before(file)].map((l) => JSON.stringify(l)).join("\n")}\n`), write: async (/** @type {string | null} */ _, /** @type {Map<string, string>} */ files) => (written.push(files), "h2") };
  const forge = {
    open: async () => [{ number: 7, body: `${markerOf("budgets")}\n` }],
    comments: async () => [],
    create: async (/** @type {string} */ _, /** @type {string} */ body) => (opened.push(body), 8),
    edit: async () => {},
    comment: async () => {},
    close: async () => {},
  };
  /** @type {string[]} */
  const printed = [];
  const whole = await record({ folder, ...NIGHT, event: "schedule", lanes: ["measure"], jobs: { measure: { result: "success" } }, act: true }, { history, forge, print: (text) => printed.push(text) });
  assert.equal(whole, true, printed.join("\n"));
  assert.equal(opened.length, 1, printed.join("\n"));
  assert.doesNotMatch(opened[0], /seconds/, "the test prints a measure of its own");
  assert.match(opened[0], new RegExp(`- \`${SYSTEM}: soak.week queries.p99 regressed\``));
  assert.match(opened[0], /accept: <system> <budget> <measure>: <reason>/);
  const lines = linesOf(written[0].get(trendOf(SYSTEM)) ?? "");
  assert.deepEqual(lines.filter((l) => l.night === NIGHT.night).map((l) => [l.measure, l.verdict, l.value]), [["queries.p99", "regressed", 40], ["seconds", "context", 1800]]);
  assert.equal(linesOf(written[0].get(trendOf("macos-arm64")) ?? "").filter((l) => l.night === NIGHT.night && l.verdict !== "context").every((l) => l.verdict === "held"), true);
  assert.deepEqual(linesOf(written[0].get(NIGHTS) ?? "")[0].lanes, { budgets: "passed", soak: "failed", tests: "not run", kill: "not run", fuzz: "not run", mutants: "not run", schema: "not run", browsers: "not run", ledger: "not run" });
  assert.ok(printed.includes(`| ${SYSTEM} | soak.week | queries.p99 | 40 ms | 4 | 4.8 | regressed |`), printed.join("\n"));
});

/** A folder of the results of the lane `measure`, each passed, the soak with one measure. */
function measuredFolder(t) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-trend-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  for (const system of SYSTEMS) {
    fs.writeFileSync(path.join(folder, `soak-${system}.xml`), reportOf("hive::soak", "soak::a_simulated_week_is_taken", 600, [line("soak.week", "queries.p99", 4)]));
    fs.writeFileSync(path.join(folder, `soak-${system}.json`), JSON.stringify({ lane: "soak", of: "measure", system, night: NIGHT.night, image: IMAGE, passed: true, failures: [], flaky: [], reports: [`soak-${system}.xml`] }));
    fs.writeFileSync(path.join(folder, `budgets-${system}.json`), JSON.stringify({ lane: "budgets", of: "measure", system, night: NIGHT.night, passed: true, failures: [], flaky: [], reports: [] }));
  }
  return folder;
}

test("a night whose trend cannot be judged fails the lanes that measured, and closes no ticket", async (t) => {
  for (const broken of ["the comments", "a trend file"]) {
    const folder = measuredFolder(t);
    /** @type {Map<string, string>[]} */
    const written = [];
    /** @type {number[]} */
    const closed = [];
    /** @type {string[]} */
    const texts = [];
    const history = {
      head: async () => "h1",
      read: async (/** @type {string} */ file) => (file === NIGHTS ? "" : broken === "a trend file" ? "{ not a line\n" : ""),
      write: async (/** @type {string | null} */ _, /** @type {Map<string, string>} */ files) => (written.push(files), "h2"),
    };
    const forge = {
      open: async () => [{ number: 7, body: `${markerOf("budgets")}\n` }],
      comments: async () => {
        if (broken === "the comments") throw new Error("HTTP 502");
        return [];
      },
      create: async (/** @type {string} */ _, /** @type {string} */ body) => (texts.push(body), 8),
      edit: async (/** @type {number} */ _, /** @type {string} */ __, /** @type {string} */ body) => void texts.push(body),
      comment: async () => {},
      close: async (/** @type {number} */ number) => void closed.push(number),
    };
    /** @type {string[]} */
    const printed = [];
    const whole = await record({ folder, ...NIGHT, event: "schedule", lanes: ["measure"], jobs: { measure: { result: "success" } }, act: true }, { history, forge, print: (text) => printed.push(text) });
    assert.equal(whole, false, `${broken}\n${printed.join("\n")}`);
    assert.deepEqual(closed, [], `${broken}: nothing is closed\n${printed.join("\n")}`);
    assert.deepEqual(linesOf(written[0].get(NIGHTS) ?? "")[0].lanes, { budgets: "failed", soak: "failed", tests: "not run", kill: "not run", fuzz: "not run", mutants: "not run", schema: "not run", browsers: "not run", ledger: "not run" }, broken);
    assert.ok(texts.some((text) => text.includes(UNJUDGED)), `${broken}: the ticket says why\n${printed.join("\n")}`);
  }
});

test("a lane that did not run is not judged, though it wrote its results", async (t) => {
  const folder = measuredFolder(t);
  /** @type {Map<string, string>[]} */
  const written = [];
  /** @type {string[]} */
  const read = [];
  const history = {
    head: async () => "h1",
    read: async (/** @type {string} */ file) => (read.push(file), ""),
    write: async (/** @type {string | null} */ _, /** @type {Map<string, string>} */ files) => (written.push(files), "h2"),
  };
  const forge = { open: async () => [], comments: async () => [], create: async () => 8, edit: async () => {}, comment: async () => {}, close: async () => {} };
  /** @type {string[]} */
  const printed = [];
  await record({ folder, ...NIGHT, event: "schedule", lanes: ["measure"], jobs: { measure: { result: "skipped" } }, act: true }, { history, forge, print: (text) => printed.push(text) });
  assert.deepEqual(read.filter((file) => file !== NIGHTS), [], printed.join("\n"));
  assert.deepEqual([...(written[0]?.keys() ?? [])].filter((file) => file !== NIGHTS), [], "no line of a trend is written");
});
