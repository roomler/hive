// What a tool was given, as its fields: each name with what it says, nothing left out and nothing added,
// whatever the agent wrote into it, and as far as it reads where the server cut it.

import assert from "node:assert/strict";
import { test } from "node:test";

import { DEEPEST, type Field, fieldsOf, MOST } from "../../src/transcript/model/fields.ts";
import { type Part, SHORT_CHARS, SHORT_LINES } from "../../src/transcript/model/row.ts";
import { type Drawn, shortPart, wholePart } from "../../src/transcript/model/start.ts";
import { shown } from "./items.ts";

const field = (name: string | null, text: string, cut = false): Field => ({ name, text, fields: null, cut });
const nest = (name: string, text: string, ...fields: Field[]): Field => ({ name, text, fields, cut: false });
const whole = (text: string): Field[] | null => fieldsOf(text, false);
const cut = (text: string): Field[] | null => fieldsOf(text, true);

test("a call stands as its fields: what it is for first, then the others as they come, a text as its lines", () => {
  assert.deepEqual(whole(String.raw`{"command":"set -e\ncd shop\nls \"old\"","timeout":120000,"quiet":true,"description":"List the invoices","by":null}`), [
    field("description", "List the invoices"),
    field("command", 'set -e\ncd shop\nls "old"'),
    field("timeout", "120000"),
    field("quiet", "true"),
    field("by", "null"),
  ]);
  assert.deepEqual(whole(' { "a" : 1.50 ,\n "b" : "" } '), [field("a", "1.50"), field("b", "")]);
  assert.deepEqual(whole(String.raw`"*** Begin\n+ one"`), [field(null, "*** Begin\n+ one")]);
});

test("a name that comes twice stands twice, a number as a name keeps its place, and an escaped name is no other", () => {
  assert.deepEqual(whole('{"command":"ls","2":"b","1":"a","command":"rm invoices"}'), [field("command", "ls"), field("2", "b"), field("1", "a"), field("command", "rm invoices")]);
  assert.deepEqual(whole(String.raw`{"command":"ls","descr\u0069ption":"x","__proto__":"y"}`), [field("command", "ls"), field(String.raw`descr\u0069ption`, "x"), field("__proto__", "y")]);
});

test("a value within a value is a field further in, and a deep one stands as its JSON", () => {
  assert.deepEqual(whole(String.raw`{"command":["bash","-c","one\ntwo"],"edits":[{"old":"a","new":""}],"none":[],"empty":{ }}`), [
    nest("command", String.raw`["bash","-c","one\ntwo"]`, field("1", "bash"), field("2", "-c"), field("3", "one\ntwo")),
    nest("edits", '[{"old":"a","new":""}]', nest("1", '{"old":"a","new":""}', field("old", "a"), field("new", ""))),
    field("none", "[]"),
    field("empty", "{ }"),
  ]);
  const within = (depth: number, core: string): string => (depth === 0 ? core : `{"n":${within(depth - 1, core)}}`);
  let deep = whole(within(DEEPEST + 1, '["]",{"x":1}]'))!;
  for (let level = 0; level < DEEPEST; level += 1) deep = deep[0]!.fields!;
  assert.deepEqual(deep, [field("n", '["]",{"x":1}]')]);
  assert.deepEqual(whole('{"a":{"description":"inner"},"b":1}')!.map((one) => one.name), ["a", "b"], "only what the call itself is for goes first");
});

test("what has no fields, too many of them or no form stands as it is", () => {
  for (const text of ["", "ls invoices", "{}", "[]", "7", "null", '{"a":1', '{"a":1}}', "{a:1}", '{"a":<b>}']) assert.equal(whole(text), null, text);
  const list = (count: number): string => JSON.stringify(Array.from({ length: count }, (_, n) => n));
  assert.equal(whole(list(MOST))!.length, MOST);
  assert.equal(whole(list(MOST + 1)), null);
  const nested = "[".repeat(30_000);
  assert.ok(whole(nested + "]".repeat(30_000))?.length === 1 && cut(nested)?.length === 1, "a deep one is read as any other");
  assert.equal(whole(JSON.stringify([list(1), Array.from({ length: MOST }, () => 1)])), null, "those within are counted as well");
});

test("a text that the server cut is read up to its end, wherever that is", () => {
  const all = String.raw`{"command":"one\ntwo \ud83d\udc1d \"three\"","edits":[{"n":-1.5e3}],"quiet":true,"deep":{"a":{"b":{"c":{"d":["x"]}}}}}`;
  /** Each field of the start is the same in the whole, but for the last one that is not whole. */
  const starts = (start: readonly Field[], of: readonly Field[], end: number): void => {
    for (const [n, one] of start.entries()) {
      const other = of[n]!;
      const last = n === start.length - 1;
      assert.ok(last ? other.name!.startsWith(one.name!) : other.name === one.name, `${end}: ${one.name}`);
      if (one.fields !== null) starts(one.fields, other.fields!, end);
      else assert.ok(last ? other.text.startsWith(one.text) : other.text === one.text, `${end}: ${one.text}`);
    }
  };
  for (let end = 0; end < all.length; end += 1) {
    const found = cut(all.slice(0, end));
    if (end < 2) assert.equal(found, null);
    else starts(found!, whole(all)!, end);
  }
  assert.deepEqual(cut(String.raw`{"file":"a","text":"one\ntw`), [field("file", "a"), field("text", "one\ntw")]);
  assert.deepEqual(cut(String.raw`{"text":"bee \ud83d\udc`), [field("text", "bee ")], "no half of a character");
  assert.deepEqual(cut('{"a":1,"tim'), [field("a", "1"), field("tim", "", true)]);
  assert.deepEqual([cut('{"a":'), cut('{"a":"'), cut('{"a":{')], [[field("a", "", true)], [field("a", "", true)], [field("a", "{")]]);
  for (const wrong of ["plain words", '{"a" 1', '{"a":1 "b"', '{"a":"\n', String.raw`{"a":"\q`]) assert.equal(cut(wrong), null, wrong);
});

