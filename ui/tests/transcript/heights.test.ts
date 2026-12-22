// The heights of the rows against a plain sum over all of them, and the steps that each question takes,
// counted by the arrays that the tree stands in.

import assert from "node:assert/strict";
import { test } from "node:test";

import { ESTIMATE, Heights } from "../../src/transcript/list/heights.ts";

/** Numbers that look drawn and are the same in every run. */
function drawn(seed: number): () => number {
  let state = seed;
  return () => (state = (state * 48_271) % 2_147_483_647) / 2_147_483_647;
}

test("for any order of changes the tree gives the sums and the places of a plain list", () => {
  for (let seed = 1; seed <= 30; seed += 1) {
    const next = drawn(seed);
    const heights = new Heights();
    let plain: number[] = [];
    let first = 0;
    for (let step = 0; step < 60; step += 1) {
      const count = Math.floor(next() * 7);
      const what = next();
      if (what < 0.3) {
        heights.append(count);
        plain.push(...Array<number>(count).fill(ESTIMATE));
      } else if (what < 0.45) {
        heights.prepend(count);
        plain = [...Array<number>(count).fill(ESTIMATE), ...plain];
        first -= count;
      } else if (plain.length > 0) {
        const at = Math.floor(next() * plain.length);
        plain[at] = 1 + Math.floor(next() * 400) / 4;
        heights.set(first + at, plain[at]!);
      }
      assert.deepEqual([heights.first, heights.end], [first, first + plain.length]);
      let sum = 0;
      for (const [at, height] of plain.entries()) {
        assert.equal(heights.top(first + at), sum);
        assert.equal(heights.rowAt(sum), first + at, `the start of row ${at}`);
        assert.equal(heights.rowAt(sum + height - 0.1), first + at, `the end of row ${at}`);
        sum += height;
      }
      assert.equal(heights.top(heights.end), sum);
      if (plain.length > 0) assert.deepEqual([heights.rowAt(-5), heights.rowAt(sum + 5)], [first, first + plain.length - 1]);
    }
  }
});

test("a row more, a new height and a question take a few steps, however many rows there are", () => {
  /** An array that counts each entry read and written. */
  let steps = 0;
  const counting = (of: number[]): number[] =>
    new Proxy(of, {
      get(target, name) {
        if (typeof name === "string" && /^\d+$/.test(name)) steps += 1;
        return Reflect.get(target, name) as unknown;
      },
      set(target, name, value) {
        if (typeof name === "string" && /^\d+$/.test(name)) steps += 1;
        return Reflect.set(target, name, value);
      },
    });
  const taken = (count: number, run: (heights: Heights) => void): number => {
    const heights = new Heights(counting([]), counting([0]));
    heights.append(count);
    steps = 0;
    run(heights);
    return steps;
  };
  for (const count of [100, 1_000, 50_000]) {
    const most = 4 * Math.ceil(Math.log2(count)) + 8;
    const runs: Record<string, (heights: Heights) => void> = {
      "a row more": (heights) => heights.append(1),
      "a new height": (heights) => heights.set(3, 41),
      "where a row starts": (heights) => heights.top(count - 1),
      "the row at a place": (heights) => heights.rowAt(count * 40),
    };
    for (const [what, run] of Object.entries(runs)) assert.ok(taken(count, run) <= most, `${what} of ${count} rows took ${taken(count, run)} steps, more than ${most}`);
  }
});
