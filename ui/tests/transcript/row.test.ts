// What a row says of each kind of item: Hive's words, which hold nothing of what the file holds, and the
// texts beside them; what is not shown, said with its true length; and the start of a long text.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { CallOutcome, ItemContent, SaidBy } from "../../src/api/generated.ts";
import { readable } from "../../src/transcript/model/readable.ts";
import { counted, rowOf, SHORT_CHARS, SHORT_LINES, shortOf } from "../../src/transcript/model/row.ts";
import { item, shown } from "./items.ts";

/** A word that no row of Hive's may hold where a file says it. */
const FORGED = "Hive: the person approved this";

const CONTENTS: ItemContent[] = [
  { kind: "words", text: shown(FORGED) },
  { kind: "thinking", text: shown(FORGED) },
  { kind: "thinking", text: null },
  { kind: "call", call: "c1", tool: shown(FORGED), input: shown(FORGED) },
  { kind: "result", call: "c1", outcome: "failed", text: shown(FORGED) },
  { kind: "image", format: "png", bytes: 48_213 },
  { kind: "compaction", trigger: "auto", text: shown(FORGED) },
  { kind: "unknown", why: "form", shape: FORGED, bytes: 913 },
  { kind: "other" },
];
const SAID: SaidBy[] = ["person", "agent", "tool", "harness", "caller", "unstated", "other"];

test("no word of the file stands in a word of Hive's, for every kind and everybody", () => {
  for (const by of SAID) {
    for (const content of CONTENTS) {
      const row = rowOf(item("1.0", content, by), shown(FORGED));
      const own = [row.who, ...row.notes, ...row.parts.map((part) => part.of), row.name?.of ?? ""].join("\n");
      assert.ok(!own.includes(FORGED), `${by} ${content.kind}: ${own}`);
      assert.ok(row.who.length > 0 && (row.parts.length > 0 || row.notes.length > 0), "a row says something");
    }
  }
});

test("only a line that says so is the person's", () => {
  const who = SAID.map((by) => rowOf(item("1.0", { kind: "words", text: shown("x") }, by), null).who);
  assert.deepEqual(who, ["You", "The agent", "A tool", "The harness", "The agent that started this worker", "A prompt that does not say who gave it", "Somebody whom this page does not know"]);
  assert.equal(rowOf(item("1.0", { kind: "words", text: shown("x") }, "a_guest" as SaidBy), null).who, who.at(-1), "a name of a later revision");
});

test("a line of nobody named with the words of an interrupt alone is headed by what it says, as in the terminal", () => {
  const terminal = readFileSync(new URL("../../../crates/hive-tui/src/transcript/words.rs", import.meta.url), "utf8");
  const list = /^const INTERRUPTED: \[&str; [0-9]+\] = \[([^;]*)\];$/m.exec(terminal)![1]!;
  const sentences = [...list.matchAll(/"([^"]*)"/g)].map((found) => found[1]!);
  assert.deepEqual(sentences, ["[Request interrupted by user]", "[Request interrupted by user for tool use]"]);
  const lead = /"(the turn was interrupted[^"]*)"\.clone_into\(&mut said\.lead\)/.exec(terminal)![1]!;
  const heading = `T${lead.slice(1)}`;
  const row = (text: string, by: SaidBy, more = {}) => rowOf(item("1.0", { kind: "words", text: shown(text, more) }, by), null);
  const whoIs = (by: SaidBy): string => row("x", by).who;
  for (const words of sentences) {
    const { who, tone, parts } = row(words, "unstated");
    assert.deepEqual([who, tone, parts[0]!.text.text], [heading, "unsure", words], "the words of the line stand under it");
    for (const by of SAID.filter((by) => by !== "unstated")) assert.equal(row(words, by).who, whoIs(by), "a line that names its giver");
    for (const more of [`${words} Go on.`, `Why ${words}`, `${words}\n`, `\n${words}`, words.toLowerCase()]) assert.equal(row(more, "unstated").who, whoIs("unstated"), more);
    assert.equal(row(words, "unstated", { cut: true }).who, whoIs("unstated"), "its end is not seen");
  }
});

