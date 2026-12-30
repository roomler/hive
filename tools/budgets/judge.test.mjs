// Tests of the judge of the performance budgets. No runner and no clock: the nights are given.
import { test } from "node:test";
import assert from "node:assert/strict";
import { acceptedOf, deviation, LEARNING, LEAST, measureOf, measuresOf, median, nightOf, SHARE, STEP, verdictOf, WINDOW, windowOf, worseOf } from "./judge.mjs";

const steady = [100, 102, 98, 101, 99, 100, 103];

test("a value a fifth and more over a steady window regresses", () => {
  assert.equal(verdictOf(119, steady).verdict, "held");
  const regressed = verdictOf(121, steady);
  assert.equal(regressed.verdict, "regressed");
  assert.equal(regressed.median, 100);
  assert.equal(regressed.limit, 120, "the limit is the median and a fifth of it, where the window is steady");
  assert.equal(verdictOf(79, steady).verdict, "improved");
});

test("a rate is better higher, and regresses when it falls", () => {
  assert.equal(verdictOf(79, steady, { better: "higher" }).verdict, "regressed");
  assert.equal(verdictOf(121, steady, { better: "higher" }).verdict, "improved");
  assert.equal(verdictOf(81, steady, { better: "higher" }).limit, 80);
});

test("a window that spreads wide passes what is within three of its deviations", () => {
  // Single tries of the hook on a hosted runner of Windows spread so wide: a fifth would flap.
  const wide = [143, 399, 180, 250, 160, 310, 200];
  assert.equal(median(wide), 200);
  assert.equal(deviation(wide), 50);
  assert.equal(verdictOf(340, wide).verdict, "held", "a fifth over the median, within three deviations");
  assert.equal(verdictOf(351, wide).verdict, "regressed");
});

test("the time of a short test regresses by more than the least difference, and the seeded slow query still does", () => {
  const seconds = { unit: "seconds" };
  // The nights of the trends on hosted runners from 19 December 2026 on, each with its last value.
  // Three tests of a few milliseconds opened a ticket on 24 December and changed in nothing.
  for (const [value, window] of /** @type {[number, number[]][]} */ ([
    [0.005, [0.004, 0.004, 0.004, 0.004, 0.005]],
    [0.014, [0.011, 0.01, 0.012, 0.01, 0.012]],
    [0.015, [0.012, 0.011, 0.013, 0.011, 0.013]],
  ])) {
    assert.equal(verdictOf(value, window).verdict, "regressed", `${value} s without the least difference`);
    assert.equal(verdictOf(value, window, seconds).verdict, "held", `${value} s`);
  }
  // The reads of a week in the store, with the index of a session taken away on a branch.
  const reads = [2.89, 3.792, 2.84, 3.997, 4.367];
  assert.equal(verdictOf(4.319, reads, seconds).verdict, "held", "the night before the seed");
  const slow = verdictOf(6.393, [...reads, 4.319], seconds);
  assert.equal(slow.verdict, "regressed", "the seeded slow query");
  assert.equal(slow.limit?.toFixed(2), "5.24", "by the limit that the record printed for it");
});

test("the least difference holds for the time of a test alone, both ways, and moves no limit of a test over 100 ms", () => {
  const short = [0.01, 0.01, 0.01, 0.01, 0.01];
  assert.equal(verdictOf(0.029, short, { unit: "seconds" }).verdict, "held");
  assert.equal(verdictOf(0.031, short, { unit: "seconds" }).verdict, "regressed", "a short test that grows threefold is still seen");
  assert.equal(verdictOf(0.03, [0.045, 0.045, 0.045, 0.045, 0.045], { unit: "seconds" }).verdict, "held", "nor does it improve by less");
  assert.equal(verdictOf(12.1, [10, 10, 10, 10, 10], { unit: "ms" }).verdict, "regressed", "a percentile that a test states is judged by its share");
  assert.equal(LEAST.seconds, SHARE / 10, "a fifth of 100 ms");
  const longer = [0.11, 0.11, 0.11, 0.11, 0.11];
  assert.equal(verdictOf(0.12, longer, { unit: "seconds" }).limit, verdictOf(0.12, longer).limit);
});

test("a window of fewer nights than it needs is learning, and a measure of context is never judged", () => {
  assert.equal(verdictOf(1000, steady.slice(0, LEARNING - 1)).verdict, "learning");
  assert.equal(verdictOf(1000, steady.slice(0, LEARNING)).verdict, "regressed");
  assert.deepEqual(verdictOf(1000, steady, { judged: false }), { verdict: "context" });
});

