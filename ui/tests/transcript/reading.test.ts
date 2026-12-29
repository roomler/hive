// Where the person reads, on a page of the test's own whose rows have heights that the list learns only as
// they are drawn: it follows at the end, stands still anywhere else, and draws the rows near the window.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Port, Reading } from "../../src/transcript/list/reading.ts";

const WINDOW = 600;
/** What stands above and below the list on the page at first. */
const ABOVE = 200;
const UNDER = 50;
/** How many courses are drawn. */
const COURSES = 20_000;

/** Numbers from 0 to 1, the same for the same seed. Seeds that are near each other begin far from each other. */
function drawn(seed: number): () => number {
  let state = (seed * 1_000_003) % 2_147_483_647;
  return () => (state = (state * 48_271) % 2_147_483_647) / 2_147_483_647;
}

/** A page that holds the list, and the person who scrolls it. */
class Page implements Port {
  readonly reading = new Reading();
  y = 0;
  first = 0;
  end = 0;
  above = ABOVE;
  under = UNDER;
  window = WINDOW;
  /** Whether a glide of the browser runs. */
  glides = false;
  /** Whether a glide ends wherever the page is put, as in Chromium and WebKit, or only where that moves the page, as in
   * Firefox. */
  stops = false;
  /** The true height of a row. */
  readonly truth = (row: number): number => this.changed.get(row) ?? this.low + ((row * 37) & (this.low < 40 ? 31 : 127));
  readonly changed = new Map<number, number>();
  /** The rows whose true heights stand on the page. */
  readonly #drawn = new Set<number>();

  /** How low a row may be. */
  readonly low: number;

