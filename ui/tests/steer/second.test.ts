// An answer given in one surface shows on an open page within a second, on a clock that the test
// moves by hand: the Cockpit as it follows the installation (`../../src/tabs/cockpit/follow.ts`),
// with the live stream and the answers of a daemon that the test plays over what the mock gave for a
// sample run. The daemon sends the event of the answer as its log grows, and what the page takes from
// there until the item left Needs you is the time held here. That the daemon sends it, and that the
// command line and the terminal UI show it in time, is held against the hub of a daemon
// (`crates/hive/src/cli/steer/tests/second.rs`).

import assert from "node:assert/strict";
import { test } from "node:test";

import { computed, ref } from "vue";

import { Api, type Send } from "../../src/api/client.ts";
import type { InboxItemViewPage, Installation } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import type { Frame } from "../../src/api/stream.ts";
import type { Shell } from "../../src/shell/context.ts";
import { LiveHub } from "../../src/shell/live/store.ts";
import { Answering } from "../../src/tabs/cockpit/actions/answering.ts";
import { Commands } from "../../src/tabs/cockpit/actions/commands.ts";
import { follow, pageNow } from "../../src/tabs/cockpit/follow.ts";
import { HandClock } from "../kit/clock.ts";
import { fixtures, replay } from "../kit/record.ts";

/** The most that an answer takes to show. */
const SECOND_MS = 1_000;
/** The step by which the test moves the clock. */
const STEP_MS = 10;

/** Lets every promise that waits on an answer settle, without waiting for any time. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
}

const json = (status: number, body: unknown): Response => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

/** A daemon whose inbox holds one open item until an answer to it is taken, which every live stream
 * is then told of. */
function daemon() {
  const recorded = fixtures("export-214", 4332);
  const inbox = recorded.find((one) => one.asked === "/v1/inbox")?.answer as InboxItemViewPage;
  const [item] = inbox.items;
  assert.ok(item !== undefined && item.state === "open", "the checkpoint holds an open item");
  const streams: ((frame: Frame) => void)[] = [];
  const taken: { command: string | null; body: unknown }[] = [];
  let open = true;
  const answered = (): void => {
    open = false;
    const id = "m1-7900bf7d40b021f6.4333";
    const event = { cursor: id, again: false, state: "read", stored_version: 1, event: { kind: "needs_you.answered", run: item.run } };
    for (const tell of streams) tell({ kind: "event", id, data: event } as unknown as Frame);
  };

  /** A page over the daemon, with a clock of its own. */
  function page() {
    const clock = new HandClock();
    const answers = replay(recorded, false);
    const send: Send = async (target, init) => {
      if (target === "/v1/inbox") return json(200, { ...inbox, items: open ? [item] : [] });
      if (target === `/v1/inbox/${item!.item}`) return json(200, { at: inbox.at, cursor: inbox.cursor, item });
      if (target === `/v1/inbox/${item!.item}/answer`) {
        taken.push({ command: new Headers(init?.headers).get("Hive-Command"), body: JSON.parse(String(init?.body)) });
        answered();
        return json(202, { command: "c", event: "e", cursor: "m1-7900bf7d40b021f6.4333" });
      }
      return answers(target, init);
    };
    const live = new LiveHub(clock, async () => {
      const frames: Frame[] = [];
      let wake = (): void => {};
      streams.push((frame) => {
        frames.push(frame);
        wake();
      });
      return (async function* (): AsyncGenerator<Frame> {
        for (;;) {
          while (frames.length === 0) await new Promise<void>((woken) => (wake = woken));
          yield frames.shift()!;
        }
      })();
    });
    const shell: Shell = {
      api: new Api(send, { token: () => "a-credential-of-the-test" }),
      live,
      clock,
      installation: ref(recorded.find((one) => one.asked === "/v1/installation")?.answer as Installation),
      projects: ref([]),
      chosen: ref(null),
      within: computed(() => []),
      goWithin: () => {},
    };
    const followed = follow(shell);
    const row = () => pageNow(followed, shell)?.needs.find((one) => one.item === item!.item);
    /** How long the page takes from now, by its clock, until the item left it. */
    const takes = async (): Promise<number> => {
      const from = clock.now();
      await settle();
      while (row() !== undefined && clock.now() - from <= SECOND_MS) {
        clock.move(STEP_MS);
        await settle();
      }
      return clock.now() - from;
    };
    const loads = async (): Promise<void> => {
      clock.move(0);
      await settle();
      assert.ok(row() !== undefined, "the page asks for an answer to the item");
    };
    const stop = (): void => {
      followed.stop();
      live.stop();
    };
    return { shell, clock, row, takes, loads, stop };
  }

  return { page, answered, taken, item };
}

test("an answer that another surface gave leaves the page within a second", async () => {
  const { page, answered } = daemon();
  const { row, takes, loads, stop } = page();
  await loads();
  answered();
  const took = await takes();
  assert.equal(row(), undefined, "the item left the page");
  assert.ok(took <= SECOND_MS, `${took} ms`);
  stop();
});

test("an answer that a page gives is one command of the daemon, and leaves that page and another within a second", async () => {
  const { page, taken, item } = daemon();
  const [mine, other] = [page(), page()];
  await mine.loads();
  await other.loads();
  const commands = new Commands(mine.shell);
  const answering = new Answering(mine.shell, commands);
  const row = mine.row()!;
  answering.open("answer", { item: item.item, id: row.session, name: row.agent, run: row.run, node: row.node });
  mine.clock.move(0);
  await settle();
  answering.answer(new Press("a control of the test"), 0);
  assert.deepEqual([await mine.takes(), await other.takes()].map((took) => took <= SECOND_MS), [true, true]);
  assert.deepEqual([mine.row(), other.row()], [undefined, undefined], "the item left both pages");
  assert.deepEqual(taken.map(({ body }) => body), [{ choice: 0, text: null, seen: null }]);
  assert.match(taken[0]?.command ?? "", /^[0-9a-f-]{36}$/, "the command has an id");
  mine.stop();
  other.stop();
});
