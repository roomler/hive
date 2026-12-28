// Where the person reads, on a page of the test's own whose rows have heights that the list learns only as
// they are drawn: it follows at the end, stands still anywhere else, and draws the rows near the window.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Port, Reading } from "../../src/transcript/list/reading.ts";

const WINDOW = 600;
/** What stands above and below the list on the page at first. */
const ABOVE = 200;
const UNDER = 50;

/** A page that holds the list, and the person who scrolls it. */
class Page implements Port {
  readonly reading = new Reading();
  y = 0;
  first = 0;
  end = 0;
  above = ABOVE;
  under = UNDER;
  window = WINDOW;
  /** The true height of a row. */
  readonly truth = (row: number): number => this.changed.get(row) ?? 40 + ((row * 37) & 127);
  readonly changed = new Map<number, number>();
  /** The rows whose true heights stand on the page. */
  readonly #drawn = new Set<number>();

  constructor(count: number) {
    this.end = count;
    this.reading.begin(0, count);
    this.reading.look(this);
    this.draw();
  }

  #total(): number {
    return this.above + this.reading.heights.top(this.reading.heights.end) + this.under;
  }
  /** A page that turned lower than the window stands is moved up by the browser. */
  scrolled = (): number => (this.y = Math.max(0, Math.min(this.y, this.#total() - this.window)));
  below = (): number => Math.max(0, this.#total() - this.window - this.y);
  height = (): number => this.window;
  start = (): number => this.above - this.y;
  to = (y: number): void => {
    this.y = Math.max(0, Math.min(y, this.#total() - this.window));
  };

  /** Draws the rows that the reading chose, until the same rows stay, as the list does. */
  draw(): void {
    for (let turn = 0; turn < 6; turn += 1) {
      const { from, to } = this.reading.drawn;
      this.#drawn.clear();
      for (let row = from; row < to; row += 1) {
        this.reading.heights.set(row, this.truth(row));
        this.#drawn.add(row);
      }
      this.reading.settle(this);
      if (this.reading.drawn.from === from && this.reading.drawn.to === to) return;
    }
  }

  /** The person scrolls by `by`: by the bar, of which the browser says nothing, or with what it tells. */
  scroll(by: number, hand = false): void {
    this.to(this.y + by);
    this.reading.scrolled(this, hand);
    this.draw();
  }

  /** What stands above and below the list grows, or shrinks first, which moves a page at its end up. */
  reshapes(above: number, under: number): void {
    this.above += Math.min(above, 0);
    this.under += Math.min(under, 0);
    this.scrolled();
    this.above += Math.max(above, 0);
    this.under += Math.max(under, 0);
  }

  /** What stands below the list is lower by `by` for a moment, which moves a page at its end up. */
  dips(by: number): void {
    this.reshapes(0, -by);
    this.under += by;
  }

  /** The page is lower by `by` for a moment and high again, and is looked at after each of the two where `looks`
   * says so, as the list does after a change outside it. The event of the browser's own move comes last. */
  dipsInTurns(by: number, looks: () => boolean): void {
    for (const under of [-by, by]) {
      this.reshapes(0, under);
      if (!looks()) continue;
      this.reading.scrolled(this, false, true);
      this.draw();
    }
    this.scroll(0);
  }

  /** Lines come: `older` at the start and `newer` at the end. */
  comes(older: number, newer: number): void {
    this.first -= older;
    this.end += newer;
    this.reading.grew(this.first, this.end);
    this.reading.look(this);
    this.draw();
  }

  /** Where a row stands in the window. */
  place(row: number): number {
    return ABOVE + this.reading.heights.top(row) - this.y;
  }

  /** Whether each row that the window shows is drawn. */
  whole(): boolean {
    for (let row = this.first; row < this.end; row += 1) {
      const at = this.place(row);
      if (at < WINDOW && at + this.reading.heights.height(row) > 0 && !this.#drawn.has(row)) return false;
    }
    return true;
  }
}

test("it opens at the end, and a line that comes moves it on to the new end", () => {
  const page = new Page(3_000);
  assert.equal(page.below(), 0);
  assert.ok(page.whole());
  for (let n = 0; n < 5; n += 1) {
    page.comes(0, 1);
    assert.equal(page.below(), 0, "the end stays in sight");
    assert.equal(page.reading.below, 0);
  }
});

test("a person who scrolled up is not pulled down by a line that comes, and is told how many came", () => {
  const page = new Page(3_000);
  page.scroll(-3);
  const y = page.y;
  page.comes(0, 2);
  page.comes(0, 1);
  assert.equal(page.y, y, "a move of three pixels is enough");
  assert.equal(page.reading.below, 3);
  page.scroll(page.below());
  assert.equal(page.reading.below, 0, "the end was reached");
  page.comes(0, 1);
  assert.equal(page.below(), 0, "and is followed again");
});

test("the row under the eye stays where it is while older lines come above it and the rows turn out higher or lower", () => {
  const page = new Page(200);
  page.scroll(-6_000);
  for (let n = 0; n < 4; n += 1) {
    const row = page.reading.heights.rowAt(page.y - ABOVE);
    const at = page.place(row);
    page.comes(50, 1);
    assert.ok(Math.abs(page.place(row) - at) < 1, `row ${row} stood at ${at} and stands at ${page.place(row)}`);
    page.changed.set(row - 1, 900 + n);
    page.draw();
    assert.ok(Math.abs(page.place(row) - at) < 1, "a row above it grew");
    assert.ok(page.whole());
    page.scroll(-700);
  }
});

test("a page at its very top stays there while a line comes over the list, and older lines leave the row in sight where it was", () => {
  const page = new Page(200);
  page.scroll(-1_000_000);
  assert.equal(page.y, 0);
  for (const by of [25, 40, -25]) {
    page.reshapes(by, 0);
    page.draw();
    assert.equal(page.y, 0, `${by} pixels over the list`);
  }
  // Where the first row stands in the window, with what stands over the list now.
  const at = page.start() + page.reading.heights.top(0);
  page.comes(50, 0);
  assert.ok(Math.abs(page.start() + page.reading.heights.top(0) - at) < 1, "older lines come above the row in sight");
  assert.ok(page.y > 1_000);
  // A person who left the top, by however little, keeps the row where it is.
  page.scroll(-1_000_000);
  page.scroll(10);
  page.reshapes(25, 0);
  page.draw();
  assert.equal(page.y, 35);
});

test("the row under the eye stays where it is while a row comes between two others, above it or below it", () => {
  const page = new Page(300);
  page.scroll(-6_000);
  const { from, to } = page.reading.drawn;
  const was = page.place(from + 5);
  const between = (row: number): void => {
    page.end += 1;
    page.reading.inserted(row);
  };
  // The true heights go by the number, so the rows after the one that comes keep theirs by what was measured.
  const heights = Array.from({ length: to - from }, (_, n) => page.reading.heights.height(from + n));
  between(from + 2);
  for (const [n, height] of heights.entries()) assert.equal(page.reading.heights.height(from + n + (n < 2 ? 0 : 1)), height);
  page.reading.settle(page);
  assert.equal(page.place(from + 6), was);
  between(to + 3);
  page.reading.settle(page);
  assert.equal(page.place(from + 6), was);
  assert.equal(page.reading.follows, false);
});

test("the oldest rows go while the end is followed, and the page stays at its end", () => {
  const page = new Page(3_000);
  page.first = 2_000;
  page.end += 1;
  page.reading.grew(page.first, page.end);
  page.reading.look(page);
  page.draw();
  assert.deepEqual([page.reading.heights.first, page.reading.heights.end, page.below(), page.reading.below], [2_000, 3_001, 0, 0]);
  assert.ok(page.whole());
  page.scroll(-4_000);
  page.comes(50, 0);
  assert.ok(page.whole() && page.reading.heights.first === 1_950);
});

test("only the rows within a window of the window are drawn, wherever it stands and however many there are", () => {
  for (const count of [500, 20_000]) {
    const page = new Page(count);
    for (const by of [0, -5_000, -20_000, 9_000]) {
      page.scroll(by);
      const { from, to } = page.reading.drawn;
      assert.ok(page.whole());
      assert.ok(to - from <= (3 * WINDOW) / 40 + 2, `${to - from} rows of ${count}`);
    }
  }
});

test("a text at the end that is opened is read from its start, and one that is folded gives its room back", () => {
  const page = new Page(100);
  const row = page.end - 1;
  const at = page.place(row);
  page.reading.stay(page);
  page.changed.set(row, 5_000);
  page.draw();
  assert.ok(Math.abs(page.place(row) - at) < 1, "the end is not followed into the text");
  page.scroll(2_000);
  page.reading.toRow(row);
  page.changed.set(row, 90);
  page.draw();
  assert.ok(page.place(row) >= -1 && page.place(row) < WINDOW, "the row is in sight");
});

test("an end that is in sight only while the rows after are taken to be lower than they are is not followed", () => {
  const reading = new Reading();
  reading.begin(0, 6);
  let y = 0;
  const total = (): number => reading.heights.top(6);
  const port: Port = { scrolled: () => y, below: () => Math.max(0, total() - WINDOW - y), height: () => WINDOW, start: () => -y, to: (to) => void (y = to) };
  reading.stay(port);
  reading.drawn = { from: 0, to: 1 };
  assert.equal(port.below(), 0, "six rows that nobody measured are lower than the window");
  reading.settle(port);
  assert.deepEqual([reading.follows, reading.drawn], [false, { from: 0, to: 6 }]);
  for (let row = 0; row < 6; row += 1) reading.heights.set(row, 300);
  reading.settle(port);
  assert.deepEqual([reading.follows, y], [false, 0]);
});

test("the button goes to the end, and a page that holds less than a window follows as well", () => {
  const page = new Page(3_000);
  page.scroll(-40_000);
  page.comes(0, 7);
  page.reading.toEnd();
  page.reading.look(page);
  page.draw();
  assert.deepEqual([page.below(), page.reading.below], [0, 0]);
  const short = new Page(1);
  short.reading.stay(short);
  short.draw();
  short.comes(0, 40);
  assert.equal(short.below(), 0, "nothing was below it");
});

test("a page that the browser moved, as a line went under the list and one came over it, follows its end on", () => {
  for (const [above, under] of [[25, -9], [25, -25], [-9, 25]] as const) {
    const page = new Page(3_000);
    page.reshapes(above, under);
    assert.ok(page.below() > 2, "the end is out of sight, though nobody moved the page");
    assert.equal(page.reading.scrolled(page, false), false);
    assert.deepEqual([page.below(), page.reading.follows], [0, true], `${above} above and ${under} below`);
    page.draw();
    page.comes(0, 2);
    assert.deepEqual([page.below(), page.reading.below], [0, 0]);
    page.scroll(-120);
    assert.equal(page.reading.follows, false, "a page that keeps its shape is moved by the person alone");
  }
  const grown = new Page(3_000);
  grown.window += 400;
  grown.reshapes(25, -9);
  assert.equal(grown.reading.scrolled(grown, false), false);
  assert.deepEqual([grown.below(), grown.reading.follows], [0, true], "a window that grew moves the page up as well");
  for (const [by, hand, why] of [
    [-120, true, "a person who turned the wheel moved it, whatever came meanwhile"],
    [-ABOVE - UNDER - 1, false, "no line that went can have moved it so far"],
    [-1_000_000, false, "nor to its start"],
  ] as const) {
    const page = new Page(3_000);
    page.reshapes(25, 0);
    page.scroll(by, hand);
    assert.equal(page.reading.follows, false, why);
    page.comes(0, 2);
    assert.equal(page.reading.below, 2);
  }
});

test("a page that was lower for a moment and is as high as before follows its end on, where the look knows of a change", () => {
  for (const by of [9, UNDER]) {
    const page = new Page(3_000);
    page.dips(by);
    assert.equal(page.below(), by, "the browser moved the page up, and its shape is the same again");
    assert.equal(page.reading.scrolled(page, false, true), false);
    assert.deepEqual([page.below(), page.reading.follows], [0, true], `${by} below`);
    page.comes(0, 2);
    assert.deepEqual([page.below(), page.reading.below], [0, 0]);
    page.scroll(-by);
    assert.equal(page.reading.follows, false, "the next move without a change is the person's, as short as it is");
  }
  for (const [by, hand] of [[-9, true], [-ABOVE - UNDER - 1, false]] as const) {
    const page = new Page(3_000);
    page.to(page.y + by);
    assert.equal(page.reading.scrolled(page, hand, true), true);
    assert.equal(page.reading.follows, false, "with the hand, or further than the browser can have moved it");
  }
});

test("a person who scrolled up a little stays there where the page is lower for a moment, whether or not it is looked at meanwhile", () => {
  for (const by of [3, 9, 20]) {
    const page = new Page(3_000);
    page.scroll(-by);
    page.dipsInTurns(24, () => page.reading.follows);
    const y = page.y;
    assert.deepEqual([page.reading.follows, page.below()], [false, 24], `${by} up: the browser alone moved the page, and up`);
    page.comes(0, 3);
    assert.deepEqual([page.y, page.reading.below], [y, 3], `${by} up`);
    const looked = new Page(3_000);
    looked.scroll(-by);
    looked.dipsInTurns(24, () => true);
    assert.deepEqual([looked.reading.follows, looked.below()], [false, by], "the end came to the person, who is back at their place");
    looked.comes(0, 3);
    assert.deepEqual([looked.reading.follows, looked.reading.below], [false, 3], `${by} up, and looked at`);
  }
  const page = new Page(3_000);
  page.dipsInTurns(24, () => page.reading.follows);
  assert.deepEqual([page.reading.follows, page.below()], [true, 0], "a page at its end follows it on");
});

test("an end that came up to the person is followed again once a line comes or they go to it, and a text that is folded there shows it as before", () => {
  // The size of the page tells of it alone (`draw`), or the event of the browser's move comes first (`scroll`).
  // The last two are up by as much as the page gets lower, or by a pixel more, so that nothing moves them.
  for (const [by, told] of [[3, false], [3, true], [24, false], [25, false]] as const) {
    const lowered = (): Page => {
      const page = new Page(3_000);
      page.scroll(-by);
      page.reshapes(0, -24);
      if (told) page.scroll(0);
      page.draw();
      page.draw();
      assert.deepEqual([page.reading.follows, page.below() <= 2], [false, true], `${by} up, and the page 24 lower`);
      return page;
    };
    const line = lowered();
    line.comes(0, 2);
    assert.deepEqual([line.reading.follows, line.below(), line.reading.below], [true, 0, 0], "a line comes while the end is in sight");
    const key = lowered();
    key.reading.jump(key, "end");
    key.reshapes(0, 24);
    key.draw();
    assert.deepEqual([key.reading.follows, key.below()], [true, 0], "the key End");
    const away = lowered();
    away.scroll(-40, true);
    const y = away.y;
    away.reshapes(0, 24);
    away.draw();
    assert.deepEqual([away.reading.follows, away.y], [false, y], "the person goes on from where the page stands");
  }
  const page = new Page(100);
  const row = page.end - 1;
  page.changed.set(row, 500);
  page.reading.stay(page);
  page.draw();
  assert.equal(page.reading.follows, false);
  page.changed.set(row, 60);
  page.draw();
  assert.deepEqual([page.reading.follows, page.below()], [true, 0], "the rows got lower, and not what stands outside them");
});

test("a jump holds against a glide that began before it, and the next move of the person ends the hold", () => {
  const page = new Page(3_000);
  const steps = (by: number): void => {
    for (let step = 0; step < 5; step += 1) page.scroll(by);
  };
  page.reading.jump(page, "end");
  page.draw();
  steps(-120);
  assert.deepEqual([page.below(), page.reading.follows], [0, true], "the glide of PageUp leads away from no end");
  page.comes(0, 2);
  assert.deepEqual([page.below(), page.reading.below], [0, 0], "and lines that come are followed");
  page.reading.freed();
  page.scroll(-120);
  assert.equal(page.reading.follows, false);
  assert.ok(page.below() > 100);
  page.comes(0, 3);
  assert.equal(page.reading.below, 3);
  page.reading.jump(page, "end");
  assert.deepEqual([page.reading.below, page.reading.follows], [0, true], "nothing is below from the moment of the jump");
  page.draw();
  page.reading.jump(page, "start");
  assert.deepEqual([page.y, page.reading.follows], [0, false], "nothing is followed from the moment of the jump");
  page.draw();
  steps(120);
  assert.equal(page.y, 0, "the glide of PageDown leads away from no start");
  page.comes(0, 2);
  assert.deepEqual([page.y, page.reading.below], [0, 2]);
  page.scroll(0.4);
  assert.equal(page.y, 0, "nor does a last step of less than a pixel");
  page.comes(50, 0);
  assert.deepEqual([page.y, page.reading.follows], [0, false], "lines that come above leave the page at the start");
  page.reading.freed();
  page.draw();
  assert.equal(page.y, 0, "and the end of the hold moves nothing");
  page.comes(50, 0);
  assert.ok(page.y > 1_000, "after the hold what is read stays in its place");
  page.reading.jump(page, "start");
  page.reading.freed();
  page.draw();
  assert.equal(page.y, 0, "a hold that ends before the rows are drawn leaves the page at the start");
  page.scroll(120);
  assert.equal(page.y, 120);
});

test("a jump to the start of a conversation that is all in sight follows on", () => {
  const page = new Page(3);
  page.reading.jump(page, "start");
  page.draw();
  assert.equal(page.reading.follows, true);
  page.comes(0, 40);
  assert.deepEqual([page.below(), page.reading.below], [0, 0]);
});