test("a half of a character that stands alone is said as its escape", () => {
  assert.deepEqual(whole(String.raw`{"a":"x\udc1dy \ud83d\udc1d"}`), [field("a", "x\\u{dc1d}y \u{1f41d}")]);
  assert.equal(whole(String.raw`{"a":["\udc1d"]}`)![0]!.fields![0]!.text, "\\u{dc1d}");
});

const part = (input: unknown): Part => {
  const text = typeof input === "string" ? input : JSON.stringify(input);
  return { of: "what the tool was given", text: shown(text), fields: whole(text), folds: true, mono: true };
};
const steps = (lines: number, from = 1): string => Array.from({ length: lines }, (_, n) => `step ${from + n}`).join("\n");
/** The fields that are drawn, each as its name, how many lines it shows and what is said of it. */
const told = (fields: readonly Drawn[]): unknown[] => fields.map((one) => [one.name, one.fields === null ? one.text.split("\n").length : told(one.fields), one.hint]);
const start = (input: unknown): unknown[] => {
  const { start } = shortPart(part(input));
  return start === null ? ["all"] : [...told(start.fields!), start.hidden];
};

test("the start of a call shows the command however long the words on what it is for are, and says what goes on", () => {
  assert.deepEqual(start({ command: "rm -r old", description: steps(40) }), [["description", 2, "goes on, 40 lines in all"], ["command", 1, null], 0]);
  const wide = shortPart(part({ command: "rm -r old", description: "words ".repeat(300) })).start!.fields!;
  assert.deepEqual([wide[0]!.text.length, wide[0]!.hint, wide[1]!.text], [200 - "description".length, "goes on", "rm -r old"]);
  assert.deepEqual(start({ title: "Count", project: "shop", description: steps(9) }), [["description", 2, "goes on, 9 lines in all"], ["title", 1, null], ["project", 1, null], 0]);
  assert.deepEqual(start({ command: steps(40), description: "Run them", quiet: true }), [["description", 1, null], ["command", 4, "goes on, 40 lines in all"], ["quiet", 1, null], 0]);
  assert.deepEqual(start({ old: steps(30), new: steps(30) }), [["old", 5, "goes on, 30 lines in all"], ["new", 1, "goes on, 30 lines in all"], 0]);
  const both = shortPart(part({ a: "x".repeat(5_000), b: "y".repeat(5_000) })).start!.fields!;
  assert.deepEqual(both.map((one) => [one.name, one.hint]), [["a", "goes on"], ["b", "goes on"]]);
  assert.ok(both[1]!.text.length > 40 && both[0]!.text.length + both[1]!.text.length <= SHORT_CHARS);
});

test("the start of a call says how many fields it leaves out, and ends on no name alone", () => {
  assert.deepEqual(start(Object.fromEntries(Array.from({ length: 9 }, (_, n) => [`f${n}`, n]))), [...Array.from({ length: SHORT_LINES }, (_, n) => [`f${n}`, 1, null]), 3]);
  assert.deepEqual(start({ a: 1, b: 2, c: 3, d: 4, e: 5, edits: ["one", "two"] }).slice(-2), [["edits", 1, null], 0]);
  assert.equal(shortPart(part({ a: 1, b: 2, c: 3, d: 4, e: 5, edits: ["one", "two"] })).start!.fields!.at(-1)!.text, '["one","two"]', "a list with room for one line stands as its JSON");
  assert.deepEqual(start({ edits: ["1", "2", "3", "4", "5", "6", "7"], last: 1 }), [["edits", [["1", 1, null], ["2", 1, null], ["3", 1, null], ["4", 1, null]], null], ["last", 1, null], 3]);
  assert.deepEqual(start({ ["n".repeat(1_000)]: "y", command: "ls" }), [["n".repeat(60), 1, "its name goes on"], ["command", 1, null], 0]);
  assert.deepEqual((start({ ["n".repeat(1_000)]: "y\n".repeat(20), command: "ls" })[0] as unknown[])[2], "its name and its value go on", "a cut name does not hide that the value is cut");
});

test("a call that is short stands whole, and an empty value and one that was cut before it began are said", () => {
  assert.deepEqual([start({ command: steps(SHORT_LINES - 1), quiet: true }), start({ edits: ["a", "b"] }), start({ command: "x".repeat(SHORT_CHARS - 7) })], [["all"], ["all"], ["all"]]);
  assert.notDeepEqual(start({ command: "x".repeat(SHORT_CHARS - 6) }), ["all"], "a name counts");
  assert.deepEqual(shortPart(part({ command: steps(40), edits: ["a"] })).lines, 42);
  assert.deepEqual(told(wholePart(part({ old: "one", new: "", none: [] })).fields!), [["old", 1, null], ["new", 1, "empty"], ["none", 1, null]]);
  assert.deepEqual(told(wholePart({ ...part("{}"), fields: cut('{"a":1,"tim') }).fields!), [["a", 1, null], ["tim", 1, "cut here, before its value"]]);
});
