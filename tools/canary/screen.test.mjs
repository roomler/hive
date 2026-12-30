// Tests of the screen that a terminal makes of what a program writes. Run: node --test tools/canary/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { screenOfSize } from "./screen.mjs";

/** The rows that a small terminal shows once the parts are written, without the empty ones at the end. */
const rows = (/** @type {string[]} */ ...parts) => {
  const screen = screenOfSize({ columns: 20, rows: 5 });
  for (const part of parts) screen.write(part);
  return screen.text().replace(/\n+$/, "").split("\n");
};

test("a screen drawn over another by the letters that differ alone reads whole", () => {
  // The harness leaves out a letter of a word where the screen before holds it in that place already.
  assert.deepEqual(rows("Light mode here\r\n", "\x1b[H", "Night\x1b[1Cm\x1b[1Cve"), ["Night move here"]);
  assert.deepEqual(rows("one two three", "\x1b[1;5H\x1b[31mTWO\x1b[0m"), ["one TWO three"]);
});

test("the cursor moves, and stays on the screen", () => {
  assert.deepEqual(rows("a\x1b[2;3Hb\x1b[Ac\x1b[2Bd\x1b[3De\x1b[1Gf\x1b[4dg"), ["a  c", "  b", "f e d", " g"]);
  assert.deepEqual(rows("a\x1b[99;99Hz\x1b[H\x1b[9A\x1b[9Db"), ["b", "", "", "", "                   z"]);
  assert.deepEqual(rows("ab\bc\r\n\tT\x1b7\x1b[1;1HX\x1b8U"), ["Xc", "        TU"]);
  assert.deepEqual(rows("a\x1b[Eb\x1b[Fc\x1b[s\x1b[4;1Hd\x1b[uz"), ["cz", "b", "", "d"]);
});

test("what is cleared, inserted and deleted is so on the screen", () => {
  assert.deepEqual(rows("abcdef\x1b[1;3H\x1b[K"), ["ab"]);
  assert.deepEqual(rows("abcdef\x1b[1;3H\x1b[1K"), ["   def"]);
  assert.deepEqual(rows("a\r\nb\r\nc\x1b[2;1H\x1b[J"), ["a"]);
  assert.deepEqual(rows("a\r\nb\r\nc\x1b[2;1H\x1b[1J"), ["", "", "c"]);
  assert.deepEqual(rows("a\r\nb\x1b[2Jc"), ["", " c"]);
  assert.deepEqual(rows("abcdef\x1b[1;2H\x1b[2P"), ["adef"]);
  assert.deepEqual(rows("abc\x1b[1;2H\x1b[2@"), ["a  bc"]);
  assert.deepEqual(rows("abcdef\x1b[1;2H\x1b[2X"), ["a  def"]);
  assert.deepEqual(rows("a\r\nb\r\nc\x1b[1;1H\x1b[L"), ["", "a", "b", "c"]);
  assert.deepEqual(rows("a\r\nb\r\nc\x1b[1;1H\x1b[M"), ["b", "c"]);
  const five = "1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r";
  assert.deepEqual(rows(`${five}\x1b[3;1H\x1b[L`), ["1", "2", "", "3", "5"], "a line put in moves those of the region alone");
  assert.deepEqual(rows(`${five}\x1b[3;1H\x1b[M`), ["1", "2", "4", "", "5"], "and so does one taken out");
  for (const row of [1, 5]) for (const what of ["L", "M"]) assert.deepEqual(rows(`${five}\x1b[${row};1H\x1b[${what}`), ["1", "2", "3", "4", "5"], `${what} in the row ${row}, out of the region, does nothing`);
});

test("a full row goes on in the next, and the screen scrolls at its end", () => {
  assert.deepEqual(rows("12345678901234567890"), ["12345678901234567890"]);
  assert.deepEqual(rows("12345678901234567890x"), ["12345678901234567890", "x"]);
  assert.deepEqual(rows("12345678901234567890\r\nx"), ["12345678901234567890", "x"], "a row that is just full takes no row of its own");
  assert.deepEqual(rows("1\r\n2\r\n3\r\n4\r\n5\r\n6"), ["2", "3", "4", "5", "6"]);
  assert.deepEqual(rows("1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r\x1b[4;1H\n6"), ["1", "3", "4", "6", "5"], "a region scrolls alone");
  assert.deepEqual(rows("1\r\n2\x1b[H\x1bM0"), ["0", "1", "2"]);
});

