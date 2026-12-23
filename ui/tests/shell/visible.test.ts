// A text of an agent as the page writes it: every character that hides, or that turns the text around it,
// stands as its escape, and white space that a person reads as such stays.

import assert from "node:assert/strict";
import { test } from "node:test";

import { visible } from "../../src/shell/visible.ts";

test("a control character, a mark of direction and a character that is not seen stand as their escapes", () => {
  const cases: [string, string][] = [
    ["\u{1b}[31mred\u{1b}[0m", "\\u{1b}[31mred\\u{1b}[0m"],
    ["\u{202e}txt.eci\u{202c}", "\\u{202e}txt.eci\\u{202c}"],
    ["a\u{200b}b\u{2028}c\u{3164}d\u{e0041}", "a\\u{200b}b\\u{2028}c\\u{3164}d\\u{e0041}"],
    ["bell\u{7} back\u{8} alone\r", "bell\\u{7} back\\u{8} alone\\u{d}"],
  ];
  for (const [text, shown] of cases) assert.equal(visible(text), shown);
});

test("lines, tabs and the letters of every script stay as they are", () => {
  for (const text of ["one\n\ttwo", "grüße", "שלום", "<b>bold</b> &amp;"]) assert.equal(visible(text), text);
  assert.equal(visible("one\r\ntwo"), "one\ntwo", "the two ends of a line are one");
});
