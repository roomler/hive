// The clock of the page: the browser's two clocks, and the rule by which a tick tells a sleep of
// the system from them. The clocks of the browser are stood in by the test, so no test reads the
// time of the machine.

import assert from "node:assert/strict";
import { test } from "node:test";

import { browserClock, read, SLEEP_MS, slept } from "../../src/shell/clock.ts";

test("the clock of the browser counts with performance.now and reads the wall clock with Date.now", (t) => {
  t.mock.method(performance, "now", () => 1_500);
  t.mock.method(Date, "now", () => 1_893_456_000_000);
  assert.deepEqual(read(browserClock), { page: 1_500, wall: 1_893_456_000_000 });
});

test("a sleep is a wall clock that ran ahead of the clock of the page by more than SLEEP_MS", () => {
  const before = { page: 10_000, wall: 50_000 };
  const after = (page: number, wall: number) => ({ page: before.page + page, wall: before.wall + wall });
  assert.equal(slept(before, after(60_000, 60_000)), false, "both clocks ran alike");
  assert.equal(slept(before, after(60_000, 60_000 + SLEEP_MS)), false, "ahead by SLEEP_MS");
  assert.equal(slept(before, after(60_000, 60_001 + SLEEP_MS)), true, "ahead by more");
  assert.equal(slept(before, after(60_000, 60_000 + 75 * 60_000)), true, "a sleep of 75 minutes");
  assert.equal(slept(before, after(60_000, 60_000 - 30 * 60_000)), false, "a wall clock set back");
});
