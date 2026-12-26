// The live store, against a stream whose frames the test sends and a clock that the test moves.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Refused } from "../../src/api/client.ts";
import { type Frame, framesOf } from "../../src/api/stream.ts";
import type { Mark } from "../../src/shell/live/marks.ts";
import { type Connect, HIDDEN_CLOSE_MS, LiveHub, RETRY_MS, SILENT_MS } from "../../src/shell/live/store.ts";
import { HandClock } from "../kit/clock.ts";

/** Lets every promise that waits settle, with no time passing. */
function settle(): Promise<void> {
  return new Promise((done) => setImmediate(done));
}

/** A stream of a test: the frames that the test sends, until it ends, fails or is aborted. */
class Wire implements AsyncIterable<Frame> {
  readonly #queue: ({ frame: Frame } | { end: true } | { fail: unknown })[] = [];
  #wake: (() => void) | null = null;

  constructor(signal: AbortSignal) {
    signal.addEventListener("abort", () => this.fail(new DOMException("aborted", "AbortError")));
  }

  send(...frames: Frame[]): void {
    for (const frame of frames) this.#queue.push({ frame });
    this.#wake?.();
  }

  end(): void {
    this.#queue.push({ end: true });
    this.#wake?.();
  }

  fail(error: unknown): void {
    this.#queue.push({ fail: error });
    this.#wake?.();
  }