test("the second screen starts empty and leaves the first as it was", () => {
  assert.deepEqual(rows("first\x1b[?1049h\x1b[Hsecond"), ["second"]);
  assert.deepEqual(rows("first\x1b[?1049h\x1b[Hsecond\x1b[?1049l"), ["first"]);
  assert.deepEqual(rows("first\x1b[?1049;25h\x1b[Hsecond"), ["second"], "two modes in one sequence");
  assert.deepEqual(rows("first\x1b[?25;1049h\x1b[Hsecond\x1b[?2004;1049l"), ["first"], "in either order");
  assert.deepEqual(rows("first\x1b[?1049h\x1b[4;9Hsecond\x1b[?1049l+"), ["first+"], "the cursor is where it was on the first screen");
  assert.deepEqual(rows("first\x1b[?47h\x1b[2;1Hsecond\x1b[?47l+"), ["first", "      +"], "and stays where the older mode leaves it");
});

test("a reset starts an empty screen, with its whole height as the region that scrolls and no second screen", () => {
  assert.deepEqual(rows("ab\r\ncd\x1bcx"), ["x"]);
  assert.deepEqual(rows("1\x1b[2;3r\x1bc1\r\n2\r\n3\r\n4\r\n5\r\n6"), ["2", "3", "4", "5", "6"]);
  assert.deepEqual(rows("first\x1b[?1049hsecond\x1bcx\x1b[?1049l"), ["x"]);
});

test("a sequence that does not end is kept for its end up to a bound, and is text beyond it", () => {
  assert.deepEqual(rows(`\x1b[${"1".repeat(100)}`), [""]);
  assert.match(rows(`\x1b[${"1".repeat(10_000)}`)[0], /^1+$/);
});

test("a sequence that is cut between two parts is one, and one that changes no letter is passed over", () => {
  assert.deepEqual(rows("a\x1b", "[1", ";5Hb"), ["a   b"]);
  assert.deepEqual(rows("a\x1b]0;a title", " cut\x07b\x1b]8;;https://example.invalid\x1b", "\\c"), ["abc"]);
  assert.deepEqual(rows("\x1b[?25l\x1b[1;38;5;4ma\x1b[0m\x1b[>1u\x1b(Bb\x1b[?2026h\x1bPq;x\x1b\\c"), ["abc"]);
});

test("a string of the terminal is no text of the screen, wherever it is cut", () => {
  // Those of the device, of the operating system, and the kinds SOS, PM and APC, each with its own end.
  for (const kind of ["P", "]", "X", "^", "_"]) {
    for (const end of ["\x1b\\", "\x07"]) {
      const text = `a\x1b${kind}+q544e;1 Trust${end}bc`;
      for (let at = 0; at <= text.length; at++) assert.deepEqual(rows(text.slice(0, at), text.slice(at)), ["abc"], `${JSON.stringify(text)} cut at ${at}`);
      assert.deepEqual(rows(...text), ["abc"], "in single letters");
    }
    assert.deepEqual(rows(`a\x1b${kind}${"long ".repeat(2_000)}`, `${"long ".repeat(2_000)}\x1b\\b`), ["ab"], "of any length");
    assert.deepEqual(rows(`a\x1b${kind}cut short\x1b[1;5Hb`), ["a   b"], "a sequence that starts in it ends it, and is done");
  }
});

test("a letter of two cells takes two, and a mark on a letter none", () => {
  assert.deepEqual(rows("\u4e2d\u{1f600}x\x1b[1;5Hy"), ["\u4e2d\u{1f600}y"]);
  assert.deepEqual(rows("e\u0301x\x1b[1;2Hy"), ["ey"]);
  // One that is cut in two shows neither half, and what stands behind it keeps its place.
  const wide = "\u4e2db";
  assert.deepEqual(rows(`${wide}\x1b[1;1Ha`), ["a b"], "a letter on its first cell");
  assert.deepEqual(rows(`${wide}\x1b[1;2Ha`), [" ab"], "a letter on its second cell");
  assert.deepEqual(rows(`x${wide}\x1b[1;1H\u4e2d`), ["\u4e2d b"], "a letter of two cells over its first cell");
  assert.deepEqual(rows(`${wide}\x1b[1;2H\x1b[X`), ["  b"], "a clear of one cell");
  assert.deepEqual(rows(`${wide}\x1b[1;1H\x1b[P`), [" b"], "a cell taken out");
  assert.deepEqual(rows(`${wide}\x1b[1;2H\x1b[@`), ["   b"], "a cell put in");
  assert.deepEqual(rows("\x1b[1;19H\u4e2d\x1b[1;1H\x1b[@x"), ["x"], "half pushed over the end");
});
