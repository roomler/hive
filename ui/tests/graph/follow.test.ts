// How the graph follows its run, and the list of runs, on a clock that the test moves by hand and
// on answers made in the test (`./answers.ts`): it loads at once, starts the stream after its
// cursor, asks the tree again at each whole minute of the daemon's time while the run is live and
// never once it ended, asks what a mark makes stale, and keeps what it drew when a load fails.

import assert from "node:assert/strict";
import { test } from "node:test";

import { computed, ref } from "vue";

import { EMPTY_FROM } from "../../src/api/empty.ts";
import type { Cursor, Installation, ProjectId, ProjectView } from "../../src/api/generated.ts";
import type { Shell } from "../../src/shell/context.ts";
import type { Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { type LiveHub, RETRY_MS } from "../../src/shell/live/store.ts";
import { failedWords, follow, followRuns, nextAsk } from "../../src/tabs/graph/follow.ts";
import { runCardOf } from "../../src/tabs/graph/model/card.ts";
import { Refused } from "../../src/api/client.ts";
import type { Problem } from "../../src/api/generated.ts";
import { HandClock } from "../kit/clock.ts";
import { mount } from "../kit/mount.ts";
import { answering, made, type Made } from "./answers.ts";

/** Lets every promise that waits on an answer settle, without waiting for any time. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
}

interface Rig {
  shell: Shell;
  clock: HandClock;
  asked: string[];
  streams: { after: Cursor; projects: ProjectId[] | null }[];
  stopped: boolean[];
  /** Sends a mark to the listeners of the stream, as an event would. */
  mark(mark: Mark): void;
  answers: ReturnType<typeof answering>;
}

/** A shell of the test's own over the made answers, with a stream that the test drives. */
function rig(options: Made = {}): Rig {
  const clock = new HandClock();
  const answers = answering(made(options));
  const listeners = new Set<(mark: Mark) => void>();
  const streams: Rig["streams"] = [];
  const stopped: boolean[] = [];
  const live = {
    subscribe(listener: (mark: Mark) => void) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    start(after: Cursor, projects: ProjectId[] | null) {
      streams.push({ after, projects });
    },
    stop(ended = false) {
      stopped.push(ended);
    },
  } as unknown as LiveHub;
  const shell: Shell = {
    api: answers.api,
    live,
    clock,
    installation: ref({ zone: "UTC" } as Installation),
    projects: ref<ProjectView[]>([]),
    chosen: ref<ProjectId[] | null>(null),
    within: computed(() => []),
    goWithin: () => {},
  };
  return {
    shell,
    clock,
    asked: answers.asked,
    streams,
    stopped,
    mark: (mark) => listeners.forEach((listener) => listener(mark)),
    answers,
  };
}

const runMark = (run: string): Mark => ({ all: false, lists: false, runs: new Set([run]) });
const TREE = "/v1/runs/r1/tree";
const FINDINGS = "/v1/findings?run=r1&limit=1000";

test("the next ask of a live run is the next whole minute of the daemon's time", () => {
  assert.equal(nextAsk({ at: "2026-03-02T10:00:30Z", taken: 100 }), 30_100);
  assert.equal(nextAsk({ at: "2026-03-02T10:01:00Z", taken: 0 }), 60_000, "a whole minute asks at the next one");
  assert.equal(nextAsk({ at: "2026-03-02T10:00:59.999Z", taken: 5 }), 6);
});

test("the first load asks the tree, the nodes, the accounts and the findings, and the stream starts after its oldest answer", async () => {
  const { shell, clock, asked, streams } = rig();
  shell.chosen.value = ["p1"];
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  assert.deepEqual(asked, [TREE, "/v1/nodes?project=p1", "/v1/accounts?project=p1", FINDINGS]);
  assert.deepEqual(streams, [{ after: "c1", projects: ["p1"] }]);
  assert.equal(followed.loaded.value?.cursor, "c1");
  followed.stop();
});

test("a live run is asked again at the next whole minute of the daemon's time", async () => {
  const { shell, clock, asked } = rig();
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  asked.length = 0;
  clock.move(29_999);
  await settle();
  assert.deepEqual(asked, [], "no ask before the minute");
  clock.move(1);
  await settle();
  assert.deepEqual(asked, [TREE, "/v1/nodes", "/v1/accounts", FINDINGS]);
  followed.stop();
});

test("an ended run is asked again only on a mark", async () => {
  const { shell, clock, asked, mark } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  asked.length = 0;
  clock.move(10 * 60_000);
  await settle();
  assert.deepEqual(asked, []);
  assert.equal(clock.waiting, 0, "no timer waits for an ended run");
  mark(runMark("r1"));
  clock.move(0);
  await settle();
  assert.deepEqual(asked, [TREE, "/v1/nodes", "/v1/accounts", FINDINGS]);
  followed.stop();
});

