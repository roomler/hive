// Tests of the judge of the schema lane. No Ajv: the schema is a function given here.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { casesOf, classOf, differencesOf, judgeOf, linesOf, main, readRules, reasonOf } from "./judge.mjs";

const RULES = { Data: { "an option is one of the item's options": "an option is chosen from the item's list" } };
const DEEP = "the depth of an event follows from its parent";

test("the schema and the reader agree, or a rule across fields explains why they do not", () => {
  assert.equal(judgeOf("read", undefined, undefined, true, RULES).judged, "agree");
  assert.equal(judgeOf("unread", "Data: a wrong type", undefined, false, RULES).judged, "agree");
  assert.equal(judgeOf("not_an_event", undefined, undefined, false, RULES).judged, "agree");
  assert.deepEqual(judgeOf("read", undefined, undefined, false, RULES), { judged: "fault", why: "read by the reader and refused by the schema" });
  assert.deepEqual(judgeOf("not_an_event", undefined, undefined, true, RULES), { judged: "fault", why: "taken by the schema and not an event" });
  assert.deepEqual(judgeOf("unread", "TooDeep: too deep", DEEP, true, RULES), { judged: "explained", why: "TooDeep: the depth of an event follows from its parent" });
  // The reason explains what the schema takes and the reader leaves unread, and nothing else.
  assert.equal(judgeOf("unread", "TooDeep: too deep", DEEP, false, RULES).judged, "agree", "refused by both");
  assert.equal(judgeOf("read", undefined, DEEP, false, RULES).judged, "fault");
  assert.equal(judgeOf("not_an_event", undefined, DEEP, true, RULES).judged, "fault");
  assert.equal(judgeOf("unread", "no class here", DEEP, true, RULES).judged, "fault");
  // An error of form carries no reason, so one that the schema takes is a fault.
  for (const [cls, why] of [["Status", undefined], ["TooDeep", undefined], ["TooDeep", ""]]) assert.equal(judgeOf("unread", `${cls}: words`, why, true, readRules()).judged, "fault", cls);
  assert.match(judgeOf("unread", "Data: a rule", undefined, true, RULES).why, /as Data, which no rule across fields explains/);
  assert.equal(judgeOf("unread", "no class here", undefined, true, RULES).judged, "fault");
  assert.throws(() => judgeOf("maybe", undefined, undefined, true, RULES), /no verdict of the reader/);
  assert.equal(classOf("Spine: a gap"), "Spine");
  assert.equal(classOf(undefined), null);
  // A class that also holds errors of form is explained only by the words of an error of a rule across fields.
  assert.deepEqual(judgeOf("unread", "Data: the data of needs_you.raised: an option is one of the item's options at line 1 column 9", undefined, true, RULES), {
    judged: "explained",
    why: "Data: an option is chosen from the item's list",
  });
  assert.equal(judgeOf("unread", "Data: the data of needs_you.raised: invalid type: string, expected u32", undefined, true, RULES).judged, "fault");
  assert.equal(judgeOf("unread", "Data: the data of needs_you.raised: invalid type: string, expected u32", undefined, false, RULES).judged, "agree", "an error of form that the schema refuses as well");
  assert.equal(judgeOf("unread", "Needs: an option is one of the item's options", undefined, true, RULES).judged, "fault", "the words hold only under their class");
  // The words hold only where the reader's word on the data of a kind begins with them.
  assert.equal(reasonOf("Data: the data of needs_you.raised: a reason: more"), "a reason: more");
  assert.equal(reasonOf("Data: a wrong type"), null);
  assert.equal(reasonOf(undefined), null);
  assert.equal(judgeOf("unread", "Data: the data of needs_you.raised: invalid type: an option is one of the item's options", undefined, true, RULES).judged, "fault", "words inside an error of form");
  assert.equal(judgeOf("unread", "Data: an option is one of the item's options", undefined, true, RULES).judged, "fault", "words with no kind before them");
  // A depth or an actor that breaks what the kind itself declares, which the schema states, is no rule across fields.
  for (const cls of ["KindDepth", "KindActor"]) assert.equal(judgeOf("unread", `${cls}: the envelope lacks an id that the kind needs`, undefined, true, readRules()).judged, "fault", cls);
  // The list of the lane names each of the words of a class with its reason, in words.
  for (const [cls, words] of Object.entries(readRules())) {
    assert.match(cls, /^[A-Z][A-Za-z0-9]*$/);
    for (const [w, why] of Object.entries(words)) assert.ok(w.length > 10 && why.length > 10, w);
  }
});