test("the window starts again at an accepted night, and leaves out the nights that regressed", () => {
  const nights = [
    ...Array.from({ length: 20 }, () => ({ value: 100, verdict: "held" })),
    { value: 200, verdict: "regressed" },
    { value: 150, verdict: "accepted" },
    { value: 151, verdict: "learning" },
    { value: 300, verdict: "regressed" },
  ];
  assert.deepEqual(windowOf(nights), [150, 151]);
  assert.equal(windowOf(nights.slice(0, 21)).length, WINDOW, "the window is the last fourteen nights that count");
  assert.ok(windowOf(nights.slice(0, 21)).every((v) => v === 100));
});

test("the window holds the nights on the same processor alone, once enough of them count", () => {
  const on = (cpu, value, nights) => Array.from({ length: nights }, () => ({ value, verdict: "held", cpu }));
  const nights = [...on("fast", 100, LEARNING), ...on("slow", 150, LEARNING - 1), ...on(null, 120, 1), { value: 200, verdict: "once", cpu: "slow" }];
  assert.deepEqual(windowOf(nights, "fast"), [100, 100, 100, 100, 100]);
  assert.equal(windowOf(nights.slice(0, -1), "slow").length, 2 * LEARNING, "too few on this one, so all of them");
  assert.deepEqual(windowOf([...nights, ...on("slow", 150, 1)], "slow"), [150, 150, 150, 150, 200, 150], "a single worse night is one of them");
  const regressed = [...on("fast", 100, LEARNING), ...on("slow", 150, LEARNING - 1), { value: 200, verdict: "regressed", cpu: "slow" }];
  assert.equal(windowOf(regressed, "slow").length, 2 * LEARNING - 1, "a night that regressed is none, nor one of all");
  assert.equal(windowOf(nights, null).length, 2 * LEARNING, "a system that names no processor");
  assert.equal(windowOf(nights).length, 2 * LEARNING);
  assert.deepEqual(windowOf([...on("fast", 100, LEARNING), { value: 150, verdict: "accepted", cpu: "slow" }, ...on("fast", 140, 2)], "fast"), [150, 140, 140], "an accepted night starts the window again for every processor");
});

test("a worse night is once, regresses on its second in a row or on enough systems, and is a step from the fifth on", () => {
  const held = { night: "2027-03-01", verdict: "held" };
  const judged = (/** @type {any[]} */ history, /** @type {boolean} */ together) => {
    const { verdict, since } = worseOf(history, together);
    return { verdict, since };
  };
  const row = (nights) => Array.from({ length: nights }, (_, n) => ({ night: `2027-03-0${n + 2}`, verdict: n === 0 ? "once" : "regressed" }));
  assert.deepEqual(judged([], false), { verdict: "once", since: null });
  assert.deepEqual(judged([held], false), { verdict: "once", since: null });
  assert.deepEqual(judged([held], true), { verdict: "regressed", since: null });
  assert.deepEqual(judged([held, ...row(1)], false), { verdict: "regressed", since: "2027-03-02" });
  assert.deepEqual(judged([held, ...row(1), held], false), { verdict: "once", since: null }, "a night between that held ends the row");
  assert.equal(worseOf([held, ...row(STEP - 2)], true).verdict, "regressed");
  assert.deepEqual(judged([held, ...row(STEP - 1)], false), { verdict: "step", since: "2027-03-02" });
  assert.deepEqual(judged([held, ...row(STEP - 1), { night: "2027-03-06", verdict: "step" }], false), { verdict: "step", since: "2027-03-02" }, "it stays one");
});

test("a row of worse nights names the processor before it and its own, and the same two on every night", () => {
  const night = (/** @type {string} */ verdict, /** @type {string | null} */ cpu) => ({ night: "2027-03-01", verdict, cpu });
  const moved = (/** @type {any[]} */ history, /** @type {string | null} */ cpu) => worseOf(history, true, cpu).moved;
  assert.deepEqual(moved([night("held", "fast")], "slow"), ["fast", "slow"]);
  assert.deepEqual(moved([night("held", "fast"), night("once", "slow"), night("regressed", "slow")], "third"), ["fast", "slow"]);
  assert.equal(moved([night("held", "fast"), night("once", "fast")], "slow"), null, "it was worse before the processor changed");
  assert.equal(moved([night("held", null)], "slow"), null);
  assert.equal(moved([night("held", "fast")], null), null);
  assert.equal(moved([], "slow"), null);
});