test("a mark of the lists or of another run asks nothing of the run", async () => {
  const { shell, clock, asked, mark } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  asked.length = 0;
  mark({ all: false, lists: true, runs: new Set(["r2"]) });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, []);
  followed.stop();
});

test("opening a card loads its uses and its events, and nothing else", async () => {
  const { shell, clock, asked } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  asked.length = 0;
  followed.open("a2");
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/agents/a2/uses", "/v1/events?agent=a2&kind=session.compacted,skill.loaded&limit=1000", "/v1/events?agent=a2&kind=session.started,session.given&limit=1000"]);
  assert.equal(followed.loaded.value?.inside?.agent, "a2");
  followed.open(null);
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.equal(followed.loaded.value?.inside, null);
  followed.stop();
});

test("a load that fails keeps what it drew, says the time of its figures, and asks again", async () => {
  const { shell, clock, asked, answers } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  const first = followed.loaded.value;
  const working = answers.send.now;
  answers.send.now = async () => {
    throw new Error("no network");
  };
  followed.open("a1");
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.equal(followed.loaded.value, first, "the drawing stays");
  assert.equal(followed.problem.value, "The daemon did not answer. It shows the figures of 10:00, and asks again.");
  answers.send.now = working;
  asked.length = 0;
  clock.move(RETRY_MS);
  await settle();
  assert.equal(followed.problem.value, null);
  assert.equal(followed.loaded.value?.inside?.agent, "a1");
  followed.stop();
});

test("a refused credential ends the stream", async () => {
  const { shell, clock, stopped, answers } = rig();
  answers.send.now = async () => new Response(JSON.stringify({ error: "token_refused", message: "refused" }), { status: 401 });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  assert.deepEqual(stopped, [true]);
  assert.equal(followed.problem.value, null);
  followed.stop();
});

test("a change of the chosen projects asks everything, and the stream follows the new choice", async () => {
  const { shell, clock, asked, streams } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  asked.length = 0;
  shell.chosen.value = ["p1"];
  await settle();
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, [TREE, "/v1/nodes?project=p1", "/v1/accounts?project=p1", FINDINGS]);
  assert.deepEqual(streams.at(-1)?.projects, ["p1"]);
  followed.stop();
});

test("a stopped graph leaves no timer and asks nothing more", async () => {
  const { shell, clock, asked, mark } = rig();
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  followed.stop();
  asked.length = 0;
  mark(runMark("r1"));
  clock.move(5 * 60_000);
  await settle();
  assert.deepEqual(asked, []);
  assert.equal(clock.waiting, 0);
});

test("the list of runs is asked again on a mark of the lists, and more asks the next page with it", async () => {
  const { shell, clock, asked, mark } = rig();
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=50&empty=false"]);
  asked.length = 0;
  mark(runMark("r2"));
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, [], "a mark of a run alone is no mark of the lists");
  runs.more();
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, [], "more asks nothing where the API says no more");
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=50&empty=false"]);
  runs.stop();
});

test("more ended runs ask the pages shown as one, and a mark asks them all again", async () => {
  const { shell, clock, asked, mark } = rig({ next: "t2" });
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  asked.length = 0;
  runs.more();
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=100&empty=false"]);
  asked.length = 0;
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=100&empty=false"]);
  runs.stop();
});

test("the empty runs are asked too once the person wants them, and stay on a mark of the lists", async () => {
  const { shell, clock, asked, mark } = rig();
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  asked.length = 0;
  assert.equal(runs.emptyToo.value, false);
  runs.whole();
  assert.equal(runs.emptyToo.value, false, "the list that is shown has none of them yet");
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/runs?ended=false", "/v1/runs?ended=true&limit=50"]);
  assert.equal(runs.emptyToo.value, true);
  asked.length = 0;
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/runs?ended=false", "/v1/runs?ended=true&limit=50"]);
  runs.stop();
});

test("what a failed load says names the time of the figures it keeps", () => {
  assert.equal(failedWords(new Error("x"), null, "UTC"), "The daemon did not answer. The tab asks again.");
  assert.equal(failedWords(new Error("x"), "2026-03-02T10:00:30Z", "UTC"), "The daemon did not answer. It shows the figures of 10:00, and asks again.");
});

test("a load that fails after the stop sets no problem and no timer", async () => {
  const { shell, clock, answers } = rig();
  let fail: (error: Error) => void = () => {};
  answers.send.now = () => new Promise<Response>((_, reject) => (fail = reject));
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  followed.stop();
  fail(new Error("no network"));
  await settle();
  assert.equal(followed.problem.value, null);
  assert.equal(clock.waiting, 0);
});