test("the differences of the cases count each answer", () => {
  const cases = [...casesOf(
    [
      { source: "golden", kind: "run.started", text: '{"ok":1}', verdict: "read" },
      { source: "golden", kind: "run.started", path: "/a", change: "retyped", text: '{"ok":2}', verdict: "unread", error: "TooDeep: x", across: DEEP },
      { source: "generated", kind: "run.ended", path: "/b", change: "left_out", text: '{"no":1}', verdict: "read" },
      { source: "generated", kind: "run.ended", path: "", change: "added", text: "{", verdict: "not_an_event" },
    ]
      .map((c) => JSON.stringify(c))
      .join("\r\n"),
  )];
  const takes = (value) => typeof value === "object" && value !== null && "ok" in value;
  const got = differencesOf(cases, takes, RULES);
  assert.deepEqual(got.counts, { agree: 2, explained: 1, fault: 1 });
  assert.equal(got.cases, 4);
  assert.deepEqual(got.byClass, { TooDeep: 1 });
  assert.deepEqual(got.faults, [{ source: "generated", kind: "run.ended", path: "/b", change: "left_out", why: "read by the reader and refused by the schema" }]);
  assert.equal(differencesOf([...cases, ...cases], takes, RULES, 1).faults.length, 1, "the faults listed are bounded");
  assert.throws(() => [...casesOf("{}\nnot json\n")], /line 2 of the cases is no JSON/);
  // A file is read by its lines a piece at a time, a line across two pieces whole, the last without its end of line.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "schema-lane-"));
  try {
    const file = path.join(dir, "cases.jsonl");
    fs.writeFileSync(file, 'ab\r\n{"é":1}\n\nlast');
    assert.deepEqual([...linesOf(file, 3)], ["ab", '{"é":1}', "", "last"]);
    assert.deepEqual([...linesOf(file)], ["ab", '{"é":1}', "", "last"]);
    fs.writeFileSync(file, "");
    assert.deepEqual([...linesOf(file, 3)], []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("the command prints its judgement, writes it where --out names, and ends with 1 on a fault and with 2 where it cannot judge", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "schema-lane-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const cases = path.join(dir, "cases.jsonl");
  const out = path.join(dir, "judged.json");
  const validator = () => (/** @type {unknown} */ value) => typeof value === "object" && value !== null && "ok" in value;
  const printed = [];
  fs.writeFileSync(cases, `${JSON.stringify({ source: "golden", kind: "run.started", text: '{"ok":1}', verdict: "read" })}\n`);
  assert.equal(main([cases, "--out", out], { validator, print: (/** @type {string} */ text) => printed.push(text), error: (/** @type {string} */ text) => printed.push(text) }), 0);
  const judged = JSON.parse(fs.readFileSync(out, "utf8"));
  assert.deepEqual([judged.cases, judged.counts], [1, { agree: 1, explained: 0, fault: 0 }]);
  assert.equal(printed.pop(), fs.readFileSync(out, "utf8"), "what it writes is what it prints");
  fs.appendFileSync(cases, `${JSON.stringify({ source: "generated", kind: "run.ended", path: "/b", change: "left_out", text: '{"no":1}', verdict: "read" })}\n`);
  assert.equal(main([cases, "--out", out], { validator, print: (/** @type {string} */ text) => printed.push(text), error: (/** @type {string} */ text) => printed.push(text) }), 1);
  assert.equal(JSON.parse(fs.readFileSync(out, "utf8")).faults[0].why, "read by the reader and refused by the schema");
  assert.equal(main([cases], { validator, print: (/** @type {string} */ text) => printed.push(text), error: (/** @type {string} */ text) => printed.push(text) }), 1, "without --out it prints alone");
  fs.writeFileSync(cases, "not json\n");
  assert.equal(main([cases, "--out", out], { validator, print: (/** @type {string} */ text) => printed.push(text), error: (/** @type {string} */ text) => printed.push(text) }), 2);
  assert.match(printed.pop() ?? "", /^The schema lane could not judge: line 1 of the cases is no JSON/);
  for (const bad of [[], [cases, "--to", out], [cases, "--out"]]) {
    assert.equal(main(bad, { validator, print: (/** @type {string} */ text) => printed.push(text), error: (/** @type {string} */ text) => printed.push(text) }), 2, bad.join(" "));
    assert.match(printed.pop() ?? "", /^Usage: /);
  }
});