test("a change that makes a measure better moves the window with it, once most of its nights hold the new level", () => {
  const history = Array.from({ length: WINDOW }, () => ({ value: 100, verdict: "held" }));
  for (let night = 0; night < WINDOW; night += 1) {
    const verdict = verdictOf(60, windowOf(history)).verdict;
    history.push({ value: 60, verdict });
  }
  assert.equal(history[WINDOW].verdict, "improved");
  assert.equal(history.at(-1)?.verdict, "held", "the new level is the trend now");
  assert.equal(verdictOf(100, windowOf(history)).verdict, "regressed", "and the old level counts as a regression");
});

test("a measure reads from its line, with its defaults, and a line of another form is no measure", () => {
  assert.deepEqual(measureOf('hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":157.3}'), { budget: "hook.load", measure: "answers.p99", unit: "ms", value: 157.3, better: "lower", judged: true });
  assert.deepEqual(measureOf('hive-budget {"budget":"soak.week","measure":"hooks.per_second","unit":"per_second","value":900,"better":"higher","judged":false,"later":1}')?.better, "higher");
  for (const line of ['hive-budget {"budget":"a","measure":"b","unit":"ms"}', 'hive-budget {"budget":"a","measure":"b","unit":"hours","value":1}', 'hive-budget {"budget":"A B","measure":"b","unit":"ms","value":1}', 'hive-budget {"budget":"a","measure":"b","unit":"ms","value":1,"better":"more"}', "hive-budget [1]", "hive-budget {", 'budget {"budget":"a","measure":"b","unit":"ms","value":1}'])
    assert.equal(measureOf(line), null, line);
});

test("the measures of a report are the lines of its tests and their times", () => {
  const report = `<testsuites>
  <testsuite name="hive::daemon">
    <testcase name="load::a_thousand_hooks" classname="hive::daemon" time="61.5"><system-out>noise
hive-budget {&quot;budget&quot;:&quot;hook.load&quot;,&quot;measure&quot;:&quot;answers.p99&quot;,&quot;unit&quot;:&quot;ms&quot;,&quot;value&quot;:157.3}
</system-out></testcase>
    <testcase name="load::broken" classname="hive::daemon" time="2"><failure>no</failure><system-out>hive-budget {&quot;budget&quot;:&quot;x&quot;,&quot;measure&quot;:&quot;y&quot;,&quot;unit&quot;:&quot;ms&quot;,&quot;value&quot;:1}</system-out></testcase>
  </testsuite>
</testsuites>`;
  assert.deepEqual(
    measuresOf(report).map((m) => [m.budget, m.measure, m.value, m.judged]),
    [
      ["hook.load", "answers.p99", 157.3, true],
      ["hive::daemon/load::a_thousand_hooks", "seconds", 61.5, false],
    ],
    "a test that failed measures nothing",
  );
});

test("the seconds of a test are judged where it prints no measure that is judged", () => {
  const judgedOf = (/** @type {string} */ out) => measuresOf(`<testsuites><testsuite name="a"><testcase name="t" classname="a" time="5"><system-out>${out}</system-out></testcase></testsuite></testsuites>`).at(-1)?.judged;
  const line = 'hive-budget {"budget":"hook.load","measure":"floor.p50","unit":"ms","value":1';
  assert.equal(judgedOf("noise"), true);
  assert.equal(judgedOf(`${line},"judged":false}`), true, "what only explains judges nothing in its place");
  assert.equal(judgedOf(`${line}}`), false);
});

test("the value of a night is the median of its tries", () => {
  const one = (value) => ({ budget: "hook.load", measure: "answers.p99", unit: "ms", value, better: /** @type {const} */ ("lower"), judged: true });
  const night = nightOf([[one(150)], [one(400)], [one(160)], [one(140)], [one(155)]]);
  assert.deepEqual(night.get("hook.load answers.p99"), { budget: "hook.load", measure: "answers.p99", unit: "ms", better: "lower", judged: true, value: 155, tries: 5 });
  assert.throws(() => nightOf([[one(1)], [{ ...one(1), unit: "seconds" }]]), /measured in ms/);
});

test("a comment that accepts a regression names a system, a budget, a measure and a reason", () => {
  const text = "Seen.\naccept: windows-x86_64 hook.load answers.p99: the image of the runner changed\naccept: windows-x86_64 hook.load answers.p50:\naccept: a-machine-of-mine\n";
  assert.deepEqual(acceptedOf(text), [{ system: "windows-x86_64", budget: "hook.load", measure: "answers.p99", reason: "the image of the runner changed" }]);
});
