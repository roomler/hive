// The pace of loads, against a clock that the test moves.

import assert from "node:assert/strict";
import { test } from "node:test";

import { all, type Mark } from "../../src/shell/live/marks.ts";
import { Pacer, RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { HandClock } from "../kit/clock.ts";

/** Lets every promise that waits settle, with no time passing. */
function settle(): Promise<void> {
  return new Promise((done) => setImmediate(done));
}

test("a burst of marks for forty runs loads at most once per gap", async () => {
  const clock = new HandClock();
  const starts: number[] = [];
  const loaded = new Set<string>();
  const pacer = new Pacer(clock, async (mark: Mark) => {
    starts.push(clock.now());
    for (const run of mark.runs) loaded.add(run);
  });
  for (let run = 0; run < 40; run += 1) {
    pacer.want({ all: false, lists: true, runs: new Set([`r${run}`]) });
    clock.move(10);
    await settle();
  }
  clock.move(RELOAD_GAP_MS);
  await settle();
  for (let i = 1; i < starts.length; i += 1) assert.ok(starts[i]! - starts[i - 1]! >= RELOAD_GAP_MS);
  assert.ok(starts.length <= 3, `${starts.length} loads`);
  assert.equal(loaded.size, 40, "every run that was marked is loaded");
  assert.equal(pacer.busy, false);
  pacer.want(all());
  pacer.stop();
  assert.equal(clock.waiting, 0, "a stopped pacer leaves no timer");
});

test("a mark during a load waits for that load and for the gap after its start", async () => {
  const clock = new HandClock();
  const starts: number[] = [];
  let finish: (() => void) | null = null;
  const pacer = new Pacer(clock, (_mark) => {
    starts.push(clock.now());
    return new Promise<void>((done) => (finish = done));
  });
  pacer.want(all());
  clock.move(0);
  assert.deepEqual(starts, [0], "the first load starts at once");
  pacer.want(all());
  clock.move(1_000);
  await settle();
  assert.deepEqual(starts, [0], "no load starts while one runs");
  assert.equal(pacer.busy, true);
  finish!();
  await settle();
  clock.move(0);
  assert.deepEqual(starts, [0, 1_000], "the next starts when the load before ends, past the gap");
  finish!();
  await settle();
  pacer.want(all());
  clock.move(RELOAD_GAP_MS - 1);
  assert.equal(starts.length, 2, "the gap counts from the start of the load before");
  clock.move(1);
  assert.deepEqual(starts, [0, 1_000, 1_000 + RELOAD_GAP_MS]);
  finish!();
  await settle();
  pacer.stop();
});

test("a load that fails leaves the pacer going", async () => {
  const clock = new HandClock();
  let loads = 0;
  const pacer = new Pacer(clock, async () => {
    loads += 1;
    throw new Error("the daemon did not answer");
  });
  pacer.want(all());
  clock.move(0);
  await settle();
  pacer.want(all());
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.equal(loads, 2);
  assert.equal(pacer.busy, false);
  pacer.stop();
});