  constructor(count: number, low = 40) {
    this.end = count;
    this.low = low;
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
    const was = this.y;
    this.y = Math.max(0, Math.min(y, this.#total() - this.window));
    if (this.stops || this.y !== was) this.glides = false;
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
  page.scroll(-2, true);
  page.reshapes(0, 20);
  page.draw();
  assert.equal(page.below(), 0, "two pixels above the end is the end");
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

test("a glide in steps of less than a pixel reaches the end and leaves it as one move does", () => {
  const glides = (page: Page, by: number, step: number): void => {
    for (let gone = 0; gone < Math.abs(by); gone += step) page.scroll(Math.sign(by) * step);
  };
  for (const step of [0.05, 0.4, 0.9]) {
    for (const by of [3, 9]) {
      const page = new Page(3_000);
      page.scroll(-by);
      page.comes(0, 2);
      page.scroll(page.below() - by);
      assert.equal(page.reading.below, 2);
      glides(page, by + 1, step);
      assert.deepEqual([page.reading.follows, page.reading.below], [true, 0], `${by} down in steps of ${step}`);
      page.comes(0, 1);
      assert.deepEqual([page.below(), page.reading.below], [0, 0], "a line that comes is followed");
      glides(page, -by, step);
      const y = page.y;
      page.comes(0, 2);
      assert.ok(Math.abs(page.y - y) < 1, `${by} up in steps of ${step}: the page went from ${y} to ${page.y}`);
      assert.deepEqual([page.reading.follows, page.reading.below], [false, 2]);
    }
  }
  const top = new Page(3_000);
  top.scroll(-1_000_000);
  glides(top, 9, 0.4);
  assert.ok(top.y >= 9, "and it leaves the top of the page, where the rows are measured at each step");
});

test("a person a little above the end is back at their place where the page gets high again in parts, or a line comes over the list", () => {
  for (const by of [3, 9, 20]) {
    for (const parts of [[12, 12], [23, 1], [1, 1, 22]]) {
      for (const looked of [false, true]) {
        const page = new Page(3_000);
        page.scroll(-by);
        const y = page.y;
        for (const part of [-24, ...parts]) {
          page.reshapes(0, part);
          if (looked) page.reading.scrolled(page, false);
          page.draw();
        }
        assert.deepEqual([page.reading.follows, page.y, page.below()], [false, y, by], `${by} up, and ${parts.join(" and ")} higher${looked ? ", looked at before the place is taken" : ""}`);
        page.comes(0, 2);
        assert.deepEqual([page.y, page.reading.below], [y, 2]);
      }
    }
    const page = new Page(3_000);
    page.scroll(-by);
    const y = page.y;
    for (const [above, under] of [[0, -24], [20, 0], [0, 24]] as const) {
      page.reshapes(above, under);
      page.draw();
      page.scroll(0);
    }
    assert.deepEqual([page.reading.follows, page.y], [false, y + 20], `${by} up, and a line over the list`);
  }
});

test("nothing is said to be below a person whose end came in sight, and one who turns down there is at the end", () => {
  const unseen = (): Page => {
    const page = new Page(3_000);
    page.scroll(-300);
    page.comes(0, 2);
    page.scroll(page.below() - 10);
    assert.equal(page.reading.below, 2);
    page.reading.down(page);
    assert.deepEqual([page.reading.follows, page.reading.below], [false, 2], "the end is out of sight, and the page can move");
    page.reshapes(0, -24);
    page.draw();
    assert.deepEqual([page.below(), page.reading.follows, page.reading.below], [0, false, 0], "the end is in sight");
    return page;
  };
  const back = unseen();
  back.reshapes(0, 24);
  back.draw();
  assert.deepEqual([back.below(), back.reading.below], [10, 2], "what was not seen is below again");
  const down = unseen();
  down.reading.down(down);
  down.reshapes(0, 24);
  down.draw();
  assert.deepEqual([down.below(), down.reading.follows, down.reading.below], [0, true, 0], "they went to the end");
  // One who moves up a little there did not, whatever rows are drawn for it.
  for (let by = 4; by < 84; by += 1) {
    const page = new Page(3_000);
    page.scroll(-by);
    page.reshapes(0, -by - 5);
    page.draw();
    page.scroll(-1.5, true);
    const { y } = page;
    page.reshapes(0, by + 5);
    page.draw();
    assert.deepEqual([page.reading.follows, page.y], [false, y], `${by} up, and a little more while the end is in sight`);
  }
});

test("a person a little above the end stays where a row changes its height in the turn in which the page gets lower", () => {
  for (const by of [3, 9, 20]) {
    for (const row of by > 8 ? [10, -5] : [10]) {
      const page = new Page(3_000);
      page.scroll(-by);
      const y = page.y;
      page.changed.set(page.end - 1, page.truth(page.end - 1) + row);
      page.reshapes(0, -40);
      page.draw();
      assert.deepEqual([page.reading.follows, page.below()], [false, 0], `${by} up, and a row ${row} higher`);
      page.reshapes(0, 40);
      page.draw();
      assert.deepEqual([page.reading.follows, page.y], [false, y]);
    }
  }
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
    const older = lowered();
    older.comes(50, 0);
    assert.equal(older.reading.follows, false, "older lines are none that come at the end");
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
  page.reading.toRow(row);
  page.changed.set(row, 60);
  page.draw();
  assert.deepEqual([page.reading.follows, page.below()], [true, 0], "the rows got lower, and not what stands outside them");
  page.changed.set(row, 500);
  page.reading.stay(page);
  page.draw();
  page.reshapes(0, -24);
  page.draw();
  page.reading.toRow(row);
  page.changed.set(row, 60);
  page.draw();
  assert.equal(page.reading.follows, true, "also where the page got lower while the text was open");
  // The line that came under the open text was not drawn, so the end is known once it was measured in its turn.
  const under = new Page(100, 20);
  const last = under.end - 1;
  const folded = under.truth(last);
  under.reading.stay(under);
  under.changed.set(last, folded + 833);
  under.draw();
  under.comes(0, 1);
  under.scroll(40);
  assert.equal(under.reading.follows, false);
  under.reading.toRow(last);
  under.changed.set(last, folded);
  under.draw();
  assert.deepEqual([under.reading.follows, under.below()], [true, 0], "also where a line came under it");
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

/** How near to the end is the end, in pixels. A person up to two pixels above it is at the end and is followed, and one
 * who is three pixels above it or more is never pulled down. A page may end at a part of a pixel, so between two and
 * three either is right. */
const AT = 2;

/** A person at a page, and where a right page has them, by a rule of the test's own. They are at the end until they
 * went up from it by themselves. From then on they read the row at the top of the window, or what stands over the
 * list at the very top, until they come down to the end by themselves, or a line comes while they see it. Whatever
 * else becomes of the page changes nothing of that. */
class Person {
  readonly page: Page;
  readonly #next: () => number;
  /** What was done, for the one who reads of a failure. */
  readonly did: string[] = [];
  at: "end" | "top" | { row: number; starts: number } = "end";
  /** How many lines came below them. */
  came = 0;
  /** Whether they used a key, the wheel or a finger just now. */
  hand = false;
  /** The row whose text they opened, and by how much it is higher so. */
  opened: { row: number; by: number } | null = null;

  constructor(page: Page, next: () => number) {
    this.page = page;
    this.#next = next;
  }

  chance(of: number): boolean {
    return this.#next() < of;
  }
  between(from: number, to: number): number {
    return from + this.#next() * (to - from);
  }
  one<T>(...of: readonly T[]): T {
    return of[Math.floor(this.#next() * of.length)]!;
  }

  sees(): boolean {
    return this.page.below() <= AT;
  }

  /** Where the page has to stand for them. */
  stands(): number {
    const { page, at } = this;
    const end = page.scrolled() + page.below();
    if (at === "end") return end;
    return at === "top" ? 0 : Math.max(0, Math.min(end, page.above + page.reading.heights.top(at.row) - at.starts));
  }

  /** What the window shows now. Less than a pixel is no move, so less than one from the top is the top. */
  here(): Person["at"] {
    const { page } = this;
    const { heights } = page.reading;
    const row = heights.rowAt(-page.start());
    return page.y < 1 ? "top" : { row, starts: page.start() + heights.top(row) };
  }
  takes(at: Person["at"]): void {
    if (at === "end" || this.at === "end") this.came = 0;
    this.at = at;
  }

  /** The page tells that it was scrolled, and measures its rows where it draws others then, as the list does. */
  told(): void {
    const { page } = this;
    const { from, to } = page.reading.drawn;
    page.reading.scrolled(page, this.hand);
    if (from !== page.reading.drawn.from || to !== page.reading.drawn.to) page.draw();
  }

  /** They move the page by `by`, in steps of `step`: with the wheel or a finger, which tell the way they turn, with a
   * key, or with the bar, of which nothing tells. In one of the steps something may come between. */
  moves(by: number, step: number, how: "turn" | "key" | "bar", comes: (() => void) | null): void {
    const { page } = this;
    this.did.push(`${how} ${by.toFixed(2)} by ${step.toFixed(2)}`);
    this.hand = how !== "bar";
    const from = page.scrolled();
    const goal = Math.max(0, Math.min(from + by, from + page.below()));
    const steps = Math.max(1, Math.ceil(Math.abs(goal - from) / step));
    const between = comes === null ? 0 : this.chance(0.5) ? steps : 1 + Math.floor(this.#next() * steps);
    if (how === "turn" && by > 0) {
      if (this.sees()) this.takes("end");
      page.reading.down(page);
    }
    page.glides = true;
    // A glide may run for a frame more once it is where it goes to.
    for (let n = 1; n <= steps + 1 && page.glides; n += 1) {
      const [was, above] = [page.scrolled(), page.below()];
      page.y = n >= steps ? goal : from + Math.sign(by) * n * step;
      const went = page.scrolled() - was;
      const [here, gone, reaches] = [this.here(), Math.abs(page.y - this.stands()), went > 0 && this.sees()];
      this.told();
      if (this.at === "end") {
        // A glide down to where the end was leads nobody up from the end that came since.
        const up = by < 0 ? above - went : 0;
        if (up > AT + 1 || (up > AT && !page.reading.follows)) this.takes(here);
      } else if (reaches) {
        if (gone > AT + 1 || page.reading.follows) this.takes("end");
      } else if (gone >= 1) this.takes(here);
      // Rows that were never drawn are as high as they are taken to be until then.
      if (gone > AT + 1 && Math.abs(by) > 100 && this.at !== "end") this.takes(went > 0 && this.sees() ? "end" : this.here());
      this.holds();
      if (n === between) comes!();
    }
    page.glides = false;
  }

  /** The page gets another shape: what stands below the list or above it, the window, or the last row. */
  changes(what: "under" | "above" | "window" | "last", by: number): void {
    const { page } = this;
    this.did.push(`${what} ${by.toFixed(2)}`);
    if (what === "last") page.changed.set(page.end - 1, Math.max(10, page.truth(page.end - 1) + by));
    else page[what] = Math.max(what === "window" ? 200 : 0, page[what] + by);
  }

  /** The page is looked at as the list does it: at once after a change outside the list where it follows the end, then
   * by its size, and by the event of a move of the browser. */
  looks(outside: boolean): void {
    const { page } = this;
    page.scrolled();
    if (outside && page.reading.follows) page.reading.scrolled(page, this.hand, true);
    if (this.chance(0.5)) this.told();
    page.draw();
    this.told();
    this.holds();
  }

  /** Lines come at the end. */
  lines(count: number): void {
    const { page } = this;
    this.did.push(`${count} lines`);
    if (this.sees()) this.takes("end");
    if (this.at !== "end") this.came += count;
    page.reading.scrolled(page, this.hand);
    page.comes(0, count);
    this.holds();
  }

  /** They go to the end or to the start with a key, or to the end with the button. */
  jumps(place: "start" | "end"): void {
    const { page } = this;
    this.did.push(place);
    this.hand = true;
    page.reading.jump(page, place);
    this.takes(place === "end" || this.sees() ? "end" : "top");
    page.draw();
    page.reading.freed();
    this.holds();
  }

  /** They open the text of the last row to read it from where it stands, or fold the one that they opened. */
  opens(by: number): void {
    const { page } = this;
    this.hand = true;
    const { row, by: higher } = this.opened ?? { row: page.end - 1, by: -by };
    this.did.push(this.opened === null ? `opens ${by.toFixed(2)}` : "folds");
    if (this.opened === null) {
      page.reading.stay(page);
      this.takes(this.here());
    } else {
      page.reading.toRow(row);
      if (typeof this.at === "object" && this.at.row === row) this.at = { row, starts: Math.max(0, this.at.starts) };
    }
    page.changed.set(row, page.truth(row) - higher);
    this.opened = this.opened === null ? { row, by } : null;
    page.draw();
    if (this.sees()) this.takes("end");
    this.holds();
  }

  /** Holds that the page has them where it should. */
  holds(): void {
    const { page } = this;
    const stands = this.stands();
    const off = page.y - stands;
    const below = this.sees() ? 0 : this.came;
    if (page.reading.follows === (this.at === "end") && Math.abs(off) <= AT + 1 && page.reading.below === below) return;
    const where = this.at === "end" ? "at the end" : this.at === "top" ? "at the top" : "above the end";
    const is = `${page.reading.follows ? "follows" : "does not follow"}, ${off.toFixed(2)} from ${stands.toFixed(2)}, and says ${page.reading.below} below for ${below}`;
    assert.fail(`${where}: the page ${is}, after ${this.did.join(", ")}`);
  }
}

test("a person at the end is never left behind, one who went up is never pulled down, one at the top stays there, and whoever goes to the end is there at once", () => {
  for (let seed = 1; seed <= COURSES; seed += 1) {
    const next = drawn(seed);
    // One page in three is so short that the window shows nearly all of it, and in one of two the rows turn out lower
    // than they were taken to be.
    const short = seed % 3 === 0;
    const page = new Page(short ? 12 : 300, seed % 2 === 0 ? 20 : 40);
    page.stops = next() < 0.5;
    const person = new Person(page, next);
    if (short) {
      page.window += page.y - person.between(0, person.one(30, 200));
      page.draw();
    }
    const { above, under, window } = page;
    const amount = (): number => person.one(1, -1) * (person.chance(0.4) ? person.between(0, 3) : person.between(3, 30));
    // Just after a key or a wheel the page gets one other shape after another. A move of the browser that nobody saw
    // the page make is taken for the person's then, and no page can tell.
    const reshapes = (): void => {
      if (person.chance(0.2)) {
        person.changes("window", amount() * person.one(1, 1, 1, 40));
        return person.looks(false);
      }
      let outside = false;
      for (let left = person.hand ? 1 : person.one(1, 2, 3); left > 0; left -= 1) {
        const what = person.one("under", "under", "above", "last");
        person.changes(what, amount());
        outside ||= what !== "last";
        // The browser may lay the page out in between.
        if (outside && person.at === "end" && person.chance(0.5)) page.scrolled();
      }
      person.looks(outside);
    };
    const restores = (): void => {
      for (let left = person.one(1, 2); left > 0; left -= 1) {
        for (const [what, was] of [["under", under], ["above", above], ["window", window]] as const) {
          if (page[what] === was) continue;
          person.changes(what, (was - page[what]) / left);
          if (person.hand) person.looks(what !== "window");
        }
        person.looks(true);
      }
    };
    const between = (): void => (person.chance(0.6) ? person.lines(1) : reshapes());
    const moves = (): void => {
      const by = person.one(amount, amount, amount, () => person.one(1, -1) * person.one(600, 1_000_000), () => page.below() - person.between(0, person.one(3, 200, 900)))();
      const [from, to] = person.one([0.05, 0.95], [1, 8], [30, 30]);
      person.moves(by, Math.abs(by) > 100 ? Math.abs(by) : person.between(from!, to!), person.one("turn", "key", "bar"), person.chance(0.3) ? between : null);
    };
    for (let turn = 0; turn < 12; turn += 1) {
      const what = next();
      if (what < 0.42) moves();
      else if (what < 0.65) reshapes();
      else if (what < 0.75) restores();
      else if (what < 0.9) person.lines(person.one(1, 2));
      else if (what < 0.94) person.opens(person.between(5, person.one(50, 900)));
      else person.jumps(person.one("end", "start"));
      if (person.chance(0.3)) person.hand = false;
    }
  }
});
