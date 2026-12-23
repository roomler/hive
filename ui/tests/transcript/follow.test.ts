// The conversation as the page follows it, against answers that the test writes and on a clock that it
// moves by hand: the page first and the stream after it, a break, a file that was cut or replaced, nothing
// to read, the lines before, and a page that is hidden.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { ErrorCode, TranscriptItem, TranscriptPage } from "../../src/api/generated.ts";
import { RETRY_MS, SILENT_MS } from "../../src/shell/live/store.ts";
import { Conversation, HELD_KEPT, HELD_MOST, PAGE_MS, RETRY_MOST_MS, type Source } from "../../src/transcript/read/follow.ts";
import type { TranscriptFrame } from "../../src/transcript/read/frames.ts";
import { HandClock } from "../kit/clock.ts";
import { item, line, lines, page } from "./items.ts";

/** Lets every promise that waits on an answer settle, without waiting for any time. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 10; turn += 1) await new Promise((done) => setImmediate(done));
}

/** One stream that the page opened, to which the test writes. */
class Stream {
  readonly asked: { after: string | null; lastId: string | null };
  open = true;
  #give: ((frame: TranscriptFrame) => void) | null = null;
  #fail: ((error: Error) => void) | null = null;
  #waiting: TranscriptFrame[] = [];

