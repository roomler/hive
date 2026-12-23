// The items held: each once, in the order of the file, with a number that stays while lines come on both
// ends, an item that comes again in the place where it stood, and a line that comes at the work of one line.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { TranscriptItem } from "../../src/api/generated.ts";
import { Held } from "../../src/transcript/read/held.ts";
import { item, line, lines, shown } from "./items.ts";

const ids = (held: Held): string[] => Array.from({ length: held.end - held.first }, (_, n) => held.at(held.first + n).id);

test("items keep their order and their numbers while lines come on both ends, each once", () => {
  const held = new Held();
  assert.equal(held.append(lines(10, 12)), 3);
  assert.equal(held.append(lines(12, 13)), 1);
  held.prepend(lines(8, 10));
  assert.deepEqual(ids(held), ["8.0", "9.0", "10.0", "11.0", "12.0", "13.0"]);
  assert.deepEqual([held.first, held.end], [-2, 4]);
  assert.equal(held.at(0).id, "10.0", "the number of an item stays");
  held.clear();
  assert.deepEqual([held.first, held.end, held.epoch], [0, 0, 1]);
  assert.equal(held.append([line(10)]), 1, "what was dropped may come again");
});

test("an item that comes again takes the place of the one of its id, where that one stood", () => {
  const held = new Held();
  held.append(lines(10, 12));
  held.prepend([item("9.0", { kind: "call", call: "c", tool: shown("vault-word"), input: shown("{}") })]);
  const result = item("12.1", { kind: "result", call: "c", outcome: "ok", text: shown("x") });
  assert.equal(held.append([item("11.0", { kind: "words", text: shown("Known by now.") }), item("9.0", { kind: "call", call: "c", tool: shown("handle"), input: shown("{}") }), result]), 1, "one is new");
  assert.deepEqual(ids(held), ["9.0", "10.0", "11.0", "12.0", "12.1"]);
  assert.deepEqual(held.at(1).content, { kind: "words", text: shown("Known by now.") });
  assert.equal(held.toolOf(result)?.text, "handle", "nothing of the old one stays");
  held.prepend([item("8.0", { kind: "other" }), item("10.0", { kind: "other" })]);
  assert.deepEqual([ids(held)[0], held.at(0).content.kind, held.first], ["8.0", "words", -2], "a page of older lines may be the older state");
});

test("an item that comes again and is not held stands after the one before it in its frame, or is passed over", () => {
  const held = new Held();
  held.append([line(10), item("11.0", { kind: "other" }), line(12)]);
  held.prepend([line(9)]);
  const three = ["11.0", "11.1", "11.2"].map((id) => item(id, { kind: "words", text: shown(`Now ${id} is read.`) }));
  held.again(three);
  assert.deepEqual(ids(held), ["9.0", "10.0", "11.0", "11.1", "11.2", "12.0"]);
  assert.equal(held.at(1).content.kind, "words");
  assert.deepEqual([held.first, held.inserted(), held.inserted()], [-1, [2, 3], []]);
  held.again([line(12), item("12.1", { kind: "other" })]);
  held.again([line(3), item("3.1", { kind: "other" })]);
  held.again([item("4.0", { kind: "other" }), line(9), item("9.1", { kind: "other" })]);
  assert.deepEqual(ids(held), ["9.0", "9.1", "10.0", "11.0", "11.1", "11.2", "12.0", "12.1"], "a line older than what is held has no place");
  held.again([line(12)]);
  assert.equal(held.append([line(13), line(12)]), 1, "each is found by its number still");
  assert.deepEqual(ids(held).slice(-3), ["12.0", "12.1", "13.0"]);
});

test("the oldest items go, those after them keep their numbers, and they come again as any older ones", () => {
  const held = new Held();
  held.append([item("1.0", { kind: "call", call: "c", tool: shown("Count"), input: shown("{}") }), ...lines(2, 6)]);
  held.drop(3);
  assert.deepEqual([ids(held), held.first, held.end, held.at(3).id, held.numberOf("5.0"), held.has("1.0")], [["4.0", "5.0", "6.0"], 3, 6, "4.0", 4, false]);
  held.prepend(lines(2, 4));
  held.append(lines(7, 7));
  assert.deepEqual([ids(held), held.first], [["2.0", "3.0", "4.0", "5.0", "6.0", "7.0"], 1]);
});

test("a result keeps the name of its tool after its call was dropped, and the name goes with the result", () => {
  const held = new Held();
  const result = item("3.0", { kind: "result", call: "c", outcome: "ok", text: shown("x") }, "tool");
  held.append([item("1.0", { kind: "call", call: "c", tool: shown("Count"), input: shown("{}") }), ...lines(2, 2), result, ...lines(4, 4)]);
  held.drop(2);
  assert.deepEqual([ids(held), held.toolOf(result)?.text], [["3.0", "4.0"], "Count"]);
  held.drop(3);
  assert.equal(held.toolOf(result), null);
});

test("a result names the tool of its call, also where the call came later with an older page", () => {
  const held = new Held();
  const result = item("5.0", { kind: "result", call: "call_1", outcome: "ok", text: shown("three") }, "tool");
  held.append([result]);
  assert.equal(held.toolOf(result), null);
  held.prepend([item("4.0", { kind: "call", call: "call_1", tool: shown("Count"), input: shown("{}") })]);
  assert.equal(held.toolOf(result)?.text, "Count");
  assert.equal(held.toolOf(line(1)), null);
});

test("a line that comes reads that line alone, however many are held", () => {
  const reads = (count: number): number => {
    let read = 0;
    const counting = (one: TranscriptItem): TranscriptItem =>
      new Proxy(one, {
        get(target, name) {
          read += 1;
          return Reflect.get(target, name);
        },
      });
    const held = new Held();
    held.append(lines(1, count).map(counting));
    read = 0;
    held.append([counting(line(count + 1))]);
    return read;
  };
  assert.equal(reads(100), reads(20_000));
});
