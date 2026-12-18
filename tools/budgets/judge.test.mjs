// Tests of the judge of the performance budgets. No runner and no clock: the nights are given.
import { test } from "node:test";
import assert from "node:assert/strict";
import { acceptedOf, deviation, LEARNING, measureOf, measuresOf, median, nightOf, verdictOf, WINDOW, windowOf } from "./judge.mjs";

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
    measuresOf(report).map((m) => [m.budget, m.measure, m.value]),
    [
      ["hook.load", "answers.p99", 157.3],
      ["hive::daemon/load::a_thousand_hooks", "seconds", 61.5],
    ],
    "a test that failed measures nothing",
  );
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
