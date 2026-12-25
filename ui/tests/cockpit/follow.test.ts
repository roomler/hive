// How the Cockpit follows the installation, on a clock that the test moves by hand and on the
// answers that the mock gave (`fixtures/`): it loads at once, starts the stream after the cursor of
// its load, shows the daemon's time and moves it on its whole minutes, loads the lists again after
// a sleep of the system, at midnight and after a change of the chosen projects, and keeps its page
// when a load fails.

import assert from "node:assert/strict";
import { test } from "node:test";

import { computed, ref } from "vue";

import { Api, type Send } from "../../src/api/client.ts";
import { EMPTY_FROM } from "../../src/api/empty.ts";
import type { Cursor, Installation, ProjectId, ProjectView, ProjectViewPage } from "../../src/api/generated.ts";
import type { Frame } from "../../src/api/stream.ts";
import type { Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import type { Connect } from "../../src/shell/live/store.ts";
import type { Shell } from "../../src/shell/context.ts";
import { LiveHub } from "../../src/shell/live/store.ts";
import { RETRY_MS } from "../../src/shell/live/store.ts";
import { SLEEP_MS } from "../../src/shell/clock.ts";
import { follow, pageNow } from "../../src/tabs/cockpit/follow.ts";
import { HandClock } from "../kit/clock.ts";
import { chosen as chosenOf, fixtures, ofRevision, type Recorded, replay } from "../kit/record.ts";

const MINUTE = 60_000;

/** Lets every promise that waits on an answer settle, without waiting for any time. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
}

interface Rig {
  shell: Shell;
  clock: HandClock;
  asked: string[];
  streams: { after: Cursor | null; projects: ProjectId[] | null }[];
  send: { now: Send };
}

/** A shell of the test's own over the recorded answers of a checkpoint, whole or narrowed by the
 * target that is asked. */
function rig(recorded: Recorded[], connect?: Connect): Rig {
  const clock = new HandClock();
  const asked: string[] = [];
  const whole = replay(recorded, false, asked);
  const narrowed = replay(recorded, true, asked);
  const send = { now: ((target, init) => (target.includes("project=") ? narrowed : whole)(target, init)) as Send };
  const api = new Api((target, init) => send.now(target, init), { token: () => "a-credential-of-the-test" });
  const streams: Rig["streams"] = [];
  const live = new LiveHub(clock, (after, lastId, projects, signal) => {
    streams.push({ after, projects });
    return connect === undefined ? new Promise<AsyncIterable<Frame>>(() => {}) : connect(after, lastId, projects, signal);
  });
  const installation = recorded.find((one) => one.asked === "/v1/installation")?.answer as Installation;
  const shell: Shell = {
    api,
    live,
    clock,
    installation: ref(installation),
    projects: ref<ProjectView[]>([]),
    chosen: ref<ProjectId[] | null>(null),
    within: computed(() => []),
    goWithin: () => {},
  };
  return { shell, clock, asked, streams, send };
}

test("the tab loads at once, and follows the stream after the cursor of that load", async () => {
  const { shell, clock, asked, streams } = rig(fixtures("export-214", 4332));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  assert.equal(asked.length, 13);
  assert.equal(followed.loaded.value?.cursor, "m1-7900bf7d40b021f6.4332");
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:14:00.000Z"));
  assert.deepEqual(streams, [{ after: "m1-7900bf7d40b021f6.4332", projects: null }]);
  followed.stop();
  shell.live.stop();
});

test("the time shown moves on each whole minute since the answer came, and not between", async () => {
  const { shell, clock } = rig(fixtures("export-214", 4332));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const at = Date.parse("2030-01-04T22:14:00.000Z");
  clock.move(MINUTE - 1);
  assert.equal(followed.now.value, at);
  clock.move(1);
  assert.equal(followed.now.value, at + MINUTE);
  clock.move(5 * MINUTE + 30_000);
  assert.equal(followed.now.value, at + 6 * MINUTE);
  followed.stop();
  shell.live.stop();
});

/** The answers of `rigged` with the `at` that `at()` gives where it gives one, as a daemon whose
 * time moved while the page's clock did not. */
function timed(rigged: Rig, at: () => string | null): void {
  const recorded = rigged.send.now;
  rigged.send.now = async (target, init) => {
    const answer = await recorded(target, init);
    const body = (await answer.json()) as Record<string, unknown>;
    const now = at();
    if (now !== null && typeof body.at === "string") body.at = now;
    return new Response(JSON.stringify(body), { status: answer.status, headers: { "Content-Type": "application/json" } });
  };
}

test("one time moves the head and every figure: the daemon's time, made at the time of the answers and moved on at its next whole minute", async () => {
  const rigged = rig(fixtures("export-214", 4332));
  // The answers came 31 seconds before the minute turns.
  timed(rigged, () => "2030-01-04T22:14:29.000Z");
  const { shell, clock } = rigged;
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const answers = Date.parse("2030-01-04T22:14:29.000Z");
  assert.equal(followed.now.value, answers, "the figures are made at the time of the answers, and not at the minute below it");
  const page = pageNow(followed, shell);
  assert.equal(page?.head.time, "Fri 4 Jan  22:14");
  clock.move(30_999);
  assert.equal(followed.now.value, answers);
  clock.move(1);
  assert.equal(followed.now.value, answers + 31_000, "the daemon's time is 22:15:00");
  assert.equal(pageNow(followed, shell)?.head.time, "Fri 4 Jan  22:15");
  clock.move(MINUTE - 1);
  assert.equal(followed.now.value, answers + 31_000);
  clock.move(1);
  assert.equal(followed.now.value, answers + 31_000 + MINUTE);
  followed.stop();
  shell.live.stop();
});

test("a figure counted to a time of the API is made at the daemon's time, and not at the whole minute below it", async () => {
  const rigged = rig(fixtures("cache", 18));
  // The cache of the session goes cold at 10:17:50; the answers came at 10:12:51.
  timed(rigged, () => "2030-01-09T10:12:51.000Z");
  const { shell, clock } = rigged;
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const cache = (): string[] | undefined => pageNow(followed, shell)?.cache.map((row) => `${row.agent} ${row.state}`);
  // The analyst's cache has 4 minutes and 59 seconds to go, and not the 5 minutes and 50 seconds
  // from 10:12:00.
  assert.deepEqual(cache(), ["analyst 4m"]);
  clock.move(9_000 + MINUTE);
  assert.deepEqual(cache(), ["analyst 3m"], "at the tick of 10:14:00, 3 minutes and 50 seconds are left");
  followed.stop();
  shell.live.stop();
});

test("a load shows the figures of its answers whatever time the load took, and a tick those of the whole minute that it fell at", async () => {
  const rigged = rig(fixtures("export-214", 4332));
  const { shell, clock, send } = rigged;
  // Each answer takes 10 ms, so the load ends 110 ms after its first answer came, at 22:14:00.
  const recorded = send.now;
  send.now = async (target, init) => {
    clock.move(10);
    return recorded(target, init);
  };
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const reset = (): string | undefined => pageNow(followed, shell)?.limits.at(-1)?.windows[0]?.reset;
  // The window resets at 23:00: 46 minutes from the answers, and not the 45 minutes and 59.9
  // seconds from the end of the load.
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:14:00.000Z"));
  assert.equal(reset(), "resets in 46m at 23:00");
  clock.move(MINUTE);
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:15:00.000Z"));
  assert.equal(reset(), "resets in 45m at 23:00");
  followed.stop();
  shell.live.stop();
});

test("a stream that connects again after a break loads the lists again, so a sleep of the system leaves no time behind", async () => {
  let connections = 0;
  const rigged = rig(fixtures("export-214", 4332), async () => {
    connections += 1;
    const first = connections === 1;
    return (async function* () {
      yield { kind: "caught_up", id: `s.${connections}`, data: { cursor: `s.${connections}`, narrowed: null } } as Frame;
      // The first connection breaks as the system goes to sleep; the next one stays.
      if (first) throw new TypeError("the connection was reset");
      await new Promise(() => {});
    })();
  });
  let asleep = false;
  timed(rigged, () => (asleep ? "2030-01-04T23:30:00.000Z" : null));
  const { shell, clock, asked } = rigged;
  const followed = follow(shell);
  clock.move(0);
  await settle();
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:14:00.000Z"));
  assert.equal(shell.live.state.value, "retrying");
  // The system slept for 76 minutes, which the clock of the page did not count.
  asleep = true;
  clock.sleep(76 * MINUTE);
  clock.move(RETRY_MS);
  await settle();
  clock.move(1_000);
  await settle();
  assert.equal(connections, 2);
  assert.equal(followed.now.value, Date.parse("2030-01-04T23:30:00.000Z"), "the head shows the daemon's time again");
  // The load after the break anchored the time anew after the sleep, so the tick that follows it
  // sees no sleep and loads nothing more.
  clock.move(1_000);
  await settle();
  assert.equal(asked.filter((target) => target === "/v1/nodes").length, 2, "the lists were loaded once after the break");
  followed.stop();
  shell.live.stop();
});

test("a sleep of the system that breaks no stream makes the next tick load the lists again, so the head shows the daemon's time again", async () => {
  // The stream lives through the sleep, as one over the loopback to a daemon on the same node does.
  const rigged = rig(fixtures("export-214", 4332), async () =>
    (async function* () {
      yield { kind: "caught_up", id: "s.1", data: { cursor: "s.1", narrowed: null } } as Frame;
      await new Promise(() => {});
    })(),
  );
  let woken = false;
  timed(rigged, () => (woken ? "2030-01-04T23:31:00.000Z" : null));
  const { shell, clock, asked, streams } = rigged;
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const first = asked.length;
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:14:00.000Z"));
  assert.equal(shell.live.state.value, "live");
  // The wall clock runs ahead by SLEEP_MS before each of two ticks, which is no sleep since the
  // tick before either, and is set back before a third: no load.
  for (const ms of [SLEEP_MS, SLEEP_MS, -30 * MINUTE]) {
    clock.sleep(ms);
    clock.move(MINUTE);
    await settle();
  }
  assert.equal(asked.length, first, "no load where the wall clock ran ahead by no more than SLEEP_MS since the tick before, or ran behind");
  assert.equal(followed.now.value, Date.parse("2030-01-04T22:17:00.000Z"));
  // The system slept for 75 minutes, which neither the clock of the page nor its timers counted.
  clock.sleep(75 * MINUTE);
  woken = true;
  clock.move(MINUTE - 1);
  await settle();
  assert.equal(asked.length, first, "nothing before the tick");
  clock.move(1);
  await settle();
  assert.deepEqual(asked.slice(first, first + 3), ["/v1/installation", "/v1/nodes", "/v1/projects"], "the tick loads the lists again");
  assert.equal(followed.now.value, Date.parse("2030-01-04T23:31:00.000Z"), "the head shows the daemon's time again");
  assert.equal(streams.length, 1, "the stream that lived on goes on");
  // The load anchored the time anew, and the tick after it sees no sleep.
  const again = asked.length;
  clock.move(MINUTE);
  await settle();
  assert.equal(asked.length, again);
  followed.stop();
  shell.live.stop();
});

test("midnight in the zone of the installation makes the lists stale, and not a minute before", async () => {
  const { shell, clock, asked } = rig(fixtures("export-214", 4332));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const first = asked.length;
  // 22:14 to 23:59.
  clock.move(105 * MINUTE);
  await settle();
  assert.equal(asked.length, first, "no load before midnight");
  clock.move(MINUTE);
  await settle();
  assert.deepEqual(asked.slice(first, first + 3), ["/v1/installation", "/v1/nodes", "/v1/projects"]);
  assert.ok(!asked.slice(first).some((target) => target.endsWith("/tree")), "the trees are kept");
  followed.stop();
  shell.live.stop();
});

test("a change of the chosen projects gives one load with the choice on every route, the limits stay whole, and the stream follows", async () => {
  const recorded = fixtures("export-214", 4332);
  const { shell, clock, asked, streams } = rig(recorded);
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const before = followed.loaded.value?.accounts.items.map((account) => JSON.stringify([account.reference, account.limits, account.today]));
  const first = asked.length;
  const project = chosenOf("export-214", 4332);
  shell.chosen.value = project;
  await settle();
  clock.move(1_000);
  await settle();
  // One load, and the choice on every route but the installation, the tree of the projects and the tree of a run.
  const again = asked.slice(first);
  assert.equal(again.length, first, again.join("\n"));
  assert.equal(new Set(again).size, again.length, "each route is asked once");
  for (const target of again) {
    const whole = target === "/v1/installation" || target === "/v1/projects" || target.endsWith("/tree");
    assert.equal(target.includes(`project=${project[0]}`), !whole, target);
  }
  // The limits stay whole: every account with its limits and its day, and the share of the choice
  // beside it.
  const after = followed.loaded.value?.accounts.items;
  assert.deepEqual(after?.map((account) => JSON.stringify([account.reference, account.limits, account.today])), before);
  assert.ok(after?.every((account) => account.narrowed_today !== null));
  assert.deepEqual(followed.loaded.value?.narrowed, project);
  assert.deepEqual(streams.at(-1), { after: "m1-7900bf7d40b021f6.4332", projects: project });
  followed.stop();
  shell.live.stop();
});

test("a page hidden past midnight opens no stream, and once shown it loads everything and follows after that load", async () => {
  const rigged = rig(fixtures("export-214", 4332));
  const { shell, clock, asked, streams, send } = rigged;
  // Each answer has a cursor of its own, in the order asked.
  const recorded = send.now;
  let count = 0;
  send.now = async (target, init) => {
    const answer = await recorded(target, init);
    const body = (await answer.json()) as Record<string, unknown>;
    count += 1;
    body.cursor = `c.${count}`;
    return new Response(JSON.stringify(body), { status: answer.status, headers: { "Content-Type": "application/json" } });
  };
  const followed = follow(shell);
  clock.move(0);
  await settle();
  assert.deepEqual(streams, [{ after: "c.2", projects: null }]);
  shell.live.hidden();
  clock.move(5 * MINUTE);
  await settle();
  assert.equal(shell.live.state.value, "paused");
  const before = asked.length;
  // 22:19 to midnight.
  clock.move(101 * MINUTE);
  await settle();
  assert.deepEqual(asked.slice(before, before + 2), ["/v1/installation", "/v1/nodes"], "midnight loads the lists");
  assert.equal(followed.loaded.value?.today, "2030-01-04", "the recorded answers stay on their day");
  assert.equal(streams.length, 1, "a hidden page takes no place of the daemon at midnight");
  assert.equal(shell.live.state.value, "paused");
  assert.equal(followed.loaded.value?.cursor, "c.8", "the kept tree is older than the fresh lists");
  shell.live.shown();
  await settle();
  clock.move(1_000);
  await settle();
  assert.ok(asked.slice(before).filter((target) => target.endsWith("/tree")).length === 1, "the page shown loads everything, its tree too");
  assert.equal(streams.length, 2);
  assert.deepEqual(streams[1], { after: followed.loaded.value?.cursor, projects: null });
  assert.equal(followed.loaded.value?.held[0]?.run, null, "the stream follows after the first answer of the whole load");
  followed.stop();
  shell.live.stop();
});

test("the head names the projects of the load that the panels show, never a choice whose load is in flight or failed", async () => {
  const recorded = fixtures("ep-7", 10789);
  const { shell, clock, send } = rig(recorded);
  shell.projects.value = (recorded.find((one) => !one.narrowed && one.asked === "/v1/projects")?.answer as ProjectViewPage).items;
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const head = (): string | undefined => pageNow(followed, shell)?.head.projects;
  assert.equal(head(), "projects: all");
  const working = send.now;
  send.now = async () => {
    throw new TypeError("the connection was reset");
  };
  shell.chosen.value = chosenOf("ep-7", 10789);
  assert.equal(head(), "projects: all", "while the load of the choice is in flight");
  await settle();
  clock.move(1_000);
  await settle();
  assert.match(followed.problem.value ?? "", /did not answer/);
  assert.equal(followed.loaded.value?.narrowed, null, "the panels show the whole installation");
  assert.equal(head(), "projects: all", "and after it failed");
  send.now = working;
  clock.move(RETRY_MS);
  await settle();
  assert.deepEqual(followed.loaded.value?.narrowed, chosenOf("ep-7", 10789));
  assert.equal(head(), "projects: media", "the head names the choice once its load came");
  followed.stop();
  shell.live.stop();
});

test("a refused credential ends the stream, and the shell closes the door", async () => {
  const { shell, clock, send } = rig(fixtures("export-214", 4332));
  send.now = async () => new Response(JSON.stringify({ error: "token_refused", message: "the credential is refused" }), { status: 401 });
  const followed = follow(shell);
  clock.move(0);
  await settle();
  assert.equal(shell.live.state.value, "ended");
  assert.equal(followed.loaded.value, null);
  followed.stop();
});

test("a load that fails keeps the page, says so, and is asked again after a pause", async () => {
  const recorded = fixtures("export-214", 4332);
  const { shell, clock, send, asked } = rig(recorded);
  const working = send.now;
  send.now = async () => {
    throw new TypeError("the connection was refused");
  };
  const followed = follow(shell);
  clock.move(0);
  await settle();
  assert.equal(followed.loaded.value, null);
  assert.match(followed.problem.value ?? "", /did not answer/);
  send.now = working;
  clock.move(RETRY_MS - 1);
  await settle();
  assert.equal(asked.length, 0, "nothing is asked again before the pause ends");
  clock.move(1);
  await settle();
  // The two lines above narrowed the refs to what they held then.
  const loaded = (): string | undefined => followed.loaded.value?.cursor;
  assert.equal(loaded(), "m1-7900bf7d40b021f6.4332");
  assert.equal((followed.problem as { value: string | null }).value, null);
  followed.stop();
  shell.live.stop();
});

test("an inbox that was not read leaves the page standing, and is asked again after the pause", async () => {
  const { shell, clock, send, asked } = rig(fixtures("export-214", 4332));
  const working = send.now;
  send.now = (target, init) => (target.startsWith("/v1/inbox") ? Promise.reject(new TypeError("the connection broke")) : working(target, init));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const read = (): string | undefined => followed.loaded.value?.inbox.read;
  assert.equal(read(), "failed");
  assert.equal(followed.problem.value, null, "the rest of the tab was loaded");
  assert.equal(pageNow(followed, shell)?.inboxUnread, true);
  send.now = working;
  asked.length = 0;
  clock.move(RETRY_MS - 1);
  await settle();
  assert.ok(!asked.some((target) => target.startsWith("/v1/inbox")), "not before the pause ends");
  clock.move(1);
  await settle();
  assert.equal(read(), "whole");
  assert.equal(pageNow(followed, shell)?.inboxUnread, false);
  followed.stop();
  shell.live.stop();
});

test("what a failed load marked is asked again though the inbox fails after it", async () => {
  const { shell, clock, send, asked } = rig(fixtures("export-214", 4332));
  const working = send.now;
  let mark: (stale: Mark) => void = () => {};
  const subscribe = shell.live.subscribe.bind(shell.live);
  shell.live.subscribe = (told) => {
    mark = told;
    return subscribe(told);
  };
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const run = followed.loaded.value!.live.items[0]!.run.id;
  clock.move(RELOAD_GAP_MS);
  send.now = () => Promise.reject(new TypeError("the connection broke"));
  mark({ all: false, lists: true, runs: new Set([run]) });
  clock.move(0);
  await settle();
  send.now = (target, init) => (target.startsWith("/v1/inbox") ? Promise.reject(new TypeError("the connection broke")) : working(target, init));
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.equal(followed.loaded.value?.inbox.read, "failed");
  send.now = working;
  asked.length = 0;
  clock.move(RETRY_MS);
  await settle();
  assert.ok(asked.some((target) => target.startsWith(`/v1/runs/${run}`)), "the tree of the first load that failed");
  assert.ok(asked.some((target) => target.startsWith("/v1/inbox")));
  followed.stop();
  shell.live.stop();
});

test("an ended run that the person opens has its tree asked", async () => {
  const { shell, clock, asked } = rig(fixtures("nightly-import", 127));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const run = followed.loaded.value?.ended.items[0]?.run.id;
  assert.ok(run !== undefined && followed.loaded.value?.trees.size === 0);
  followed.open(run);
  clock.move(1_000);
  await settle();
  assert.equal(asked.at(-1), `/v1/runs/${run}/tree`);
  assert.ok(followed.loaded.value?.trees.has(run));
  followed.stop();
  shell.live.stop();
});

test("a daemon of an earlier revision that takes the place of the one that the page was opened over is asked for the whole lists", async () => {
  const recorded = fixtures("export-214", 4332);
  const { shell, clock, send, asked } = rig(ofRevision(recorded, EMPTY_FROM));
  let mark: (stale: Mark) => void = () => {};
  const subscribe = shell.live.subscribe.bind(shell.live);
  shell.live.subscribe = (told) => {
    mark = told;
    return subscribe(told);
  };
  const followed = follow(shell);
  clock.move(0);
  await settle();
  const lists = (): string[] => asked.filter((target) => target.startsWith("/v1/runs?"));
  assert.ok(lists().length === 2 && lists().every((target) => target.includes("empty=false")), asked.join("\n"));
  asked.length = 0;
  // An earlier build answers from here on, which refuses the parameter. The shell asks the
  // installation once, when the door opens, and still holds the answer of the later one.
  send.now = replay(ofRevision(recorded, EMPTY_FROM - 1), false, asked);
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.ok(lists().length === 2 && !lists().some((target) => target.includes("empty=")), asked.join("\n"));
  assert.equal(followed.problem.value, null);
  followed.stop();
  shell.live.stop();
});

test("a tab that stops asks nothing more and moves no time", async () => {
  const { shell, clock, asked } = rig(fixtures("export-214", 4332));
  const followed = follow(shell);
  clock.move(0);
  await settle();
  followed.stop();
  shell.live.stop();
  const now = followed.now.value;
  const count = asked.length;
  shell.chosen.value = ["another-project"];
  clock.move(24 * 60 * MINUTE);
  await settle();
  assert.equal(followed.now.value, now);
  assert.equal(asked.length, count);
  assert.equal(clock.waiting, 0, "no timer is left");
});
