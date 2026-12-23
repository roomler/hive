// Whether the page is in sight, and how many conversations of the browser are, on a document and locks of
// the test's own.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Page, Sight } from "../../src/transcript/read/sight.ts";

const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 5; turn += 1) await new Promise((done) => setImmediate(done));
};

class Document extends EventTarget {
  hidden = false;
  turn(hidden: boolean): void {
    this.hidden = hidden;
    this.dispatchEvent(new Event("visibilitychange"));
  }
}

/** The locks of one browser. */
class Locks {
  held: { name: string }[] = [];
  async request(name: string, _: LockOptions, run: () => Promise<void>): Promise<void> {
    const lock = { name };
    this.held.push(lock);
    await run();
    this.held.splice(this.held.indexOf(lock), 1);
  }
  async query(): Promise<LockManagerSnapshot> {
    return { held: [...this.held] as LockInfo[], pending: [] };
  }
}

function open(locks: Locks | null): { page: Document; sight: Sight; said: boolean[] } {
  const page = new Document();
  const said: boolean[] = [];
  return { page, said, sight: new Sight(page as unknown as Page, locks as unknown as LockManager | null, (hidden) => said.push(hidden)) };
}

test("a conversation in sight is counted in every page of the browser, and one that is hidden or closed is not", async () => {
  const locks = new Locks();
  locks.held.push({ name: "of something else" });
  const [first, second] = [open(locks), open(locks)];
  await settle();
  assert.deepEqual([await first.sight.count(), await second.sight.count()], [2, 2]);
  second.page.turn(true);
  await settle();
  assert.equal(await first.sight.count(), 1);
  second.page.turn(false);
  second.page.turn(false);
  await settle();
  assert.equal(await first.sight.count(), 2);
  assert.deepEqual([first.said, second.said], [[], [true, false, false]]);
  second.sight.stop();
  second.page.turn(false);
  await settle();
  assert.deepEqual([await first.sight.count(), second.said.length], [1, 3], "one that stopped takes no lock again");
});

test("a page without the locks of the browser knows no count, and says that it is hidden all the same", async () => {
  const { page, sight, said } = open(null);
  page.turn(true);
  assert.deepEqual([await sight.count(), sight.hidden, said], [null, true, [true]]);
  const broken = open({ request: () => Promise.reject(new Error("no")), query: () => Promise.reject(new Error("no")) } as unknown as Locks);
  await settle();
  assert.equal(await broken.sight.count(), null);
});