  async *[Symbol.asyncIterator](): AsyncGenerator<Frame> {
    for (;;) {
      while (this.#queue.length === 0) await new Promise<void>((wake) => (this.#wake = wake));
      this.#wake = null;
      const next = this.#queue.shift()!;
      if ("end" in next) return;
      if ("fail" in next) throw next.fail;
      yield next.frame;
    }
  }
}

interface Connection {
  after: string | null;
  lastId: string | null;
  projects: string[] | null;
  signal: AbortSignal;
  wire: Wire;
}

/** A hub on a hand clock whose connections the test sees, each refused by the next of `refusals`
 * while one is left. */
function hub(refusals: unknown[] = []) {
  const clock = new HandClock();
  const connections: Connection[] = [];
  const marks: Mark[] = [];
  const connect: Connect = async (after, lastId, projects, signal) => {
    const wire = new Wire(signal);
    connections.push({ after, lastId, projects, signal, wire });
    const refusal = refusals.shift();
    if (refusal !== undefined) throw refusal;
    return wire;
  };
  const live = new LiveHub(clock, connect);
  live.subscribe((mark) => marks.push(mark));
  const last = (): Connection => {
    const connection = connections.at(-1);
    assert.ok(connection !== undefined, "a connection");
    return connection;
  };
  return { clock, connections, marks, live, last };
}

function event(id: string, item: Record<string, unknown>): Frame {
  return { kind: "event", id, data: { cursor: id, again: false, ...item } } as unknown as Frame;
}

const READ = (id: string, run: string) => event(id, { state: "read", stored_version: 1, event: { run } });
const CAUGHT_UP = (id: string): Frame => ({ kind: "caught_up", id, data: { cursor: id, narrowed: null } });
const RESET = (id: string): Frame => ({ kind: "reset", id, data: { cursor: id, reason: "cursor_unknown" } });

test("the stream starts after the cursor of the first load, and a reconnect sends the id of the last frame", async () => {
  const { clock, connections, live, last } = hub();
  live.start("c.0", ["p1"]);
  await settle();
  assert.deepEqual([last().after, last().lastId, last().projects], ["c.0", null, ["p1"]]);
  assert.equal(live.state.value, "connecting");
  last().wire.send({ kind: "retry", ms: RETRY_MS }, READ("s.1", "r1"), CAUGHT_UP("s.2"));
  await settle();
  assert.equal(live.state.value, "live");
  assert.equal(live.lastId, "s.2", "the id of a caught_up is taken");
  last().wire.end();
  await settle();
  assert.equal(live.state.value, "retrying");
  assert.equal(last().signal.aborted, true, "the connection that ended is let go");
  clock.move(RETRY_MS - 1);
  await settle();
  assert.equal(connections.length, 1, "the store waits RETRY_MS");
  clock.move(1);
  await settle();
  assert.equal(connections.length, 2);
  assert.equal(last().lastId, "s.2", "a reconnect names the id of the last frame taken");
  last().wire.send(RESET("s.5"));
  await settle();
  last().wire.fail(new TypeError("network"));
  await settle();
  clock.move(RETRY_MS);
  await settle();
  assert.equal(last().lastId, "s.5", "the id of a reset is taken");
  live.stop();
});

test("a frame of a kind that the build does not know moves the last id, marks the lists, and a reconnect names it", async () => {
  const { clock, marks, live, last } = hub();
  live.start("c.4", null);
  await settle();
  last().wire.send(READ("c.5", "r1"), CAUGHT_UP("c.6"), { kind: "other", id: "c.7", event: "compacted" }, { kind: "other", id: null, event: "later_kind" });
  await settle();
  assert.deepEqual(
    marks.map((mark) => [mark.all, mark.lists, [...mark.runs]]),
    [
      [false, true, ["r1"]],
      [false, true, []],
    ],
    "the frame with an id marks every list, and the one without marks nothing",
  );
  assert.equal(live.lastId, "c.7", "the id of the last frame taken, whatever its kind");
  last().wire.end();
  await settle();
  clock.move(RETRY_MS);
  await settle();
  assert.equal(last().lastId, "c.7", "a reconnect names it");
  live.stop();
});

test("the caught_up of a connection after a break marks the lists, and that of a first connection nothing", async () => {
  const { clock, marks, live, last } = hub();
  live.start("c.0", null);
  await settle();
  last().wire.send(CAUGHT_UP("c.1"));
  await settle();
  assert.equal(marks.length, 0, "a stream that starts after a load marks nothing");
  last().wire.end();
  await settle();
  clock.move(RETRY_MS);
  await settle();
  last().wire.send(CAUGHT_UP("c.2"));
  await settle();
  assert.deepEqual(
    marks.map((mark) => [mark.all, mark.lists, [...mark.runs]]),
    [[false, true, []]],
    "the page loads its lists again, which anchor its time anew",
  );
  last().wire.send(CAUGHT_UP("c.3"));
  await settle();
  assert.equal(marks.length, 1, "once for each break");
  live.stop();
});

test("a retry frame sets the wait before the next connection", async () => {
  const { clock, connections, live, last } = hub();
  live.start("c.0", null);
  await settle();
  last().wire.send({ kind: "retry", ms: 5_000 });
  last().wire.end();
  await settle();
  clock.move(RETRY_MS);
  await settle();
  assert.equal(connections.length, 1);
  clock.move(5_000 - RETRY_MS);
  await settle();
  assert.equal(connections.length, 2);
  live.stop();
});

test("a left drops its id: the lists are marked, and a reconnect names it", async () => {
  const { clock, marks, live, last } = hub();
  live.start("c.0", ["p1"]);
  await settle();
  last().wire.send(CAUGHT_UP("s.1"), event("s.2", { state: "left", again: true, id: "e1" }));
  await settle();
  assert.equal(marks.length, 1);
  assert.deepEqual([marks[0]!.all, marks[0]!.lists, [...marks[0]!.runs]], [false, true, []]);
  assert.equal(live.lastId, "s.2");
  last().wire.end();
  await settle();
  clock.move(RETRY_MS);
  await settle();
  assert.equal(last().lastId, "s.2", "the left is not asked for again");
  live.stop();
});

test("a reset marks all, and an event of a run marks the lists and its tree", async () => {
  const { marks, live, last } = hub();
  live.start("c.0", null);
  await settle();
  last().wire.send(RESET("s.1"), READ("s.2", "r7"), { kind: "alive" });
  await settle();
  assert.equal(marks.length, 2, "a comment marks nothing");
  assert.equal(marks[0]!.all, true);
  assert.deepEqual([marks[1]!.all, marks[1]!.lists, [...marks[1]!.runs]], [false, true, ["r7"]]);
  live.stop();
});

test("a silent stream counts as broken at SILENT_MS, and a comment keeps it", async () => {
  const { clock, connections, live, last } = hub();
  live.start("c.0", null);
  await settle();
  last().wire.send(CAUGHT_UP("s.1"));
  await settle();
  clock.move(SILENT_MS - 1);
  await settle();
  last().wire.send({ kind: "alive" });
  await settle();
  clock.move(SILENT_MS - 1);
  await settle();
  assert.equal(live.state.value, "live", "a comment counts as life");
  assert.equal(last().signal.aborted, false);
  clock.move(1);
  await settle();
  assert.equal(last().signal.aborted, true, "the silent connection is cut");
  assert.equal(live.state.value, "retrying");
  clock.move(RETRY_MS);
  await settle();
  assert.equal(connections.length, 2);
  assert.equal(last().lastId, "s.1");
  live.stop();
});

test("a request that is never answered breaks at SILENT_MS", async () => {
  const clock = new HandClock();
  const signals: AbortSignal[] = [];
  const live = new LiveHub(clock, (_after, _lastId, _projects, signal) => {
    signals.push(signal);
    return new Promise((_, refuse) => signal.addEventListener("abort", () => refuse(new DOMException("aborted", "AbortError"))));
  });
  live.start("c.0", null);
  await settle();
  clock.move(SILENT_MS);
  await settle();
  assert.equal(live.state.value, "retrying");
  clock.move(RETRY_MS);
  await settle();
  assert.equal(signals.length, 2);
  live.stop();
  await settle();
  assert.equal(clock.waiting, 0, "a stopped store leaves no timer");
});

test("a busy daemon is asked again after RETRY_MS", async () => {
  const busy = new Refused(503, { error: "busy", message: "sixteen streams" });
  const { clock, connections, live } = hub([busy, busy]);
  live.start("c.0", null);
  await settle();
  assert.equal(live.state.value, "busy");
  clock.move(RETRY_MS);
  await settle();
  assert.equal(connections.length, 2);
  assert.equal(live.state.value, "busy");
  clock.move(RETRY_MS);
  await settle();
  assert.equal(connections.length, 3);
  assert.equal(live.state.value, "connecting");
  live.stop();
});

test("401 ends the stream for good", async () => {
  for (const error of ["token_refused", "token_missing"]) {
    const { clock, connections, live } = hub([new Refused(401, { error, message: "refused" })]);
    live.start("c.0", null);
    await settle();
    assert.equal(live.state.value, "ended", error);
    clock.move(HIDDEN_CLOSE_MS);
    await settle();
    assert.equal(connections.length, 1, error);
    live.hidden();
    clock.move(HIDDEN_CLOSE_MS);
    live.shown();
    assert.equal(live.state.value, "ended", "a page shown again after its credential ended stays ended");
  }
});

test("a chosen project that is gone marks everything, and the stream is asked again after RETRY_MS", async () => {
  const gone = new Refused(400, { error: "bad_parameter", message: "no such project", parameter: "project" });
  const { clock, connections, marks, live } = hub([gone]);
  live.start("c.0", ["gone"]);
  await settle();
  assert.equal(marks.length, 1);
  assert.equal(marks[0]!.all, true);
  live.start("c.1", ["gone"]);
  await settle();
  assert.equal(connections.length, 1, "the same choice waits for the retry");
  live.start("c.1", ["kept"]);
  await settle();
  assert.equal(connections.length, 2, "another choice starts at once");
  assert.deepEqual(connections[1]!.projects, ["kept"]);
  clock.move(RETRY_MS);
  await settle();
  assert.equal(connections.length, 2, "the retry of the old choice is cancelled");
  live.stop();
});

test("another choice of projects starts a new stream after its own cursor, and the same keeps the stream", async () => {
  const { connections, live, last } = hub();
  live.start("c.0", ["p1"]);
  await settle();
  last().wire.send(CAUGHT_UP("s.1"));
  await settle();
  live.start("c.1", ["p1"]);
  await settle();
  assert.equal(connections.length, 1);
  live.start("c.2", null);
  await settle();
  assert.equal(connections.length, 2);
  assert.equal(connections[0]!.signal.aborted, true);
  assert.deepEqual([last().after, last().lastId, last().projects], ["c.2", null, null]);
  live.stop();
});

test("a page hidden for a day holds no stream, and reloads when shown again", async () => {
  const { clock, connections, marks, live, last } = hub();
  live.start("c.0", null);
  await settle();
  last().wire.send(CAUGHT_UP("s.1"));
  await settle();
  /** Moves the clock on by `ms`, with the comment of the daemon after each silence of 15 s. */
  const pass = async (ms: number): Promise<void> => {
    for (let left = ms; left > 0; left -= 15_000) {
      clock.move(Math.min(left, 15_000));
      last().wire.send({ kind: "alive" });
      await settle();
    }
  };
  live.hidden();
  await pass(HIDDEN_CLOSE_MS - 1);
  live.shown();
  live.hidden();
  await pass(HIDDEN_CLOSE_MS - 1);
  assert.equal(live.state.value, "live", "a page hidden for less than HIDDEN_CLOSE_MS at a time keeps its stream");
  assert.equal(connections.length, 1);
  clock.move(1);
  await settle();
  assert.equal(live.state.value, "paused");
  assert.equal(last().signal.aborted, true, "the stream is given back");
  clock.move(24 * 60 * 60_000);
  await settle();
  assert.equal(connections.length, 1, "a hidden page connects to nothing");
  assert.equal(marks.length, 0);
  live.shown();
  assert.equal(live.state.value, "idle");
  assert.equal(marks.length, 1);
  assert.equal(marks[0]!.all, true, "every view is loaded again");
  live.start("c.9", null);
  await settle();
  assert.equal(connections.length, 2);
  assert.deepEqual([last().after, last().lastId], ["c.9", null], "the new stream follows the cursor of the new load, and no day of backlog");
  live.stop();
});

test("a page that is hidden, or paused, opens no stream: a load that ends meanwhile leaves it to the page shown", async () => {
  const { clock, connections, marks, live, last } = hub();
  live.start("c.0", null);
  await settle();
  live.hidden();
  clock.move(HIDDEN_CLOSE_MS);
  await settle();
  assert.equal(live.state.value, "paused");
  // A load that ended while the page is paused: at midnight, or after a failure.
  live.start("c.5", null);
  await settle();
  assert.equal(connections.length, 1, "no stream is opened while the page is hidden and paused");
  assert.equal(live.state.value, "paused");
  // Another choice of projects too.
  live.start("c.6", ["p-1"]);
  await settle();
  assert.equal(connections.length, 1);
  live.shown();
  assert.equal(live.state.value, "idle");
  assert.equal(marks.at(-1)?.all, true, "the page shown loads every view again");
  live.start("c.9", ["p-1"]);
  await settle();
  assert.equal(connections.length, 2);
  assert.deepEqual([last().after, last().projects], ["c.9", ["p-1"]], "the stream follows the cursor of the load after the page was shown");
  live.stop();
});

test("a page hidden for less than HIDDEN_CLOSE_MS opens no new stream for another choice, and one that starts hidden is paused by its first load", async () => {
  const { clock, connections, marks, live, last } = hub();
  live.start("c.0", null);
  await settle();
  live.hidden();
  live.start("c.1", ["p-1"]);
  await settle();
  assert.equal(last().signal.aborted, true, "the stream of the choice before is given back");
  assert.equal(connections.length, 1);
  assert.equal(live.state.value, "paused");
  clock.move(HIDDEN_CLOSE_MS);
  await settle();
  live.shown();
  assert.equal(marks.at(-1)?.all, true);
  live.stop();

  const background = hub();
  background.live.hidden();
  background.live.start("c.0", null);
  await settle();
  assert.equal(background.connections.length, 0, "a page that starts hidden holds no place of the daemon");
  assert.equal(background.live.state.value, "paused");
  background.live.shown();
  assert.equal(background.marks.at(-1)?.all, true);
  background.live.start("c.3", null);
  await settle();
  assert.equal(background.connections.length, 1);
  assert.equal(background.last().after, "c.3");
  background.live.stop();
});

test("the store says whether the page is hidden, from the moment it is", () => {
  const live = new LiveHub(new HandClock(), () => new Promise(() => {}));
  const says = [live.isHidden.value];
  live.hidden();
  says.push(live.isHidden.value);
  live.shown();
  says.push(live.isHidden.value);
  assert.deepEqual(says, [false, true, false]);
  live.stop();
});

test("frames split across chunks are taken whole", async () => {
  const clock = new HandClock();
  const encoder = new TextEncoder();
  let body: ReadableStreamDefaultController<Uint8Array> | null = null;
  const live = new LiveHub(clock, async (_after, _lastId, _projects, signal) => {
    const stream = new ReadableStream<Uint8Array>({ start: (controller) => void (body = controller) });
    signal.addEventListener("abort", () => body?.error(new DOMException("aborted", "AbortError")));
    return framesOf(new Response(stream, { headers: { "Content-Type": "text/event-stream" } }));
  });
  const marks: Mark[] = [];
  live.subscribe((mark) => marks.push(mark));
  live.start("c.0", null);
  await settle();
  const text = ["retry: 2000\r\n\r\nid: s.1\r\nevent: event\r\n", 'data: {"state":"read","cursor":"s.1","again":false,"stored_version":1,"event":{"ru', 'n":"r1"}}\r', "\n\r\nid: s.2\r\nevent: caught_up\r\ndata: {\"cursor\":\"s.2\",\"narrowed\":null}\r\n\r\n"];
  for (const chunk of text) {
    body!.enqueue(encoder.encode(chunk));
    await settle();
  }
  assert.deepEqual(
    marks.map((mark) => [...mark.runs]),
    [["r1"]],
  );
  assert.equal(live.lastId, "s.2");
  assert.equal(live.state.value, "live");
  live.stop();
});
