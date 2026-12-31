// The load of the Cockpit against the answers that the mock gave for the sample runs
// (`fixtures/`, made by `tests/kit/record.ts`): which routes it asks, in which order, with which
// narrowing, what a mark makes it ask again, and where its cursor and its time come from.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Api, type Send } from "../../src/api/client.ts";
import { EMPTY_FROM } from "../../src/api/empty.ts";
import type { RunTreeOne } from "../../src/api/generated.ts";
import { all, none } from "../../src/shell/live/marks.ts";
import { daysBefore, endedOn, endedToday, load, type Loaded } from "../../src/tabs/cockpit/load.ts";
import { chosen, fixtures, ofRevision, replay } from "../kit/record.ts";

const ZONE = "UTC";
const credential = { token: () => "a-credential-of-the-test" };

function api(send: Send): Api {
  return new Api(send, credential);
}

function counter(): () => number {
  let reading = 1_000;
  return () => (reading += 10);
}

test("a whole load asks the routes of the terminal cockpit, in its order", async () => {
  const asked: string[] = [];
  await load(api(replay(fixtures("export-214", 4332), false, asked)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.deepEqual(asked, [
    "/v1/installation",
    "/v1/nodes",
    "/v1/projects",
    "/v1/sessions?needs_you=true",
    "/v1/inbox",
    "/v1/runs?ended=false&empty=false",
    "/v1/runs?ended=true&ended_since=2030-01-04T00%3A00%3A00.000Z&limit=50&empty=false",
    "/v1/runs/01b8ee4e-5040-7ead-a39c-b96328600a86/tree",
    "/v1/accounts",
    "/v1/cost?by=day&from=2029-12-29&to=2030-01-04",
    "/v1/cost?by=project,day&from=2029-12-29&to=2030-01-04",
    "/v1/cost?by=tier,day&from=2029-12-29&to=2030-01-04",
    "/v1/cost?by=role,day&from=2029-12-29&to=2030-01-04",
  ]);
});

test("a narrowed load names the chosen projects on every route but the installation, the project tree and a run's tree", async () => {
  const asked: string[] = [];
  const projects = chosen("export-214", 4332);
  const loaded = await load(
    api(replay(fixtures("export-214", 4332), true, asked)),
    { chosen: projects, zone: ZONE, inbox: true, opened: new Set() },
    all(),
    null,
    counter(),
  );
  const narrowing = `project=${projects.join(",")}`;
  for (const target of asked) {
    const whole = target === "/v1/installation" || target === "/v1/projects" || target.endsWith("/tree");
    assert.equal(target.includes(narrowing), !whole, target);
  }
  assert.deepEqual(loaded.narrowed, projects);
  assert.ok(loaded.accounts.items.every((account) => account.narrowed_today != null), "every account marks the share of the chosen projects");
});

test("the cursor and the time of a load are those of its first answer, read on the clock of the page", async () => {
  const recorded = fixtures("ep-7", 6386);
  const nodes = recorded.find((one) => !one.narrowed && one.asked === "/v1/nodes")?.answer as { cursor: string; at: string };
  const loaded = await load(api(replay(recorded, false)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.equal(loaded.cursor, nodes.cursor);
  assert.equal(loaded.at, nodes.at);
  assert.equal(loaded.taken, 1_010, "the clock is read once the first answer came, and not again");
  assert.equal(loaded.today, "2030-01-07");
  assert.equal(loaded.weekStart, "2030-01-01");
});

/** Answers as `send` gives them, each with a cursor of its own, `c.1` and on, in the order asked. */
function numbered(send: Send): Send {
  let count = 0;
  return async (target, init) => {
    const answer = await send(target, init);
    const body = (await answer.json()) as Record<string, unknown>;
    count += 1;
    if (typeof body.cursor === "string") body.cursor = `c.${count}`;
    return new Response(JSON.stringify(body), { status: answer.status, headers: { "Content-Type": "application/json" } });
  };
}

test("the cursor of a load is that of the oldest answer that it holds, kept or asked (B16, D17)", async () => {
  const run = "01b8ee4e-5040-7ead-a39c-b96328600a86";
  const asking = { chosen: null, zone: ZONE, inbox: true, opened: new Set<string>() };
  const asked: string[] = [];
  const send = numbered(replay(fixtures("export-214", 4332), false, asked));
  const first = await load(api(send), asking, all(), null, counter());
  assert.equal(asked.indexOf(`/v1/runs/${run}/tree`), 7);
  assert.equal(first.cursor, "c.2", "a whole load stands on the first answer that has a cursor");
  assert.deepEqual(first.held, [
    { run: null, cursor: "c.2" },
    { run, cursor: "c.8" },
  ]);
  const lists = await load(api(send), asking, { all: false, lists: true, runs: new Set() }, first, counter());
  assert.equal(lists.cursor, "c.8", "fresh lists, and the tree of the load before, which is older");
  const tree = await load(api(send), asking, { all: false, lists: false, runs: new Set([run]) }, lists, counter());
  assert.equal(tree.cursor, "c.15", "a fresh tree, and the lists of the load before, which are older");
  assert.deepEqual(tree.held, [
    { run: null, cursor: "c.15" },
    { run, cursor: "c.26" },
  ]);
  const none = await load(api(send), asking, { all: false, lists: false, runs: new Set() }, tree, counter());
  assert.equal(none.cursor, "c.15");
  const again = await load(api(send), asking, all(), none, counter());
  assert.equal(again.cursor, "c.28", "a load of everything holds nothing of the load before");
});

async function whole(log: string, after: number, opened: Set<string> = new Set()): Promise<Loaded> {
  return load(api(replay(fixtures(log, after), false)), { chosen: null, zone: ZONE, inbox: true, opened }, all(), null, counter());
}

test("a mark of the lists asks every list again, and keeps the trees that no event touched", async () => {
  const before = await whole("export-214", 4332);
  const asked: string[] = [];
  const after = await load(
    api(replay(fixtures("export-214", 4332), false, asked)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set() },
    { all: false, lists: true, runs: new Set() },
    before,
    counter(),
  );
  assert.ok(!asked.some((target) => target.endsWith("/tree")), "no tree is asked again");
  assert.equal(asked.length, 12);
  assert.equal(after.trees.get("01b8ee4e-5040-7ead-a39c-b96328600a86"), before.trees.get("01b8ee4e-5040-7ead-a39c-b96328600a86"));
});

test("what the sanitizer cannot do is asked with the lists, and kept by a load of a tree alone", async () => {
  const closed = { closed: { since: "2030-01-04T22:02:00.000Z", why: "the key is out of reach" } };
  let state: unknown;
  const recorded = replay(fixtures("export-214", 4332), false);
  const send: Send = async (target, init) => {
    const answer = await recorded(target, init);
    if (target !== "/v1/installation") return answer;
    const body = (await answer.json()) as Record<string, unknown>;
    return new Response(JSON.stringify({ ...body, sanitizer: state }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  const asking = { chosen: null, zone: ZONE, inbox: true, opened: new Set<string>() };
  const lists = { all: false, lists: true, runs: new Set<string>() };
  const open = await load(api(send), asking, all(), null, counter());
  assert.equal(open.sanitizer, null);
  state = closed;
  const tree = await load(api(send), asking, { all: false, lists: false, runs: new Set(open.trees.keys()) }, open, counter());
  assert.equal(tree.sanitizer, null);
  const shut = await load(api(send), asking, lists, tree, counter());
  assert.deepEqual(shut.sanitizer, closed);
  state = undefined;
  assert.equal((await load(api(send), asking, lists, shut, counter())).sanitizer, null);
});

test("how many events of the log are not known is asked with the lists, and a page that stays open says it no more once each is known", async () => {
  let unknown: number | undefined;
  const recorded = replay(fixtures("export-214", 4332), false);
  const send: Send = async (target, init) => {
    const answer = await recorded(target, init);
    if (target !== "/v1/installation") return answer;
    const body = (await answer.json()) as Record<string, unknown>;
    return new Response(JSON.stringify({ ...body, unknown_events: unknown }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  const asking = { chosen: null, zone: ZONE, inbox: true, opened: new Set<string>() };
  const lists = { all: false, lists: true, runs: new Set<string>() };
  let page = await load(api(send), asking, all(), null, counter());
  assert.equal(page.unknownEvents, 0);
  unknown = 3;
  page = await load(api(send), asking, { all: false, lists: false, runs: new Set(page.trees.keys()) }, page, counter());
  assert.equal(page.unknownEvents, 0, "a load of a tree alone keeps what was said");
  page = await load(api(send), asking, lists, page, counter());
  assert.equal(page.unknownEvents, 3);
  unknown = undefined;
  page = await load(api(send), asking, lists, page, counter());
  assert.equal(page.unknownEvents, 0);
});

test("a mark of one run asks its tree alone, and the load stands on that answer", async () => {
  const before = await whole("export-214", 4332);
  const run = "01b8ee4e-5040-7ead-a39c-b96328600a86";
  const asked: string[] = [];
  const after = await load(
    api(replay(fixtures("export-214", 4332), false, asked)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set() },
    { all: false, lists: false, runs: new Set([run, "a-run-that-is-not-on-the-page"]) },
    before,
    () => 5_000,
  );
  assert.deepEqual(asked, [`/v1/runs/${run}/tree`]);
  assert.equal(after.live, before.live, "the lists are kept");
  assert.equal(after.taken, 5_000);
});

test("a load that asks nothing keeps the cursor and the time of the load before", async () => {
  const before = await whole("export-214", 4332);
  const after = await load(api(replay([], false)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, none(), before, () => 9_000);
  assert.equal(after.cursor, before.cursor);
  assert.equal(after.taken, before.taken);
});

test("the tree of a run that ended today is asked once the person opened it, and not before", async () => {
  const closed = await whole("nightly-import", 127);
  const run = closed.ended.items[0]?.run.id;
  assert.ok(run !== undefined && closed.live.items.length === 0, "the run of nightly-import ended at its last checkpoint");
  assert.equal(closed.trees.size, 0);
  const asked: string[] = [];
  const opened = await load(
    api(replay(fixtures("nightly-import", 127), false, asked)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set([run]) },
    { all: false, lists: false, runs: new Set([run]) },
    closed,
    counter(),
  );
  assert.deepEqual(asked, [`/v1/runs/${run}/tree`]);
  assert.equal((opened.trees.get(run) as RunTreeOne).item.run.run.id, run);
  const again = await load(
    api(replay(fixtures("nightly-import", 127), false)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set([run]) },
    all(),
    opened,
    counter(),
  );
  assert.ok(again.trees.has(run), "a whole load asks the tree of an opened run again");
});

test("the tree of a run that left the page is dropped", async () => {
  const before = await whole("export-214", 4332);
  const gone = { ...before, live: { ...before.live, items: [] } };
  const asked: string[] = [];
  const after = await load(
    api(replay(fixtures("export-214", 4332), false, asked)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set() },
    none(),
    gone,
    counter(),
  );
  assert.deepEqual(asked, []);
  assert.equal(after.trees.size, 0);
});

test("the tree of a run that ended while the page showed it, and that the person did not open, is dropped", async () => {
  const before = await whole("nightly-import", 69);
  const [run] = [...before.trees.keys()];
  assert.ok(run !== undefined && before.live.items.some((view) => view.run.id === run), "the run is live at 69, with its tree");
  const asked: string[] = [];
  const after = await load(
    api(replay(fixtures("nightly-import", 127), false, asked)),
    { chosen: null, zone: ZONE, inbox: true, opened: new Set() },
    { all: false, lists: true, runs: new Set([run]) },
    before,
    counter(),
  );
  assert.ok(endedOn(after.ended, after.today, ZONE).some((view) => view.run.id === run), "the run ended today at 127");
  assert.ok(!asked.some((target) => target.endsWith("/tree")), "the tree of an ended run that nobody opened is not asked");
  assert.equal(after.trees.has(run), false, "and the tree from before it ended is not kept");
});

test("a run that ended between the two lists of one load is a live run of it, whose tree is asked once", async () => {
  const recorded = fixtures("export-214", 4332);
  const whole = replay(recorded, false);
  const asked: string[] = [];
  let live: { run: Record<string, unknown> } | null = null;
  const send: Send = async (target, init) => {
    asked.push(target);
    const answer = (await (await whole(target, init)).json()) as { items: { run: Record<string, unknown> }[] };
    if (target === "/v1/runs?ended=false&empty=false") live = answer.items[0] ?? null;
    if (target.startsWith("/v1/runs?ended=true&") && live !== null) {
      answer.items = [{ ...live, run: { ...live.run, end: { at: "2030-01-04T22:13:59.000Z", outcome: "met" } } }, ...answer.items];
    }
    return new Response(JSON.stringify(answer), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  const run = "01b8ee4e-5040-7ead-a39c-b96328600a86";
  const loaded = await load(api(send), { chosen: null, zone: ZONE, inbox: true, opened: new Set([run]) }, all(), null, counter());
  assert.deepEqual(endedToday(loaded, ZONE), [], "the run stands as the live list gave it");
  assert.equal(asked.filter((target) => target.endsWith("/tree")).length, 1, asked.join("\n"));
});

test("today is the day of the first answer in the zone of the installation, the runs that ended today are asked since its start there, and Spend asks the seven days to it", async () => {
  const recorded = fixtures("export-214", 4332);
  const asked: string[] = [];
  const byPath: Send = async (target, init) => {
    asked.push(target);
    const path = target.split("?")[0];
    const sameCost = recorded.find((one) => !one.narrowed && one.asked.startsWith(`${path}?by=${new URLSearchParams(target.split("?")[1]).get("by")}&`));
    const sameEnded = target.startsWith("/v1/runs?ended=true&") ? recorded.find((one) => !one.narrowed && one.asked.startsWith("/v1/runs?ended=true&")) : undefined;
    const same = sameCost ?? sameEnded;
    return replay(same === undefined ? recorded : [{ ...same, asked: target }], false)(target, init);
  };
  // 22:14 in UTC is 11:14 of the next day at fourteen hours ahead, a day that started at 10:00 UTC.
  const loaded = await load(api(byPath), { chosen: null, zone: "Pacific/Kiritimati", inbox: true, opened: new Set() }, all(), null, counter());
  assert.equal(loaded.today, "2030-01-05");
  assert.ok(asked.includes("/v1/runs?ended=true&ended_since=2030-01-04T10%3A00%3A00.000Z&limit=50&empty=false"), asked.join("\n"));
  assert.ok(asked.includes("/v1/cost?by=day&from=2029-12-30&to=2030-01-05"), asked.join("\n"));
});

test("a load that holds nothing asks, last, whether any run ever ended, and a load that holds anything asks nothing more (D49)", async () => {
  const ever = "/v1/runs?ended=true&limit=1";
  // Before its first event, ep-8-plan holds no run and no account.
  const asked: string[] = [];
  const empty = await load(api(replay(fixtures("ep-8-plan", 0), false, asked)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.equal(asked.at(-1), ever, asked.join("\n"));
  assert.equal(asked.filter((target) => target.startsWith("/v1/runs?ended=true")).length, 2, asked.join("\n"));
  assert.deepEqual(empty.everEnded?.items, []);
  // A mark of a run keeps it with the lists, and a mark of the lists asks it again.
  const runs: string[] = [];
  const kept = await load(api(replay(fixtures("ep-8-plan", 0), false, runs)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, none(), empty, counter());
  assert.deepEqual(runs, []);
  assert.equal(kept.everEnded, empty.everEnded);
  const lists: string[] = [];
  await load(api(replay(fixtures("ep-8-plan", 0), false, lists)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, { all: false, lists: true, runs: new Set() }, empty, counter());
  assert.equal(lists.at(-1), ever, lists.join("\n"));
  // A narrowing, a live run, a run that ended today, or an account: nothing more is asked.
  const narrowed: string[] = [];
  const projects = chosen("ep-8-plan", 0);
  const one = await load(api(replay(fixtures("ep-8-plan", 0), true, narrowed)), { chosen: projects, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.ok(!narrowed.some((target) => new URLSearchParams(target.split("?")[1]).get("limit") === "1"), narrowed.join("\n"));
  assert.equal(one.everEnded, null);
  for (const [log, after, holds] of [
    ["nightly-import", 69, "a live run"],
    ["nightly-import", 127, "a run that ended today"],
    ["export-214", 4332, "accounts"],
  ] as const) {
    const targets: string[] = [];
    const held = await load(api(replay(fixtures(log, after), false, targets)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
    assert.ok(!targets.includes(ever), `${log} after ${after} holds ${holds}`);
    assert.equal(held.everEnded, null, `${log} after ${after}`);
  }
  // An account known before any run: ep-8-plan before its first event, with the accounts of
  // export-214, which no recorded checkpoint holds without a run.
  const accounts = fixtures("export-214", 4332).find((one) => !one.narrowed && one.asked === "/v1/accounts")!.answer;
  const known = fixtures("ep-8-plan", 0).map((one) => (!one.narrowed && one.asked === "/v1/accounts" ? { ...one, answer: accounts } : one));
  const targets: string[] = [];
  const held = await load(api(replay(known, false, targets)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.ok(held.accounts.items.length > 0 && held.live.items.length === 0 && held.ended.items.length === 0);
  assert.ok(!targets.includes(ever), targets.join("\n"));
  assert.equal(held.everEnded, null);
  // An empty run that the list of the live runs left out ran all the same.
  const left = fixtures("ep-8-plan", 0).map((one) => (!one.narrowed && one.asked.startsWith("/v1/runs?ended=false") ? { ...one, answer: { ...(one.answer as object), left_out: 1 } } : one));
  const sifted: string[] = [];
  const only = await load(api(replay(left, false, sifted)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
  assert.ok(!sifted.includes(ever), sifted.join("\n"));
  assert.equal(only.everEnded, null);
});

test("a load asks the lists for no empty run by the revision that its own answer of the installation names, and for the whole lists before the parameter", async () => {
  for (const [revision, sifted] of [[EMPTY_FROM, true], [EMPTY_FROM - 1, false]] as const) {
    const asked: string[] = [];
    await load(api(replay(ofRevision(fixtures("export-214", 4332), revision), false, asked)), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, counter());
    const lists = asked.filter((target) => target.startsWith("/v1/runs?"));
    assert.deepEqual(lists.map((target) => target.includes("empty=false")), [sifted, sifted], asked.join("\n"));
  }
});

test("a day before another is counted by the calendar", () => {
  assert.equal(daysBefore("2030-01-04", 6), "2029-12-29");
  assert.equal(daysBefore("2028-03-01", 1), "2028-02-29");
  assert.equal(daysBefore("2030-01-04", 0), "2030-01-04");
});

test("a run that ended on another day of the zone is no run of today", async () => {
  const loaded = await whole("nightly-import", 127);
  const ended = loaded.ended.items[0]?.run.end;
  assert.ok(ended != null);
  assert.equal(endedOn(loaded.ended, "2030-01-08", ZONE).length, 1);
  assert.equal(endedOn(loaded.ended, "2030-01-07", ZONE).length, 0);
  // The run ended at 02:04 in UTC, which is the evening before in New York.
  assert.equal(endedOn(loaded.ended, "2030-01-07", "America/New_York").length, 1);
});
