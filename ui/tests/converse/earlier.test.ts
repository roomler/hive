// What the person said before, in the field of a prompt: which prompts are offered, and where each step leads.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Shown, TranscriptItem } from "../../src/api/generated.ts";
import { backOf, type InField, type Items, NOTHING, saidBefore, sent, type Step, stepped, takenBack, textOf, unsentOf, written } from "../../src/converse/earlier.ts";

const shown = (text: string, more: Partial<Shown> = {}): Shown => ({ text, bytes: new TextEncoder().encode(text).length, cut: false, masked: 0, ...more });
const said = (text: string | Shown, more: Partial<TranscriptItem> = {}): TranscriptItem => ({ id: "i", by: "person", at: null, request: null, content: { kind: "words", text: typeof text === "string" ? shown(text) : text }, ...more });
const items = (...all: TranscriptItem[]): Items => ({ first: 7, end: 7 + all.length, at: (n) => all[n - 7]! });

test("what the person said is offered whole, oldest first, and behind it what is on its way", () => {
  const held = items(
    said("one"),
    said("an answer", { by: "agent" }),
    said("nobody says who", { by: "unstated" }),
    said("a thought", { content: { kind: "thinking", text: shown("a thought") } }),
    said("two\r\nlines"),
    said("two\nlines"),
    said(shown("the start of a long", { cut: true, bytes: 20_000 })),
    said(shown("with [vault:sample/one] in it", { masked: 1 })),
    said("  \n"),
    said("one"),
  );
  assert.deepEqual(saidBefore(held, ["one", "on its way"]), ["one", "two\nlines", "one", "on its way"]);
  assert.deepEqual(saidBefore(items(), []), []);
});

/** The field through which the person steps, with the caret at the end of what they typed first. */
function field(said: readonly string[], typed = "") {
  let writing = written(NOTHING, typed);
  const at = (text: string, caret: number): InField => ({ text, caret: [caret, caret] });
  const field = {
    holds: at(typed, 0),
    said,
    /** The person types, and the caret stands at the end. */
    types(text: string): void {
      writing = written(writing, text);
      field.holds = at(textOf(writing), text.length);
    },
    /** What the field holds is sent, and its words leave it. */
    sends(): string {
      writing = sent(writing);
      field.holds = at(textOf(writing), textOf(writing).length);
      return field.holds.text;
    },
    unsent: (): string => unsentOf(writing),
    back: (): number => backOf(writing),
    /** Words that were not sent come back. */
    takesBack(text: string): string {
      writing = takenBack(writing, text);
      field.holds = at(textOf(writing), 0);
      return field.holds.text;
    },
    moves: (from: number, to = from): void => void (field.holds = { text: field.holds.text, caret: [from, to] }),
    steps(...steps: Step[]): (string | null)[] {
      return steps.map((step) => {
        const next = stepped(writing, step, field.holds, () => field.said);
        if (next === null) return null;
        [writing, field.holds] = [next, next.left!];
        assert.equal(textOf(next), field.holds.text);
        return field.holds.text;
      });
    },
  };
  return field;
}

test("each step leads to the prompt before or after, and the last one to what was typed", () => {
  const one = field(["a", "b", "c"], "typed");
  assert.deepEqual(one.steps("before", "before", "after", "before", "before"), ["c", "b", "c", "b", "a"]);
  assert.deepEqual(one.steps("before"), [null], "nothing stands before the first");
  assert.deepEqual(one.steps("after", "after", "after"), ["b", "c", "typed"]);
  assert.deepEqual(one.steps("after"), [null], "nothing stands after what was typed");
  assert.deepEqual(one.steps("before"), ["c"], "and from there it goes back again");
  assert.deepEqual(field([]).steps("before", "after"), [null, null]);
});

test("a prompt that was changed stands in its place, and beside it stays what was typed", () => {
  const one = field(["a", "b", "c"], "typed");
  one.steps("before", "before");
  one.types("b, and more");
  assert.deepEqual(one.steps("after", "after", "after"), ["c", "typed", null]);
  assert.deepEqual(one.steps("before", "before", "before"), ["c", "b, and more", "a"]);
  one.types("a, and what was typed stays typed");
  assert.deepEqual(one.steps("after", "after", "after"), ["b, and more", "c", "typed"]);
});

test("once a prompt of the list is sent, what was typed stands in the field again", () => {
  for (const change of [null, "c, and more"]) {
    const one = field(["a", "b", "c"], "typed");
    one.steps("before");
    if (change !== null) one.types(change);
    assert.equal(one.sends(), "typed", `${change}`);
    one.moves(0);
    assert.deepEqual(one.steps("before", "after"), ["c", "typed"], "the list holds it as it was said");
    assert.equal(one.sends(), "", "what was typed is sent once");
    assert.deepEqual(one.steps("before", "after"), ["c", ""]);
  }
});