test("a retry asks what every load that failed before it asked, joined", async () => {
  const { shell, clock, asked, answers, mark } = rig({ ended: "2026-03-02T09:30:00Z" });
  const followed = follow(shell, "r1", null, []);
  clock.move(0);
  await settle();
  const working = answers.send.now;
  answers.send.now = async () => {
    throw new Error("no network");
  };
  // A mark of the run fails, then the opening of a card fails before the retry.
  mark(runMark("r1"));
  clock.move(RELOAD_GAP_MS);
  await settle();
  followed.open("a1");
  clock.move(RELOAD_GAP_MS);
  await settle();
  answers.send.now = working;
  asked.length = 0;
  clock.move(RETRY_MS);
  await settle();
  assert.deepEqual(asked.slice(0, 3), [TREE, "/v1/nodes", "/v1/accounts"], "the mark of the run is kept");
  assert.equal(followed.loaded.value?.inside?.agent, "a1");
  followed.stop();
});

test("a refusal whose message ends in a full stop is said with one", () => {
  const refused = new Refused(404, { error: "not_found", message: "No such run." } as Problem);
  assert.equal(failedWords(refused, null, "UTC"), "The daemon refused a request of this tab: No such run.");
});

test("the run and the list of runs say their times in the zone of the installation", async () => {
  const quiet = { since: "2026-03-02T09:30:00Z", closes: "2026-03-02T10:30:00Z" };
  const { shell, clock } = rig({ quiet });
  shell.installation.value = { ...shell.installation.value, zone: "Europe/Berlin" };
  const followed = follow(shell, "r1", null, []);
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  assert.equal(followed.zone.value, "Europe/Berlin");
  assert.equal(runs.zone.value, "Europe/Berlin");
  const card = runCardOf(followed.loaded.value!.tree.item.run, followed.zone.value);
  assert.equal(card.state, "quiet since 10:30, closes 11:30");
  shell.installation.value = { ...shell.installation.value, zone: "Nowhere/Known" };
  assert.equal(followed.zone.value, "UTC", "a zone that the browser does not know is read in UTC, as the Cockpit reads it");
  followed.stop();
  runs.stop();
});

test("the empty runs that the person asked for stay with more ended runs and with other projects, and a list made anew asks for them", async () => {
  const { shell, clock, asked } = rig({ next: "t2" });
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  runs.whole();
  clock.move(RELOAD_GAP_MS);
  await settle();
  asked.length = 0;
  runs.more();
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/runs?ended=false", "/v1/runs?ended=true&limit=100"]);
  asked.length = 0;
  shell.chosen.value = ["p1"];
  await settle();
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.ok(asked.length > 0 && asked.every((target) => !target.includes("empty=")), asked.join("\n"));
  runs.stop();
  asked.length = 0;
  const anew = followRuns(shell, true);
  clock.move(0);
  await settle();
  assert.ok(asked.length > 0 && asked.every((target) => !target.includes("empty=")), asked.join("\n"));
  anew.stop();
});

test("a daemon of an earlier revision that takes the place of the one that the page was opened over is asked for the whole lists", async () => {
  const options: Made = { revision: EMPTY_FROM };
  const { shell, clock, asked, mark } = rig(options);
  const runs = followRuns(shell);
  clock.move(0);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false&empty=false", "/v1/runs?ended=true&limit=50&empty=false"]);
  asked.length = 0;
  options.revision = EMPTY_FROM - 1;
  mark({ all: false, lists: true, runs: new Set() });
  clock.move(RELOAD_GAP_MS);
  await settle();
  assert.deepEqual(asked, ["/v1/installation", "/v1/runs?ended=false", "/v1/runs?ended=true&limit=50"]);
  assert.equal(runs.emptyToo.value, false, "the person asked for none of them");
  runs.stop();
});

test("the button of the list shows the empty runs too, and they are still shown on the way back from a run", async () => {
  const { shell, clock, asked } = rig({ leftOut: 140 });
  const within = ref<readonly string[]>([]);
  shell.within = computed(() => within.value);
  const mounted = await mount("/src/tabs/graph/Graph.vue", {}, shell);
  try {
    clock.move(0);
    await settle();
    assert.ok(mounted.buttons().includes("Show them too"), mounted.buttons().join(", "));
    asked.length = 0;
    await mounted.click("Show them too");
    clock.move(RELOAD_GAP_MS);
    await settle();
    assert.deepEqual(asked, ["/v1/runs?ended=false", "/v1/runs?ended=true&limit=50"]);
    assert.ok(!mounted.buttons().includes("Show them too"), "nothing is left out");
    within.value = ["01b8fbd1-2d00-77cb-84a1-33c2d0f653fc"];
    await settle();
    asked.length = 0;
    within.value = [];
    await settle();
    clock.move(RELOAD_GAP_MS);
    await settle();
    assert.deepEqual(asked.filter((target) => target.startsWith("/v1/runs?")), ["/v1/runs?ended=false", "/v1/runs?ended=true&limit=50"]);
  } finally {
    await mounted.close();
  }
});