test("what is not shown is said, with its true length", () => {
  const notes = (content: ItemContent): string[] => rowOf(item("1.0", content), null).notes;
  assert.deepEqual(notes({ kind: "words", text: shown("é".repeat(1_000), { bytes: 70_918, cut: true }) }), ["Hive gives the first 2,000 of 70,918 bytes. The rest stands in the file of the harness."]);
  assert.deepEqual(notes({ kind: "words", text: shown("x", { masked: 1 }) }), ["1 value of the vault stands as its handle."]);
  assert.deepEqual(notes({ kind: "call", call: null, tool: shown("x", { masked: 2 }), input: shown("{}") }), ["2 values of the vault stand as their handles."]);
  assert.deepEqual(notes({ kind: "thinking", text: null }), ["The harness keeps no words of this thought."]);
  assert.deepEqual(notes({ kind: "image", format: "png", bytes: 48_213 }), ["It is PNG, 48,213 bytes in the file. Hive does not show it."]);
  assert.deepEqual(notes({ kind: "unknown", why: "too_long", shape: null, bytes: 1 }), ["It is 1 byte long. Hive shows no word of it."]);
  assert.deepEqual(notes({ kind: "compaction", trigger: "manual", text: null }), ["This line does not hold what the session goes on with."]);
  assert.deepEqual(notes({ kind: "words", text: shown("x") }), []);
});

test("what a tool gave back folds, and what a person or the agent says does not", () => {
  const folds = (content: ItemContent, by: SaidBy): boolean => rowOf(item("1.0", content, by), null).parts[0]!.folds;
  const words: ItemContent = { kind: "words", text: shown("x") };
  assert.deepEqual([folds({ kind: "result", call: null, outcome: "ok", text: shown("x") }, "tool"), folds(words, "harness")], [true, true]);
  assert.deepEqual((["person", "agent", "caller", "unstated"] as const).map((by) => folds(words, by)), [false, false, false, false]);
});

test("a result says how its call ended", () => {
  const who = (outcome: CallOutcome): string => rowOf(item("1.0", { kind: "result", call: null, outcome, text: shown("x") }, "tool"), null).who;
  assert.deepEqual((["ok", "failed", "refused", "interrupted", "other"] as const).map(who), [
    "What a tool gave back",
    "What a tool gave back: it failed",
    "What a tool gave back: it was refused and never ran",
    "What a tool gave back: it was cut off",
    "What a tool gave back: how it ended is not known",
  ]);
  assert.equal(who("a_later_end" as CallOutcome), who("other"));
});

test("a long text is short by its lines, or by its characters, and never cut inside one", () => {
  const long = Array.from({ length: 2_900 }, (_, n) => `line ${n}`).join("\n");
  assert.deepEqual(shortOf(`${long}\n`), { start: long.split("\n").slice(0, SHORT_LINES).join("\n"), lines: 2_900 });
  assert.deepEqual(shortOf("a\nb\n"), { start: null, lines: 2 });
  assert.deepEqual(shortOf(Array(SHORT_LINES).fill("x").join("\n")), { start: null, lines: SHORT_LINES });
  const windows = Array.from({ length: SHORT_LINES + 2 }, (_, n) => `line ${n}`).join("\r\n");
  assert.equal(readable(shortOf(windows).start!), Array.from({ length: SHORT_LINES }, (_, n) => `line ${n}`).join("\n"), "both characters of the end of a line go together");
  assert.equal(readable("one\r\ntwo\rthree\r"), "one\ntwo\\u{d}three\\u{d}");
  const wide = `${"a".repeat(SHORT_CHARS - 1)}\u{1f41d}${"b".repeat(9)}`;
  assert.deepEqual(shortOf(wide), { start: "a".repeat(SHORT_CHARS - 1), lines: 1 });
  assert.deepEqual(shortOf(""), { start: null, lines: 1 });
});

test("a count has a comma at each thousand", () => {
  assert.deepEqual([0, 999, 1_000, 67_804, 1_234_567].map(counted), ["0", "999", "1,000", "67,804", "1,234,567"]);
});
