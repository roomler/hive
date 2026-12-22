// A text of the conversation as the page writes it: what is not seen stands as its escape, by the list that
// the terminal goes by as well, and an emoji stays an emoji.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { visible } from "../../src/shell/visible.ts";
import { readable } from "../../src/transcript/model/readable.ts";

/** The first and the last code point of each range that is not seen. */
const UNSEEN = (JSON.parse(readFileSync(new URL("./fixtures/unseen.json", import.meta.url), "utf8")) as { unseen: [string, string][] }).unseen;

test("the characters that stand as their escapes are those of the list, each of them and no other", () => {
  const listed = new Set(UNSEEN.flatMap(([from, to]) => Array.from({ length: Number.parseInt(to, 16) - Number.parseInt(from, 16) + 1 }, (_, n) => Number.parseInt(from, 16) + n)));
  const wrong: string[] = [];
  for (let code = 0; code <= 0x10ffff; code += 1) {
    // A half of a pair is no character, and a new line and a tab are read as such.
    if ((code >= 0xd800 && code < 0xe000) || code === 0x9 || code === 0xa) continue;
    const one = String.fromCodePoint(code);
    if (visible(one) !== (listed.has(code) ? `\\u{${code.toString(16)}}` : one)) wrong.push(code.toString(16));
  }
  assert.deepEqual(wrong, []);
});

test("an emoji stays an emoji, and the character that it is written with hides nothing", () => {
  for (const whole of ["I \u{2764}\u{fe0f} it", "\u{26a0}\u{fe0f} late", "1\u{fe0f}\u{20e3} first", "\u{1f44d}"]) assert.equal(readable(whole), whole);
  for (const [text, shown] of [
    ["\u{2764}\u{fe0f}\u{fe0f}", "\u{2764}\u{fe0f}\\u{fe0f}"],
    ["a\u{fe0f}b", "a\\u{fe0f}b"],
    ["1\u{fe0f}2", "1\\u{fe0f}2"],
    ["\u{fe0f}", "\\u{fe0f}"],
    ["\u{2764}\u{fe0e}\u{e0100}\u{34f}", "\u{2764}\\u{fe0e}\\u{e0100}\\u{34f}"],
    ["\u{1b}[31m\u{2764}\u{fe0f}\u{202e}\r\n", "\\u{1b}[31m\u{2764}\u{fe0f}\\u{202e}\n"],
  ] as const) assert.equal(readable(text), shown);
});