  constructor(after: string | null, lastId: string | null, signal: AbortSignal) {
    this.asked = { after, lastId };
    signal.addEventListener("abort", () => this.breaks());
  }
  give(...frames: TranscriptFrame[]): Promise<void> {
    for (const frame of frames) {
      if (this.#give === null) this.#waiting.push(frame);
      else {
        const give = this.#give;
        this.#give = null;
        give(frame);
      }
    }
    return settle();
  }
  breaks(): Promise<void> {
    this.open = false;
    this.#fail?.(new Error("the connection broke"));
    return settle();
  }
  async *frames(): AsyncGenerator<TranscriptFrame> {
    for (;;) {
      const waits = this.#waiting.shift();
      if (waits !== undefined) yield waits;
      else if (!this.open) throw new Error("the connection broke");
      else
        yield await new Promise<TranscriptFrame>((give, fail) => {
          this.#give = give;
          this.#fail = fail;
        });
    }
  }
}

const refused = (status: number, error: ErrorCode): Refused => new Refused(status, { error, message: error } as ConstructorParameters<typeof Refused>[1]);

/** A conversation whose server the test plays. */
function running(first: TranscriptPage | Error | Promise<TranscriptPage>) {
  const clock = new HandClock();
  const asked: (string | null)[] = [];
  const streams: Stream[] = [];
  const server = {
    /** What the next pages are, by the cursor they are asked before. */
    pages: new Map<string | null, TranscriptPage | Error | Promise<TranscriptPage>>([[null, first]]),
    refuses: null as Error | null,
    /** How often the stream was asked for. */
    tries: 0,
    ended: 0,
  };
  const source: Source = {
    async page(before, signal) {
      asked.push(before);
      const given = new Promise((_, fail) => signal.addEventListener("abort", () => fail(new Unreached("given up"))));
      given.catch(() => {});
      const answer = await Promise.race([server.pages.get(before), given as Promise<never>]);
      if (answer === undefined) throw new Error(`the test has no page before ${before}`);
      if (answer instanceof Error) throw answer;
      return answer;
    },
    async stream(after, lastId, signal) {
      server.tries += 1;
      if (server.refuses !== null) throw server.refuses;
      const stream = new Stream(after, lastId, signal);
      streams.push(stream);
      return stream.frames();
    },
    ended: () => void (server.ended += 1),
  };
  const talk = new Conversation(clock, source);
  talk.start();
  const ids = (): number[] => Array.from({ length: talk.held.end - talk.held.first }, (_, n) => Number(talk.held.at(talk.held.first + n).id.split(".")[0]));
  return { talk, clock, asked, streams, server, ids };
}

const appended = (cursor: string, from: number, to: number, passed = 0): TranscriptFrame => ({ kind: "appended", data: { cursor, items: lines(from, to), passed } });
const caughtUp = (cursor: string): TranscriptFrame => ({ kind: "caught_up", data: { cursor } });

test("the newest page comes first, and the stream goes on where it ends", async () => {
  const { talk, streams, ids } = running(page(lines(8, 10), { newer: "10.a", older: "7.a", passed: 2, unfinished: 40 }));
  assert.equal(streams.length, 0, "no stream before the page");
  await settle();
  assert.deepEqual(streams.map((one) => one.asked), [{ after: "10.a", lastId: null }]);
  assert.deepEqual([talk.older.value, talk.passed.value, talk.unfinished.value, talk.stream.value], ["some", 2, 40, "connecting"]);
  await streams[0]!.give({ kind: "retry", ms: 500 }, caughtUp("10.a"));
  assert.equal(talk.stream.value, "live");
  await streams[0]!.give(appended("12.a", 10, 12, 1));
  assert.deepEqual(ids(), [8, 9, 10, 11, 12], "an item that comes again is held once");
  assert.deepEqual([talk.passed.value, talk.unfinished.value], [3, 0]);
});

test("a stream that breaks goes on after the last frame taken, after the pause that the server named", async () => {
  const { talk, clock, streams, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  await settle();
  await streams[0]!.give({ kind: "retry", ms: 700 }, caughtUp("2.a"), appended("3.a", 3, 3), { kind: "other", id: "4.a" });
  await streams[0]!.breaks();
  assert.equal(talk.stream.value, "retrying");
  clock.move(699);
  await settle();
  assert.equal(streams.length, 1);
  clock.move(1);
  await settle();
  assert.deepEqual(streams[1]!.asked, { after: null, lastId: "4.a" });
  await streams[1]!.give(appended("5.a", 5, 5), caughtUp("5.a"));
  assert.deepEqual(ids(), [1, 2, 3, 5]);
  clock.move(SILENT_MS);
  await settle();
  assert.equal(talk.stream.value, "retrying", "a stream that brings nothing for long is broken");
  assert.equal(streams[1]!.open, false);
});

test("a file that was cut or replaced drops all that was held, and the stream begins anew after the new page", async () => {
  const { talk, streams, server, asked, ids } = running(page(lines(1, 5), { newer: "5.a", passed: 9 }));
  await settle();
  await streams[0]!.give(caughtUp("5.a"));
  let answer: (page: TranscriptPage) => void = () => {};
  server.pages.set(null, new Promise((done) => (answer = done)));
  await streams[0]!.give({ kind: "reset", data: { reason: "cut", cursor: "3.b" } }, appended("60.b", 101, 160, 1));
  assert.deepEqual(ids(), [1, 2, 3, 4, 5], "the page stands until the new one came");
  assert.equal(streams[0]!.open, false);
  // The harness wrote so much meanwhile that the page begins after what the stream had to give.
  answer(page(lines(171, 174), { newer: "174.b", older: "170.b", passed: 1 }));
  await settle();
  assert.deepEqual(streams.map((one) => one.asked), [{ after: "5.a", lastId: null }, { after: "174.b", lastId: null }]);
  await streams[1]!.give(caughtUp("174.b"), appended("176.b", 175, 176, 2));
  server.pages.set("170.b", page(lines(161, 170)));
  await talk.loadOlder();
  assert.deepEqual(ids(), Array.from({ length: 16 }, (_, n) => 161 + n), "every line in its place");
  assert.deepEqual([talk.passed.value, talk.dropped.value, talk.held.epoch, asked.length], [3, "cut", 2, 3]);
});

test("items that come again in a frame of their own are placed by the items that are held, and none stands at the end", async () => {
  const { talk, streams, server, ids } = running(page(lines(9, 10), { newer: "10.a", older: "8.a" }));
  await settle();
  const again = (cursor: string, ...items: TranscriptItem[]): TranscriptFrame => ({ kind: "appended", data: { cursor, items, passed: 0 } });
  await streams[0]!.give(again("10.a", line(3)), caughtUp("10.a"), appended("11.a", 11, 11), again("11.a", line(4)), again("11.a", line(9), item("9.5", { kind: "other" })));
  assert.deepEqual(ids(), [9, 9, 10, 11]);
  // One that comes again while its page is on its way is newer than what the page says of it.
  let answer: (page: TranscriptPage) => void = () => {};
  server.pages.set("8.a", new Promise<TranscriptPage>((done) => (answer = done)));
  void talk.loadOlder();
  await settle();
  await streams[0]!.give(again("11.a", item("7.0", { kind: "other" })));
  answer(page(lines(7, 8)));
  await settle();
  assert.deepEqual([ids(), talk.held.at(talk.held.first).content.kind], [[7, 8, 9, 9, 10, 11], "other"]);
});

test("a page that holds no page of the file loads the newest once the stream has caught up, and goes on after it", async () => {
  const none = page([], { newer: null, unread: { why: "not_looked", says: "Not yet." } });
  const { talk, streams, server, asked, ids } = running(none);
  await settle();
  await streams[0]!.give(appended("4.a", 4, 4), appended("5.a", 5, 5, 1));
  assert.deepEqual(ids(), [], "a line of the stream is no page");
  server.pages.set(null, page(lines(3, 5), { newer: "5.a", older: "2.a" }));
  await streams[0]!.give(caughtUp("5.a"));
  assert.deepEqual(streams[1]!.asked, { after: "5.a", lastId: null });
  await streams[1]!.give(appended("6.a", 6, 6), caughtUp("6.a"));
  assert.deepEqual([ids(), asked, talk.unread.value, talk.older.value], [[3, 4, 5, 6], [null, null], null, "some"]);
});

const nothing = (why: "locked" | "gone", says: string): TranscriptPage => page([], { newer: null, older: null, unread: { why, says } });

test("a page that cannot be read though the stream had caught up is asked for again, and the view does not stay unread", async () => {
  const { talk, streams, server, ids, clock, asked } = running(nothing("locked", "Not now."));
  await settle();
  await streams[0]!.give(caughtUp("3.a"));
  assert.deepEqual([asked.length, streams.length, talk.unread.value], [2, 1, "Not now."]);
  server.pages.set(null, page(lines(1, 5), { newer: "5.a" }));
  clock.move(RETRY_MS);
  await settle();
  await streams[1]!.give(caughtUp("5.a"));
  await streams[2]!.give(appended("6.a", 6, 6));
  assert.deepEqual([ids(), talk.unread.value], [[1, 2, 3, 4, 5, 6], null]);
});

test("a conversation that cannot be read says why until a page of it came, and never that nothing was said", async () => {
  const { talk, streams, server } = running(nothing("locked", "Not now."));
  await settle();
  server.pages.set(null, new Promise(() => {}));
  await streams[0]!.give(caughtUp("2.a"));
  assert.deepEqual([talk.unread.value, talk.held.end - talk.held.first], ["Not now.", 0], "the page is on its way");
  server.pages.set(null, page(lines(1, 2), { newer: "2.a" }));
  talk.pause();
  talk.resume();
  await settle();
  assert.equal(talk.unread.value, null);
});

test("a reset whose page cannot be read leaves nothing of the old file, and the new one is read once it can be", async () => {
  const { talk, streams, server, ids, clock } = running(page(lines(1, 2), { newer: "2.a", older: "0.a", passed: 4 }));
  await settle();
  await streams[0]!.give(caughtUp("2.a"));
  server.pages.set(null, nothing("locked", "Not now."));
  await streams[0]!.give({ kind: "reset", data: { reason: "replaced", cursor: "7.b" } });
  assert.deepEqual([ids(), talk.unread.value, talk.dropped.value, talk.older.value, talk.passed.value], [[], "Not now.", "replaced", "none", 0]);
  server.pages.set(null, page(lines(101, 107), { newer: "7.b" }));
  clock.move(RETRY_MS);
  await settle();
  await streams[1]!.give(caughtUp("7.b"));
  assert.deepEqual([ids(), talk.unread.value], [[101, 102, 103, 104, 105, 106, 107], null]);
});

test("a page that does not come in time is given up and said to be late, and what is held stays", async () => {
  const { talk, clock, streams, server, ids } = running(page(lines(9, 10), { newer: "10.a", older: "8.a" }));
  await settle();
  await streams[0]!.give(caughtUp("10.a"));
  server.pages.set("8.a", new Promise(() => {}));
  void talk.loadOlder();
  await settle();
  clock.move(PAGE_MS - 1);
  await settle();
  assert.deepEqual([talk.older.value, talk.late.value], ["loading", false]);
  clock.move(1);
  await settle();
  assert.deepEqual([talk.older.value, talk.late.value, ids()], ["failed", true, [9, 10]]);
  server.pages.set("8.a", page(lines(7, 8)));
  await talk.loadOlder();
  assert.deepEqual([ids(), talk.late.value], [[7, 8, 9, 10], false]);

  const first = running(new Promise<TranscriptPage>(() => {}));
  first.clock.move(PAGE_MS);
  await settle();
  assert.deepEqual([first.talk.late.value, first.talk.loaded.value], [true, false]);
  first.server.pages.set(null, page(lines(1, 1)));
  first.clock.move(RETRY_MS);
  await settle();
  assert.deepEqual([first.ids(), first.talk.late.value, first.talk.problem.value], [[1], false, null]);
});

test("a stream that fails at the server is asked for ever more seldom, and what is held stays where it is", async () => {
  const { talk, clock, server, streams, asked, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  server.refuses = refused(500, "internal");
  await settle();
  const pauses: number[] = [];
  for (let n = 0; n < 7; n += 1) {
    let waited = 0;
    const was = server.tries;
    while (server.tries === was) {
      clock.move(1_000);
      waited += 1_000;
      await settle();
    }
    pauses.push(waited);
  }
  assert.deepEqual(pauses, [2_000, 4_000, 8_000, 16_000, 32_000, RETRY_MOST_MS, RETRY_MOST_MS]);
  assert.deepEqual([talk.held.epoch, asked.length, ids()], [1, 1, [1, 2]]);
  server.refuses = null;
  clock.move(RETRY_MOST_MS);
  await settle();
  await streams[0]!.give(caughtUp("2.a"));
  assert.equal(talk.stream.value, "live");
});

test("a second change of the file asks for its page again", async () => {
  const { talk, clock, streams, server, asked, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  await settle();
  server.pages.set(null, new Promise(() => {}));
  await streams[0]!.give({ kind: "reset", data: { reason: "cut", cursor: "1.b" } });
  server.pages.set(null, page(lines(50, 51), { newer: "2.b" }));
  clock.move(PAGE_MS);
  await settle();
  clock.move(RETRY_MS);
  await settle();
  server.pages.set(null, page(lines(70, 71), { newer: "9.c" }));
  await streams[1]!.give({ kind: "reset", data: { reason: "replaced", cursor: "9.c" } });
  assert.deepEqual([ids(), asked.length], [[50, 51], 3], "a stream that takes back at once what the page said is not asked without a pause");
  clock.move(RETRY_MS);
  await settle();
  assert.deepEqual(ids(), [70, 71], "nothing of the file between");
  assert.deepEqual([asked.length, talk.dropped.value], [4, "replaced"]);
});

test("the lines before come by the cursor of the page, on past a page with no item, to the first line", async () => {
  const { talk, server, asked, ids } = running(page(lines(9, 10), { older: "8.a" }));
  await settle();
  server.pages.set("8.a", page([], { older: "5.a", newer: "8.a", passed: 3 }));
  server.pages.set("5.a", page(lines(4, 5), { older: "3.a", newer: "5.a" }));
  server.pages.set("3.a", new Unreached("no answer"));
  await talk.loadOlder();
  assert.deepEqual([ids(), asked], [[4, 5, 9, 10], [null, "8.a", "5.a"]]);
  assert.deepEqual([talk.passed.value, talk.older.value], [3, "some"]);
  await talk.loadOlder();
  assert.equal(talk.older.value, "failed", "it is said, and asked again by the person");
  server.pages.set("3.a", page(lines(1, 3)));
  const both = [talk.loadOlder(), talk.loadOlder()];
  await Promise.all(both);
  assert.deepEqual([ids(), talk.older.value], [[1, 2, 3, 4, 5, 9, 10], "none"]);
  assert.equal(asked.filter((one) => one === "3.a").length, 2, "one request at a time");
});

test("a newest page of the harness's own records alone goes on to the lines before it", async () => {
  const { server, talk, ids } = running(page([], { older: "8.a", passed: 50 }));
  server.pages.set("8.a", page(lines(7, 8), { older: null }));
  await settle();
  assert.deepEqual([ids(), talk.passed.value], [[7, 8], 50]);
});

test("lines that the server holds back before the first are said in its words, and only while they are the ones before", async () => {
  const held_back = { why: "refused", says: "Another account could write the lines before \u{202e}." } as const;
  const { talk, server } = running({ ...page(lines(9, 10), { older: "8.a" }), held_back: null });
  await settle();
  assert.equal(talk.heldBack.value, null);
  server.pages.set("8.a", { ...page(lines(7, 8), { older: null }), held_back });
  await talk.loadOlder();
  assert.deepEqual([talk.older.value, talk.heldBack.value], ["none", "Another account could write the lines before \\u{202e}."]);
});

test("of too many items the oldest go, and come again with the page before what is left", async () => {
  const { talk, streams, server, asked, ids } = running(page(lines(9_001, 9_010), { newer: "9010.a", older: "9000.a", passed: 7 }));
  await settle();
  server.pages.set("9000.a", page(lines(8_991, 9_000), { older: null, passed: 5 }));
  await talk.loadOlder();
  await streams[0]!.give(caughtUp("9010.a"));
  let last = 9_010;
  while (talk.held.end - talk.held.first <= HELD_MOST) {
    talk.bounds(true, null);
    await streams[0]!.give(appended(`${last + 30}.a`, last + 1, last + 30, 1));
    last += 30;
  }
  assert.deepEqual([ids()[0], talk.older.value], [8_991, "none"], "nothing goes up to the bound");
  talk.bounds(true, talk.held.first + 5);
  assert.equal(ids()[0], 8_991, "nor what holds the focus, or stands after it");
  talk.bounds(true, null);
  const left = ids();
  assert.ok(left.length >= HELD_KEPT && left.length < HELD_KEPT + 100, `${left.length} are left`);
  assert.deepEqual([left.at(-1), talk.older.value, talk.passed.value], [last, "some", left.length / 30], "and the records before them are counted no more");
  const before = `${left[0]! - 1}.a`;
  server.pages.set(before, page(lines(left[0]! - 50, left[0]! - 1), { older: "x.a" }));
  await talk.loadOlder();
  assert.deepEqual([asked.at(-1), ids()], [before, Array.from({ length: left.length + 50 }, (_, n) => left[0]! - 50 + n)]);
});

test("after the oldest items went, the records that are not shown are counted once each, wherever pages of them alone stood", async () => {
  // Each line of the file that has no item is a record: 31 to 40 and 71 to 80.
  const one = (n: number): boolean => (n > 30 && n <= 40) || (n > 70 && n <= 80);
  const cut = (from: number, to: number): TranscriptPage => {
    const all = Array.from({ length: to - from + 1 }, (_, n) => from + n);
    return page(all.filter((n) => !one(n)).map((n) => line(n)), { newer: `${to}.a`, older: from === 1 ? null : `${from - 1}.a`, passed: all.filter(one).length });
  };
  // The newest page holds records alone, and so does one further up.
  const { talk, streams, server, ids } = running(cut(71, 80));
  for (let to = 10; to <= 70; to += 10) server.pages.set(`${to}.a`, cut(to - 9, to));
  await settle();
  assert.deepEqual([ids()[0], talk.passed.value], [61, 10]);
  const grows = async (from: number): Promise<number> => {
    let last = from;
    for (; talk.held.end - talk.held.first <= HELD_MOST; last += 500) await streams[0]!.give(appended(`${last + 500}.a`, last + 1, last + 500));
    return last;
  };
  await streams[0]!.give(caughtUp("80.a"), appended("81.a", 81, 81));
  while (ids()[0]! > 21) await talk.loadOlder();
  assert.equal(talk.passed.value, 20);
  // What holds the focus is the item 41: the lines from there on stay, and the records before it go.
  const last = await grows(81);
  talk.bounds(true, talk.held.numberOf("41.0")!);
  assert.deepEqual([ids()[0], talk.passed.value], [41, 10], "those among the lines that are left");
  await talk.loadOlder();
  assert.deepEqual([ids()[0], talk.passed.value], [21, 20], "those that came again, once");
  talk.bounds(true, talk.held.numberOf("61.0")!);
  assert.deepEqual([ids()[0], talk.passed.value, ids().at(-1)], [61, 10, last], "the records of the newest page stand after its first item");
});

/** A conversation of more items than the bound, whose first part is the page of the items 101 to 110. */
async function tooMany(first: Partial<TranscriptPage> = {}) {
  const one = running(page(lines(101, 110), { newer: "110.a", older: "100.a", ...first }));
  await settle();
  await one.streams[0]!.give(caughtUp("110.a"));
  for (let last = 110; one.talk.held.end - one.talk.held.first <= HELD_MOST + 100; last += 500) await one.streams[0]!.give(appended(`${last + 500}.a`, last + 1, last + 500));
  return one;
}

test("nothing goes while the person reads further up, however much comes, and it goes once they are at the end again", async () => {
  const { talk, ids } = await tooMany();
  talk.bounds(false, null);
  assert.equal(ids()[0], 101);
  talk.bounds(true, null);
  assert.ok(ids()[0]! > 101);
});

test("nothing goes while a page of older lines is on its way, which stands before the first that is held", async () => {
  const { talk, server, ids } = await tooMany();
  let answer: (page: TranscriptPage) => void = () => {};
  server.pages.set("100.a", new Promise<TranscriptPage>((done) => (answer = done)));
  const loads = talk.loadOlder();
  talk.bounds(true, null);
  assert.equal(ids()[0], 101);
  answer(page(lines(91, 100), { older: "90.a" }));
  await loads;
  assert.deepEqual(ids().slice(0, 11), Array.from({ length: 11 }, (_, n) => 91 + n));
});

test("once the oldest items went, the lines before are there to load, and nothing of them is said to be held back", async () => {
  const { talk } = await tooMany({ older: null, held_back: { why: "refused", says: "Another account could write them." } });
  assert.deepEqual([talk.older.value, talk.heldBack.value], ["none", "Another account could write them."]);
  talk.bounds(true, null);
  assert.deepEqual([talk.older.value, talk.heldBack.value], ["some", null]);
});

test("the lines before the newest page are asked for with its own cursor, also once what was loaded before it went", async () => {
  const { talk, server, asked, ids } = await tooMany();
  server.pages.set("100.a", page(lines(91, 100), { older: "90.a" }));
  await talk.loadOlder();
  talk.bounds(true, talk.held.numberOf("101.0")!);
  assert.equal(ids()[0], 101);
  await talk.loadOlder();
  assert.deepEqual([asked, ids()[0]], [[null, "100.a", "100.a"], 91]);
});

test("records that come before any item is held are counted with the lines before them, and go with those", async () => {
  // The page and a frame after it hold records alone, and no line before them can be loaded yet.
  const { talk, streams, server } = running(page([], { newer: "110.a", older: "100.a", passed: 2 }));
  server.pages.set("100.a", new Unreached("no answer"));
  await settle();
  await streams[0]!.give(caughtUp("110.a"), { kind: "appended", data: { cursor: "113.a", items: [], passed: 3 } });
  for (let last = 113; talk.held.end - talk.held.first <= HELD_MOST; last += 500) await streams[0]!.give(appended(`${last + 500}.a`, last + 1, last + 500));
  const first = talk.held.first;
  server.pages.set("100.a", page(lines(91, 100), { older: "90.a" }));
  server.pages.set("90.a", page(lines(81, 90), { older: "80.a" }));
  await talk.loadOlder();
  await talk.loadOlder();
  // The five stand after the item 100: they stay where the items from 91 on do, and go with them.
  talk.bounds(true, talk.held.numberOf("91.0")!);
  assert.deepEqual([talk.held.at(talk.held.first).id, talk.passed.value], ["91.0", 5]);
  talk.bounds(true, first);
  assert.deepEqual([talk.held.first, talk.passed.value], [first, 0]);
});

test("records that wait for the item before them are forgotten where the oldest items go", async () => {
  const { talk, streams, server, ids } = await tooMany();
  // A page of records alone, and then no answer: no item before them is held.
  server.pages.set("100.a", page([], { older: "90.a", passed: 4 }));
  server.pages.set("90.a", new Unreached("no answer"));
  await talk.loadOlder();
  assert.deepEqual([talk.older.value, talk.passed.value], ["failed", 4]);
  talk.bounds(true, null);
  assert.equal(talk.passed.value, 0);
  // Two pages of lines come before what is left, and the first of them stays where the oldest go once more.
  const first = ids()[0]!;
  server.pages.set(`${first - 1}.a`, page(lines(first - 10, first - 1), { older: "x.a" }));
  server.pages.set("x.a", page(lines(first - 20, first - 11), { older: "y.a" }));
  await talk.loadOlder();
  await talk.loadOlder();
  for (let last = ids().at(-1)!; talk.held.end - talk.held.first <= HELD_MOST; last += 500) await streams[0]!.give(appended(`${last + 500}.a`, last + 1, last + 500));
  talk.bounds(true, talk.held.numberOf(`${first - 10}.0`)!);
  assert.deepEqual([ids()[0], talk.passed.value], [first - 10, 0]);
});

test("an answer that comes after the view closed is taken by nobody, and opens no stream", async () => {
  let answer: (page: TranscriptPage) => void = () => {};
  const { talk, streams, clock } = running(new Promise<TranscriptPage>((done) => (answer = done)));
  await settle();
  talk.stop();
  answer(page(lines(1, 2)));
  await settle();
  assert.deepEqual([streams.length, talk.loaded.value, clock.waiting], [0, false, 0]);
});

test("an older page whose cursor fits the file no longer says that the file is another one", async () => {
  const { talk, server, ids } = running(page(lines(9, 10), { older: "8.a" }));
  await settle();
  server.pages.set("8.a", refused(410, "cursor_unknown"));
  server.pages.set(null, page(lines(21, 22)));
  await talk.loadOlder();
  await settle();
  assert.deepEqual([ids(), talk.dropped.value], [[21, 22], "replaced"]);
});

test("nothing to read is said in the server's words, and the conversation comes once there is one", async () => {
  const none = page([], { newer: null, unread: { why: "none_listed", says: "List its folder." } });
  const { talk, streams, server, ids } = running(none);
  await settle();
  assert.equal(talk.unread.value, "List its folder.");
  assert.deepEqual(streams[0]!.asked, { after: null, lastId: null });
  await streams[0]!.give({ kind: "unread", data: none.unread! });
  assert.deepEqual([talk.stream.value, talk.problem.value], ["live", null], "it is no error");
  server.pages.set(null, page(lines(1, 2)));
  await streams[0]!.give({ kind: "reset", data: { reason: "found", cursor: "2.a" } });
  assert.deepEqual([ids(), talk.unread.value, talk.dropped.value], [[1, 2], null, null]);
  await streams[1]!.give(caughtUp("2.a"), { kind: "unread", data: { why: "gone", says: "It is gone." } });
  assert.deepEqual([ids(), talk.unread.value], [[1, 2], "It is gone."], "what was read stays");
});

test("a file that reads again goes on where it stood, and what was held stays with the lines before it", async () => {
  const { talk, streams, asked, server, ids } = running(page(lines(9, 10), { newer: "10.a", older: "8.a" }));
  await settle();
  server.pages.set("8.a", page(lines(5, 8), { older: "4.a" }));
  await talk.loadOlder();
  await streams[0]!.give(caughtUp("10.a"), { kind: "unread", data: { why: "locked", says: "Not now." } });
  assert.equal(talk.unread.value, "Not now.");
  server.pages.set("4.a", page([], { newer: null, unread: { why: "locked", says: "Not now." } }));
  await talk.loadOlder();
  assert.equal(talk.older.value, "failed");
  await streams[0]!.give(appended("12.a", 11, 12));
  assert.equal(talk.unread.value, "Not now.", "the stream says when it is whole again");
  await streams[0]!.give(caughtUp("12.a"));
  assert.deepEqual([ids(), talk.unread.value, talk.dropped.value, talk.held.epoch], [[5, 6, 7, 8, 9, 10, 11, 12], null, null, 1]);
  assert.deepEqual(asked, [null, "8.a", "4.a"], "no page is asked again");
});

test("a page that was asked for before the file was replaced, and comes after it, is dropped", async () => {
  const { talk, streams, server, ids } = running(page(lines(9, 10), { newer: "10.a", older: "8.a" }));
  await settle();
  let answer: (page: TranscriptPage) => void = () => {};
  server.pages.set("8.a", new Promise<TranscriptPage>((done) => (answer = done)));
  void talk.loadOlder();
  await settle();
  server.pages.set(null, page(lines(51, 52), { newer: "52.b" }));
  await streams[0]!.give({ kind: "reset", data: { reason: "replaced", cursor: "52.b" } });
  answer(page(lines(7, 8)));
  await settle();
  assert.deepEqual(ids(), [51, 52]);
});

test("a file that is found while the stream is broken is read when the new stream has caught up", async () => {
  const { clock, talk, streams, server, ids } = running(page([], { newer: null, unread: { why: "not_looked", says: "Not yet." } }));
  await settle();
  await streams[0]!.give({ kind: "unread", data: { why: "not_looked", says: "Not yet." } });
  await streams[0]!.breaks();
  server.pages.set(null, page(lines(1, 3)));
  clock.move(RETRY_MS);
  await settle();
  await streams[1]!.give(caughtUp("3.a"));
  assert.deepEqual([ids(), talk.unread.value], [[1, 2, 3], null]);
});

test("a server that has no place for the stream is asked again, and one that refuses it is not: the list stays, and the reason is said", async () => {
  const { clock, talk, streams, server, asked, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  server.refuses = refused(503, "busy");
  await settle();
  assert.equal(talk.stream.value, "busy");
  clock.move(RETRY_MS);
  await settle();
  assert.deepEqual([talk.stream.value, asked.length], ["busy", 1]);
  server.refuses = new Refused(400, { error: "cursor_malformed", message: "The cursor \u{202e} does not read." } as ConstructorParameters<typeof Refused>[1]);
  clock.move(RETRY_MS);
  await settle();
  const { tries } = server;
  server.refuses = null;
  clock.move(10 * RETRY_MOST_MS);
  await settle();
  assert.deepEqual([talk.stream.value, talk.refused.value, server.tries, asked.length], ["refused", "The cursor \\u{202e} does not read", tries, 1]);
  assert.deepEqual([ids(), talk.held.epoch], [[1, 2], 1]);
  // A page that was hidden and is shown asks again, after what it holds.
  talk.pause();
  talk.resume();
  await settle();
  await streams[0]!.give(caughtUp("2.a"));
  assert.deepEqual([streams[0]!.asked.after, talk.stream.value, talk.refused.value, asked.length], ["2.a", "live", null, 1]);
});

test("a daemon that does not answer is asked again, a session that is not there is not, and an ended credential ends all", async () => {
  const lost = running(new Unreached("no answer"));
  await settle();
  assert.match(lost.talk.problem.value ?? "", /did not answer/);
  lost.server.pages.set(null, page(lines(1, 1)));
  lost.clock.move(RETRY_MS);
  await settle();
  assert.deepEqual([lost.ids(), lost.talk.problem.value], [[1], null]);

  const gone = running(refused(404, "not_found"));
  await settle();
  assert.deepEqual([gone.talk.missing.value, gone.talk.problem.value], [true, null]);
  assert.deepEqual([gone.talk.stream.value, gone.clock.waiting, gone.streams.length], ["off", 0, 0]);

  const ended = running(refused(401, "token_refused"));
  await settle();
  assert.deepEqual([ended.server.ended, ended.clock.waiting, ended.streams.length], [1, 0, 0]);
});

test("a hidden page gives its stream back and goes on after what it holds, and a view that closes leaves nothing behind", async () => {
  const { talk, clock, streams, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  await settle();
  await streams[0]!.give(caughtUp("2.a"), appended("3.a", 3, 3));
  talk.pause();
  await settle();
  assert.deepEqual([streams[0]!.open, talk.stream.value, clock.waiting], [false, "paused", 0]);
  talk.resume();
  await settle();
  assert.deepEqual(streams[1]!.asked, { after: null, lastId: "3.a" });
  await streams[1]!.give(appended("4.a", 4, 4), caughtUp("4.a"));
  assert.deepEqual(ids(), [1, 2, 3, 4]);
  talk.stop();
  await settle();
  assert.deepEqual([streams[1]!.open, clock.waiting, talk.stream.value], [false, 0, "off"]);
});

/** Holds that a page which was hidden and shown again opens its stream after the page that came, and is live. */
async function goesOn({ talk, streams, ids }: ReturnType<typeof running>, want: number[]): Promise<void> {
  const stream = streams.at(-1)!;
  assert.deepEqual([ids(), talk.stream.value, stream.open], [want, "connecting", true]);
  assert.deepEqual(stream.asked, { after: `${want.at(-1)}.a`, lastId: null });
  const next = want.at(-1)! + 1;
  await stream.give(caughtUp(`${next - 1}.a`), appended(`${next}.a`, next, next));
  assert.deepEqual([ids(), talk.stream.value], [[...want, next], "live"]);
}

test("a page that is shown while its first page is on its way goes on, also where it began hidden", async () => {
  for (const early of [true, false]) {
    const one = running(new Promise<TranscriptPage>(() => {}));
    if (!early) await settle();
    one.talk.pause();
    await settle();
    one.server.pages.set(null, page(lines(1, 2), { newer: "2.a" }));
    one.talk.resume();
    await settle();
    await goesOn(one, [1, 2]);
  }
});

test("a page that is shown while its page is asked for again after a failure goes on", async () => {
  const one = running(new Unreached("no answer"));
  await settle();
  one.talk.pause();
  one.server.pages.set(null, page(lines(1, 2), { newer: "2.a" }));
  one.talk.resume();
  await settle();
  await goesOn(one, [1, 2]);
  assert.equal(one.talk.problem.value, null);
});

test("a page that is hidden and shown while the page of a reset is on its way goes on", async () => {
  const one = running(page(lines(1, 2), { newer: "2.a" }));
  await settle();
  one.server.pages.set(null, new Promise(() => {}));
  await one.streams[0]!.give(caughtUp("2.a"), { kind: "reset", data: { reason: "replaced", cursor: "8.a" } });
  one.talk.pause();
  await settle();
  one.server.pages.set(null, page(lines(7, 8), { newer: "8.a" }));
  one.talk.resume();
  await settle();
  await goesOn(one, [7, 8]);
});

test("a hidden page whose newest page fails asks for nothing until it is shown", async () => {
  const one = running(new Unreached("no answer"));
  one.talk.pause();
  await settle();
  assert.equal(one.asked.length, 1);
  one.clock.move(10 * RETRY_MOST_MS);
  await settle();
  assert.equal(one.asked.length, 1);
  one.server.pages.set(null, page(lines(1, 2), { newer: "2.a" }));
  one.talk.resume();
  await settle();
  await goesOn(one, [1, 2]);
});

test("a page that is hidden while the file is read again reads it when it is shown", async () => {
  const { talk, streams, server, ids } = running(page(lines(1, 2), { newer: "2.a" }));
  await settle();
  server.pages.set(null, new Unreached("no answer"));
  await streams[0]!.give({ kind: "reset", data: { reason: "cut", cursor: "1.b" } });
  talk.pause();
  server.pages.set(null, page(lines(31, 32), { newer: "2.b" }));
  talk.resume();
  await settle();
  assert.deepEqual(ids(), [31, 32]);
});
