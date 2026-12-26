// Whether a session took up a prompt that the page sent: it goes by the id that Hive gave the prompt and by nothing
// else, and a prompt of which no such event comes stays sent. The daemon is a fake that the test answers, and the
// clock is moved by hand.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Press } from "../../src/api/press.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { Prompts } from "../../src/tabs/cockpit/actions/talk/prompts.ts";
import { Taken } from "../../src/tabs/cockpit/actions/talk/taken.ts";
import { HandClock } from "../kit/clock.ts";

const NONE = { first: 0, end: 0, at: () => assert.fail("the conversation holds nothing") };
const REACHED = "session.prompt_reached";
type Read = { id: string; ask: { values?: { event: string }; query?: { after: string } } };
const event = (kind: string, data: object, state = "read") => ({ state, event: { kind, data } });
const reached = (id: string) => event(REACHED, { harness_id: id });

/** A page whose daemon records the prompts as the events e1, e2 and so on, each at the cursor of its number, with
 * the ids p1, p2 and so on. */
function page() {
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const reads: Read[] = [];
  /** What the log holds after a cursor, as pages. */
  const log = new Map<string, object[][]>();
  const of = { recorded: (n: string): object => event("session.prompted", { prompt: `p${n}`, body: {} }), fails: false };
  let count = 0;
  const api = {
    async command(by: Press) {
      by.use();
      count += 1;
      return { command: `c${count}`, event: `e${count}`, cursor: `${count}` };
    },
    async get(id: string, ask: Read["ask"]) {
      reads.push({ id, ask });
      if (of.fails) throw new Error("no answer");
      if (id === "events.get") return { item: of.recorded(ask.values!.event.slice(1)) };
      const [from, nth = "0"] = ask.query!.after.split("+");
      const pages = log.get(from!) ?? [[]];
      return { items: pages[Number(nth)], next: Number(nth) + 1 < pages.length ? `${from}+${Number(nth) + 1}` : null };
    },
  };
  const given = { api, clock, live: { subscribe: (listener: (mark: Mark) => void) => (listeners.add(listener), () => listeners.delete(listener)) } } as never;
  const prompts = new Prompts(given);
  const taken = new Taken(given, prompts, () => "s1");
  const moved = async (ms: number): Promise<void> => {
    clock.move(ms);
    for (let turn = 0; turn < 10; turn += 1) await new Promise((done) => setImmediate(done));
  };
  return {
    prompts, taken, reads, log, of, listeners, moved,
    stands: () => prompts.sent("s1").map((one) => `${one.text}: ${one.stand.at}`),
    says: async (text: string): Promise<void> => {
      prompts.writes("s1", text);
      await prompts.send(new Press("a control of a test"), "s1", NONE, 0);
      taken.changed();
    },
    /** The live stream says that the log grew. */
    grows: async (): Promise<void> => {
      for (const listener of listeners) listener(all());
      await moved(AGAIN_MS);
    },
  };
}

test("a prompt is taken up once the log names it by the id that Hive gave it, and is asked for no more then", async () => {
  const { says, stands, grows, moved, log, reads } = page();
  await says("go on");
  await moved(0);
  assert.deepEqual(reads, [
    { id: "events.get", ask: { values: { event: "e1" } } },
    { id: "events.list", ask: { query: { session: "s1", kind: [REACHED], after: "1" } } },
  ]);
  assert.deepEqual(stands(), ["go on: sent"]);
  await moved(10 * 60_000);
  assert.deepEqual([stands(), reads.length], [["go on: sent"], 2], "nothing is said of it, and nothing is asked with no event");
  log.set("1", [[reached("p1")]]);
  await grows();
  assert.deepEqual(stands(), ["go on: taken"]);
  assert.deepEqual(reads.map((read) => read.id), ["events.get", "events.list", "events.list"], "its id is read once");
});

test("of two prompts with the same words the one is taken up whose id the log names, on whatever page it stands", async () => {
  const { says, stands, moved, log, grows } = page();
  await says("go on");
  await says("go on");
  log.set("1", [[reached("p9")], [reached("p2")]]).set("2", [[reached("p9")], [reached("p2")]]);
  await moved(0);
  assert.deepEqual(stands(), ["go on: sent", "go on: taken"]);
  log.set("1", [[reached("p2")], [reached("p1")]]);
  await grows();
  assert.deepEqual(stands(), ["go on: taken", "go on: taken"]);
});

test("an event that names another prompt, or that this build does not read as one, leaves the prompt sent", async () => {
  for (const other of [reached("p2"), reached("P1"), event(REACHED, {}), event(REACHED, { harness_id: "p1" }, "unread"), event("session.prompted", { harness_id: "p1" })]) {
    const { says, stands, moved, log } = page();
    log.set("1", [[other]]);
    await says("go on");
    await moved(0);
    assert.deepEqual(stands(), ["go on: sent"], JSON.stringify(other));
  }
});

test("a prompt whose record names no id stays sent, and no event without one is taken for its own", async () => {
  for (const recorded of [event("session.prompted", { prompt: null }), event("session.prompted", { prompt: "p1" }, "unread")]) {
    const { says, stands, grows, moved, log, of, reads } = page();
    of.recorded = () => recorded;
    log.set("1", [[event(REACHED, { harness_id: null }), reached("p1")]]);
    await says("go on");
    await moved(0);
    await grows();
    assert.deepEqual([stands(), reads.map((read) => read.id)], [["go on: sent"], ["events.get"]]);
  }
});

test("a read that fails says nothing, and is made again after a pause for as long as the prompt is drawn", async () => {
  const { says, stands, moved, log, of, taken, reads, listeners } = page();
  log.set("1", [[reached("p1")]]);
  of.fails = true;
  await says("go on");
  await moved(0);
  assert.deepEqual([stands(), reads.length], [["go on: sent"], 1]);
  taken.ends();
  assert.equal(listeners.size, 0);
  await moved(10 * 60_000);
  assert.equal(reads.length, 1, "nothing asks once nothing draws it");
  taken.changed();
  await moved(0);
  of.fails = false;
  await moved(AGAIN_MS * 2);
  assert.deepEqual(stands(), ["go on: taken"]);
  taken.changed();
  assert.equal(listeners.size, 0, "nothing waits any more");
});