test("a prompt that was changed is reached also where the page holds it no more, or in other words", () => {
  const one = field(["old", "say it\n"], "typed");
  one.steps("before");
  one.types("say it, and more");
  assert.deepEqual(one.steps("after"), ["typed"]);
  one.said = ["old", "say it"];
  one.moves(0);
  assert.deepEqual(one.steps("before", "before", "before", "before"), ["say it, and more", "say it", "old", null]);
  one.said = ["older", "old", "say it", "new"];
  assert.deepEqual(one.steps("before", "before"), ["older", null], "older lines came");
  assert.deepEqual(one.steps("after", "after", "after", "after"), ["old", "say it", "say it, and more", "typed"]);
  one.moves(0);
  one.steps("before");
  assert.equal(one.sends(), "typed");
  one.moves(0);
  assert.deepEqual(one.steps("before"), ["new"], "it was sent");
});

test("words that were not sent come back before what was typed, and a prompt of before gives way to them", () => {
  const one = field(["a", "b"], "typed");
  assert.equal(one.back(), 0);
  one.steps("before", "before");
  assert.equal(one.back(), 2);
  one.types("a, and more");
  assert.equal(one.takesBack("not sent"), "not sent\n\ntyped");
  assert.equal(one.back(), 0);
  assert.deepEqual(one.steps("before", "before"), ["b", "a, and more"]);
  assert.equal(field(["a"]).takesBack("not sent"), "not sent");
});

test("what was not sent is what was typed and each prompt that was changed, and none that was only taken", () => {
  const one = field(["a", "b", "c"], "half a line");
  assert.equal(one.unsent(), "half a line");
  one.steps("before");
  assert.equal(one.unsent(), "half a line", "a prompt of before stands in the field");
  one.types("c, and more");
  one.moves(0);
  one.steps("before", "before");
  one.types("a, and more");
  assert.equal(one.unsent(), "half a line\n\nc, and more\n\na, and more");
  assert.equal(unsentOf(NOTHING), "");
});

test("a prompt of the list that the person emptied stands there as it was said", () => {
  const one = field(["a", "b"], "typed");
  one.steps("before");
  one.types(" ");
  one.moves(0);
  assert.deepEqual(one.steps("before"), ["a"]);
  assert.deepEqual(one.steps("after", "after"), ["b", "typed"]);
});

test("what the field holds goes before what the page was told of it", () => {
  const next = stepped(written(NOTHING, "ty"), "before", { text: "typed", caret: [0, 0] }, () => ["a"])!;
  assert.deepEqual([textOf(next), next.typed], ["a", "typed"]);
});

test("what is said meanwhile moves no step", () => {
  const one = field(["a", "b"]);
  one.steps("before");
  one.said = ["a", "b", "c", "d"];
  assert.deepEqual(one.steps("before", "after", "after"), ["a", "b", ""]);
  assert.deepEqual(one.steps("before"), ["d"]);
});

test("the steps go on where the page loaded older lines since", () => {
  const one = field(["c", "d"], "typed");
  one.steps("before", "before");
  one.said = ["a", "b", "c", "d", "e"];
  assert.deepEqual(one.steps("before", "before", "before"), ["b", "a", null]);
  assert.deepEqual(one.steps("after", "after", "after", "after"), ["b", "c", "d", "typed"]);
});

test("a prompt that the field holds already is no step", () => {
  assert.deepEqual(field(["a", "b"], "b").steps("before"), ["a"], "its words went back into the field");
  assert.deepEqual(field(["b"], "b").steps("before"), [null]);
  const one = field(["b"]);
  one.steps("before");
  one.types("b, and more");
  one.steps("after");
  one.types("b");
  one.moves(0);
  assert.deepEqual(one.steps("before"), ["b, and more"], "the person changed it");
});

test("a key moves the caret until it stands at the edge of the text", () => {
  const one = field(["a", "two\nlines"], "typed");
  one.types("typed");
  assert.deepEqual(one.steps("before"), [null], "the caret stands at the end of what was typed");
  one.moves(0, 3);
  assert.deepEqual(one.steps("before"), [null], "a part is marked");
  one.moves(0);
  assert.deepEqual(one.steps("before"), ["two\nlines"]);
  assert.deepEqual(one.holds.caret, [0, 0], "the same key goes on from here");
  one.moves(4);
  assert.deepEqual(one.steps("before", "after"), [null, null], "the person went into the text");
  one.moves(9);
  assert.deepEqual(one.steps("after"), ["typed"]);
  assert.deepEqual(one.holds.caret, [5, 5]);
});
