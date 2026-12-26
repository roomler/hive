// The model of the five panels: each panel of the page against the answers that the mock gave for
// the sample runs (`fixtures/`), whose figures were compared with those answers by hand, and
// against views of the test's own making for what no golden log holds: a cost that is unknown
// (B10, D13), a window with and without a rate, a forecast and a fact (D16), a session with and
// without a cache (D19), the runs of a day that no golden log reaches (D48, D49), and the states of
// a run and the names of an account that no golden log holds, whose words the shell holds.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Api, type Send } from "../../src/api/client.ts";
import type { CostRow, LimitView, RunOutcome, RunTree, RunView, RunViewPage, SessionView } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { ENDED_MOST, load, type Loaded } from "../../src/tabs/cockpit/load.ts";
import { cacheOf, endedSaid, limitsOf, needsOf, pageOf, runsOf, type Seen, spendOf } from "../../src/tabs/cockpit/model/page.ts";
import { type AgentRow, MORE_ENDED, NO_RUN_TODAY } from "../../src/tabs/cockpit/model/rows.ts";
import { chosen, checkpoints, fixtures, replay, SAMPLES } from "../kit/record.ts";

const ZONE = "UTC";
const MINUTE = 60_000;

/** The load of a recorded checkpoint, with every run of the day opened or none. */
async function loaded(log: string, after: number, narrowed = false, opened = true): Promise<Loaded> {
  const recorded = fixtures(log, after);
  const ended = recorded.find((one) => one.narrowed === narrowed && one.asked.includes("ended=true"))?.answer as
    | { items: { run: { id: string } }[] }
    | undefined;
  const runs = new Set(opened ? (ended?.items ?? []).map((view) => view.run.id) : []);
  return load(
    new Api(replay(recorded, narrowed), { token: () => "a-credential-of-the-test" }),
    { chosen: narrowed ? chosen(log, after) : null, zone: ZONE, inbox: true, opened: runs },
    all(),
    null,
    () => 0,
  );
}

/** The place in `tree.sessions` of the session that the agent `name` is in now. A made id of the
 * kit moves when its logs are made again (#255), and the name of an agent does not. */
function sessionOf(tree: RunTree, name: string): number {
  const current = tree.agents.find((view) => view.agent.name === name)?.current ?? null;
  const at = tree.sessions.findIndex((session) => session.session.id === current);
  if (current === null || at === -1) throw new Error(`the tree holds no session of ${name}`);
  return at;
}

/** The time of the answers of a load, moved on by `minutes`. */
function at(load: Loaded, minutes = 0, projects = "projects: all"): Seen {
  return { now: Date.parse(load.at) + minutes * MINUTE, zone: ZONE, projects };
}

/** The cells of a card, in the order of the panel. */
function cells(row: AgentRow): (string | number | null)[] {
  return [row.number, `${row.branch}${row.name}`, row.harness, row.tier, row.account, row.node, row.generation, row.duration, row.cache, row.context, row.state, row.requests, row.cost];
}

test("export-214 at its last checkpoint: every panel shows the figures of the answers", async () => {
  const load = await loaded("export-214", 4332);
  const page = pageOf(load, at(load));
  assert.deepEqual(page.head, { node: "laptop", online: "1 node online", projects: "projects: all", time: "Fri 4 Jan  22:14" });
  assert.deepEqual(page.needs, [
    {
      id: "01b8eef3-1bc0-70d5-85e9-7d3ce5fec033",
      item: "01b8eef3-1bc0-70d5-85e9-7d3ce5fec033",
      state: "open",
      went: null,
      waits: true,
      session: "01b8eec3-8040-74d5-907d-13a4b93e5f9f",
      worker: null,
      number: 1,
      agent: "reviewer",
      run: "shop-backend/export-214",
      node: null,
      what: "question",
      since: "12m",
      cache: null,
      coldStart: null,
      notes: ["1 blocked"],
      said: {
        question: { words: "Which way shall the agent go?", cut: false },
        options: [
          { number: 1, recommended: false, text: { words: "Option 1", cut: false }, then: { words: "The agent takes option 1.", cut: false } },
          { number: 2, recommended: false, text: { words: "Option 2", cut: false }, then: { words: "The agent takes option 2.", cut: false } },
        ],
        answer: null,
      },
      unseen: [],
      elsewhere: false,
    },
  ]);
  const [run] = page.runs;
  assert.ok(run !== undefined && page.runs.length === 1 && page.live === 1);
  const { agents, ...row } = run;
  assert.deepEqual(row, {
    id: "01b8ee4e-5040-7ead-a39c-b96328600a86",
    name: "export-214",
    project: "shop-backend",
    duration: "3h12m",
    agentTime: "7h40m",
    cost: "$18.39",
    tasks: "4/6",
    state: "needs you",
    closesIn: null,
    tone: "needs",
  });
  assert.deepEqual(agents?.map(cells), [
    [1, "coordinator", "hive-fake", "deep", "a", "laptop", "g2", "3h12m", null, "ctx 41%", "running", "212 req", "$6.10"],
    [2, "|- developer-1", "hive-fake", "standard", "a", "laptop", "g1", "47m", null, "ctx 5%", "done", "96 req", "$3.19"],
    [3, "|- researcher", "in-session", "haiku-5.5", "", "laptop", "", "6m", null, null, "done", "11 req", "$0.35"],
    [4, "|- developer-2", "hive-fake", "standard", "b", "laptop", "g3", "2h31m", null, "ctx 5%", "running", "141 req", "$4.74"],
    [5, "`- reviewer", "hive-fake-two", "deep", "c", "laptop", "g1", "1h04m", null, "ctx 7%", "WAITING 12m", "58 req", "$4.00"],
  ]);
  assert.deepEqual(agents?.map((agent) => agent.level), [1, 2, 2, 2, 2]);
  assert.deepEqual(
    page.limits.map((account) => [account.order, account.name, account.today, account.chosen, account.windows]),
    [
      ["1", "a", "$12.33", null, []],
      ["2", "b", "$1.71", null, []],
      ["3", "c", "$4.00", null, []],
      [null, "6f415836", "$0.00", null, [{ label: "5h", used: 1_000_000, percent: "100%", level: "at", burn: "no rate", reset: "resets in 46m at 23:00", usedUp: "full" }]],
    ],
  );
  assert.deepEqual(page.spend, {
    total: { key: "all", today: "$18.39", week: "$18.39" },
    byProject: [{ key: "shop-backend", today: "$18.39", week: "$18.39" }],
    byTier: [
      { key: "deep", today: "$10.10", week: "$10.10" },
      { key: "standard", today: "$7.94", week: "$7.94" },
      { key: "no tier", today: "$0.35", week: "$0.35" },
    ],
    byRole: [{ key: "no role", today: "$18.39", week: "$18.39" }],
  });
  assert.deepEqual(page.cache, []);
  assert.deepEqual(page.today, { hit: "94%", coldStarts: "0", coldStartCost: "$0.00" });
  assert.equal(page.nothing, false);
});

test("export-214 narrowed to its project marks the share of that project beside each account, whose windows stay whole", async () => {
  const load = await loaded("export-214", 4332, true);
  const limits = limitsOf(load, at(load));
  assert.deepEqual(
    limits.map((account) => [account.name, account.today, account.chosen, account.windows.map((window) => window.percent)]),
    [
      ["a", "$12.33", "$12.33", []],
      ["b", "$1.71", "$1.71", []],
      ["c", "$4.00", "$4.00", []],
      ["6f415836", "$0.00", "$0.00", ["100%"]],
    ],
  );
});

test("a figure that runs to now moves on with the time shown, and one that ended does not", async () => {
  const load = await loaded("export-214", 4332);
  const page = pageOf(load, at(load, 50));
  assert.equal(page.head.time, "Fri 4 Jan  23:04");
  assert.deepEqual([page.needs[0]?.since, page.runs[0]?.duration], ["1h02m", "4h02m"]);
  // Three agents run, so the time of the agents grows by three times fifty minutes.
  assert.equal(page.runs[0]?.agentTime, "10h10m");
  assert.deepEqual(
    page.runs[0]?.agents?.map((agent) => [agent.name, agent.duration, agent.state]),
    [
      ["coordinator", "4h02m", "running"],
      ["developer-1", "47m", "done"],
      ["researcher", "6m", "done"],
      ["developer-2", "3h21m", "running"],
      ["reviewer", "1h54m", "WAITING 1h02m"],
    ],
  );
  assert.equal(pageOf(load, at(load, 0.99)).runs[0]?.duration, "3h12m", "a figure moves on whole minutes only");
});

test("nightly-import: a run that ended today shows its outcome, and its tree once it is opened", async () => {
  const opened = await loaded("nightly-import", 127);
  const [run] = runsOf(opened, at(opened));
  assert.deepEqual(
    run && [run.name, run.project, run.duration, run.agentTime, run.cost, run.tasks, run.state, run.tone],
    ["nightly-import", "books", "4m", "4m", "$0.60", "1/1", "met", "ended"],
  );
  assert.deepEqual(run?.agents?.map(cells), [[1, "importer", "hive-fake", "haiku-5.5", "", "laptop", "g1", "4m", null, "ctx 22%", "done", "31 req", "$0.60"]]);
  assert.equal(pageOf(opened, at(opened, 90)).runs[0]?.duration, "4m", "an ended run's time stands still");
  const closed = await loaded("nightly-import", 127, false, false);
  assert.equal(runsOf(closed, at(closed))[0]?.agents, null);
  assert.equal(pageOf(closed, at(closed)).live, 0);
});

test("a run that ended between the two lists of one load stands once, as the live list gave it", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const live = load.live.items[0]!;
  // The run ended a second before the answer of the ended runs, after the live list answered.
  const end = { at: "2030-01-04T22:13:59.000Z", outcome: "met" as const };
  load.ended.items = [{ ...live, run: { ...live.run, end } }, ...load.ended.items];
  const runs = runsOf(load, at(load));
  assert.deepEqual(
    runs.map((run) => [run.id, run.state]),
    [[live.run.id, "needs you"]],
  );
  assert.equal(new Set(runs.map((run) => run.id)).size, runs.length, "each run stands once, so the panel draws each key once");
});

test("a list that the API cut is said to hold more, the list of the runs that ended today among them", async () => {
  const whole = await loaded("nightly-import", 127);
  assert.deepEqual(pageOf(whole, at(whole)).more, { needs: false, live: false, ended: false, empty: 0 }, "a list read whole says nothing of more");
  const cut = structuredClone(whole);
  cut.needs.next = "page-2";
  cut.live.next = "page-2";
  cut.ended.next = "page-2";
  // The run of nightly-import ended at 02:04 of the day of the lists, 2030-01-08.
  assert.deepEqual(pageOf(cut, at(cut)).more, { needs: true, live: true, ended: true, empty: 0 });
  for (const list of ["needs", "live", "ended"] as const) {
    const one = structuredClone(whole);
    one[list].next = "page-2";
    assert.deepEqual(pageOf(one, at(one)).more, { needs: list === "needs", live: list === "live", ended: list === "ended", empty: 0 }, list);
  }
});

/** The answers of nightly-import after 127, whose run ended at 02:04 of 2030-01-08, but for the
 * list of the runs that ended, which a server of the test's own answers over `runs` as the
 * contract of `runs.list` says: those that ended at `ended_since` or after it where it is given,
 * by their start, newest first, a page of `limit`, and `next` where more stand after it. Where
 * `moved` names a later time, every answer is given at it, as the server answers then: its `at` is
 * that time, and the cost of the seven days to its day is the table recorded, so long as those
 * days hold 2030-01-08, the one day on which the log spent. */
function endedOver(runs: RunView[], asked: string[], moved: string | null = null): Api {
  const recorded = fixtures("nightly-import", 127);
  const page = recorded.find((one) => !one.narrowed && one.asked.startsWith("/v1/runs?ended=true&"))!.answer as RunViewPage;
  const rest = replay(recorded, false, asked);
  const send: Send = async (target, init) => {
    const [path, query = ""] = target.split("?");
    const params = new URLSearchParams(query);
    let answer: Record<string, unknown>;
    if (path === "/v1/runs" && params.get("ended") === "true") {
      asked.push(target);
      const since = params.get("ended_since");
      const limit = Number(params.get("limit") ?? "100");
      // A time of the API sorts as its text does.
      const items = runs
        .filter((view) => view.run.end != null && (since === null || view.run.end.at >= since))
        .sort((a, b) => (a.run.started_at === b.run.started_at ? (a.run.id < b.run.id ? 1 : -1) : a.run.started_at < b.run.started_at ? 1 : -1));
      answer = { ...page, items: items.slice(0, limit), next: items.length > limit ? "page-2" : null };
    } else if (moved !== null && path === "/v1/cost") {
      asked.push(target);
      const days = { from: params.get("from") ?? "", to: params.get("to") ?? "" };
      if (!(days.from <= "2030-01-08" && "2030-01-08" <= days.to)) throw new Error(`${target} leaves out the day on which the log spent`);
      answer = recorded.find((one) => !one.narrowed && one.asked.startsWith(`/v1/cost?by=${params.get("by")}&`))!.answer as Record<string, unknown>;
    } else {
      const given = await rest(target, init);
      if (moved === null || !given.ok) return given;
      answer = (await given.json()) as Record<string, unknown>;
    }
    if (moved !== null && typeof answer.at === "string") answer = { ...answer, at: moved };
    return new Response(JSON.stringify(answer), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  return new Api(send, { token: () => "a-credential-of-the-test" });
}

test("the runs that ended today are asked since the start of the day, so a run that started before it and ended in it is shown, whatever started after it (D48)", async () => {
  const nightly = (fixtures("nightly-import", 127).find((one) => !one.narrowed && one.asked.startsWith("/v1/runs?ended=true&"))!.answer as RunViewPage)
    .items[0]!;
  const run = (name: string, started: number, ended: number): RunView => ({
    ...nightly,
    run: { ...nightly.run, id: name, name, started_at: new Date(started).toISOString(), end: { at: new Date(ended).toISOString(), outcome: "met" } },
  });
  // A run that started two days before and ended at one in the morning of today, and fifty runs
  // that started after it and ended on the day before: a list by start, newest first, that is not
  // asked since the start of today holds the fifty on its first page, and the long run behind them.
  const long = run("long", Date.parse("2030-01-06T08:00:00.000Z"), Date.parse("2030-01-08T01:00:00.000Z"));
  const before = Array.from({ length: ENDED_MOST }, (_, n) => {
    const started = Date.parse("2030-01-07T12:00:00.000Z") + n * 10 * MINUTE;
    return run(`yesterday-${n + 1}`, started, started + 5 * MINUTE);
  });
  const asked: string[] = [];
  const whole = await load(endedOver([nightly, long, ...before], asked), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, () => 0);
  assert.ok(asked.includes("/v1/runs?ended=true&ended_since=2030-01-08T00%3A00%3A00.000Z&limit=50&empty=false"), asked.join("\n"));
  const page = pageOf(whole, at(whole));
  assert.deepEqual(
    page.runs.map((one) => [one.name, one.state]),
    [
      ["nightly-import", "met"],
      ["long", "met"],
    ],
  );
  assert.equal(page.more.ended, false);
  assert.deepEqual(endedSaid(page.runs.length, page.more.ended), { empty: null, foot: null }, "read whole, the list leaves no run of today out");
  // Fifty-one runs that ended today: the page shows the fifty of the first page, and its foot says
  // that more ended today than are shown.
  const today = Array.from({ length: ENDED_MOST + 1 }, (_, n) => {
    const started = Date.parse("2030-01-08T00:00:00.000Z") + n * MINUTE;
    return run(`today-${n + 1}`, started, started + MINUTE);
  });
  const cut = await load(endedOver(today, []), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, () => 0);
  const cutPage = pageOf(cut, at(cut));
  assert.equal(cutPage.runs.length, ENDED_MOST);
  assert.equal(cutPage.more.ended, true);
  assert.deepEqual(endedSaid(cutPage.runs.length, cutPage.more.ended), { empty: null, foot: MORE_ENDED });
});

test("that nothing has run rests on whether any run ever ended, and not on the runs of today: the day after nightly-import shows the panels (D49)", async () => {
  const nightly = (fixtures("nightly-import", 127).find((one) => !one.narrowed && one.asked.startsWith("/v1/runs?ended=true&"))!.answer as RunViewPage)
    .items[0]!;
  // The answers of nightly-import after 127 at 09:00 of the next day: no run is live, none ended
  // that day, no account is known, and the run of the log ended at 02:04 of the day before.
  const asked: string[] = [];
  const nextDay = await load(endedOver([nightly], asked, "2030-01-09T09:00:00.000Z"), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, () => 0);
  const page = pageOf(nextDay, at(nextDay));
  assert.equal(page.nothing, false, "a run ended on the day before, so the page shows its panels and no sentence in their place");
  assert.deepEqual(page.runs, []);
  assert.deepEqual(endedSaid(page.runs.length, page.more.ended), { empty: NO_RUN_TODAY, foot: null });
  assert.equal(NO_RUN_TODAY, "No run is live, and none ended today.");
  assert.deepEqual(page.spend.total, { key: "all", today: "$0.00", week: "$0.60" }, "the week holds what the run spent the day before");
  assert.deepEqual(page.spend.byProject, [{ key: "books", today: "$0.00", week: "$0.60" }]);
  assert.equal(page.head.time, "Wed 9 Jan  09:00");
  // The load asked the runs that ended today, and, holding nothing, whether any run ever ended:
  // a page of one, with no time, last.
  assert.ok(asked.includes("/v1/runs?ended=true&ended_since=2030-01-09T00%3A00%3A00.000Z&limit=50&empty=false"), asked.join("\n"));
  assert.ok(asked.includes("/v1/cost?by=day&from=2030-01-03&to=2030-01-09"), asked.join("\n"));
  assert.equal(asked.at(-1), "/v1/runs?ended=true&limit=1", asked.join("\n"));
  // Where no run ever ended either, that page is empty too, and the page says its one sentence.
  const never = await load(endedOver([], [], "2030-01-09T09:00:00.000Z"), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, () => 0);
  assert.equal(pageOf(never, at(never)).nothing, true);
  // On the day of the run, the load holds it and asks nothing more.
  const sameDay: string[] = [];
  const today = await load(endedOver([nightly], sameDay), { chosen: null, zone: ZONE, inbox: true, opened: new Set() }, all(), null, () => 0);
  assert.equal(pageOf(today, at(today)).nothing, false);
  assert.ok(!sameDay.includes("/v1/runs?ended=true&limit=1"), sameDay.join("\n"));
});

test("ep-8-plan: no run gives the one sentence, and a run with no agent yet gives an empty tree", async () => {
  const none = await loaded("ep-8-plan", 0);
  const empty = pageOf(none, at(none));
  assert.equal(empty.nothing, true);
  assert.deepEqual(empty.head, { node: "laptop", online: "0 nodes online", projects: "projects: all", time: "Wed 9 Jan  15:00" });
  const narrowed = await loaded("ep-8-plan", 0, true);
  assert.equal(pageOf(narrowed, at(narrowed)).nothing, false, "a narrowed page says per panel that it is empty");
  const one = await loaded("ep-8-plan", 6);
  const [run] = runsOf(one, at(one));
  assert.deepEqual(run && [run.name, run.duration, run.agentTime, run.cost, run.tasks, run.state, run.agents], ["ep-8", "9m", "<1m", "$0.00", null, "running", []]);
  assert.deepEqual(spendOf(one, at(one)), {
    total: { key: "all", today: "$0.00", week: "$0.00" },
    byProject: [],
    byTier: [],
    byRole: [],
  });
  assert.equal(pageOf(one, at(one)).today.hit, null);
});

test("ep-7 in the middle: the cards keep the order of the tree, numbered from 1", async () => {
  const load = await loaded("ep-7", 6386);
  const page = pageOf(load, at(load));
  assert.deepEqual(page.runs[0] && [page.runs[0].duration, page.runs[0].agentTime, page.runs[0].cost, page.runs[0].tasks], ["6h42m", "13h31m", "$133.38", "2/4"]);
  assert.deepEqual(
    page.runs[0]?.agents?.map((agent) => `${agent.number} ${agent.branch}${agent.name} ${agent.generation} ${agent.duration} ${agent.state} ${agent.cost}`),
    [
      "1 coordinator g1 6h42m running $40.83",
      "2 |- render-1 g1 41m done $9.84",
      // Agents that started at the same time stand in the order of their ids.
      "3 |- pilot-review g1 16m done $8.41",
      "4 |- render-2 g1 41m done $9.84",
      "5 |- render-3 g1 41m done $9.84",
      "6 |- render-4 g1 41m done $9.92",
      "7 |- reader-4 g1 21m done $4.82",
      "8 |- reader-3 g1 21m done $4.91",
      "9 |- reader-1 g1 21m done $4.91",
      "10 |- reader-2 g1 21m done $4.91",
      // Its ninth session ended at the time of the answer and its tenth has not started: it has
      // no session (B16, D19).
      "11 `- finish g9 2h24m no session $25.08",
    ],
  );
  assert.equal(page.today.hit, "95%");
  const finish = page.runs[0]?.agents?.at(-1);
  assert.deepEqual(
    finish && [finish.name, finish.state, finish.dim, finish.waiting, finish.cache],
    ["finish", "no session", true, false, null],
    "no session stands in the dim ink, and a session with no clock of a cache leaves its cell empty while 95 % of the input of the day was read from a cache",
  );
});

test("an agent whose session ended before it did reads no session in the dim ink, and a state of a later revision other", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const run = load.live.items[0]!.run.id;
  const tree = load.trees.get(run)!.item;
  const developer = sessionOf(tree, "developer-2");
  const card = (state: SessionView["state"]): AgentRow => {
    tree.sessions[developer] = { ...tree.sessions[developer]!, state };
    return pageOf(load, at(load)).runs[0]!.agents!.find((agent) => agent.name === "developer-2")!;
  };
  assert.deepEqual([card("ended").state, card("ended").dim], ["no session", true]);
  // Its last session is held beside the live one, which it has no more, with the time of its end.
  const { id } = tree.sessions[developer]!.session;
  const ended = new Date(tree.sessions[developer]!.since).toISOString().slice(11, 16);
  assert.deepEqual([card("ended").session, card("ended").last], [null, { session: id, ended }]);
  assert.deepEqual([card("running").session, card("running").last], [id, null]);
  assert.deepEqual([card("paused").state, card("paused").dim], ["other", true]);
  assert.deepEqual([card("running").state, card("running").dim], ["running", false]);
  for (const agent of pageOf(load, at(load)).runs[0]!.agents!) assert.ok(!(agent.dim && agent.waiting), `${agent.name} is dim or waits, never both`);
  // A worker inside its parent's session has no session of its own, not a last one either.
  const { agent } = tree.agents.find((view) => view.current === id)!;
  agent.hosting = "in_session";
  assert.deepEqual([card("ended").session, card("ended").last], [null, null]);
});

test("every recorded checkpoint gives a page whose rows each name what they show", async () => {
  for (const { log } of SAMPLES) {
    for (const after of checkpoints(log)) {
      for (const narrowed of [false, true]) {
        const load = await loaded(log, after, narrowed);
        const page = pageOf(load, at(load));
        // Each list of the page draws each of its rows once, by its id. A session that needs the
        // person and holds a cache stands in Needs you and in Cache, once in each.
        const lists = {
          needs: page.needs.map((row) => row.id),
          runs: page.runs.map((run) => run.id),
          ...Object.fromEntries(page.runs.map((run) => [`agents of ${run.id}`, (run.agents ?? []).map((agent) => agent.id)])),
          limits: page.limits.map((row) => row.id),
          cache: page.cache.map((row) => row.id),
        };
        for (const [list, ids] of Object.entries(lists)) {
          assert.ok(ids.every((id) => id.length > 0), `${log} at ${after}: ${list}`);
          assert.equal(new Set(ids).size, ids.length, `${log} at ${after}: an id stands once in ${list}`);
        }
      }
    }
  }
});

test("an unknown cost is never shown as nothing: a sum with unpriced requests says so beside its money (B10, D13)", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const run = load.live.items[0]!;
  run.cost = { money: 0, unpriced: 3 };
  const tree = load.trees.get(run.run.id)!.item;
  tree.agents[0]!.cost = { money: 6_100_000, unpriced: 1 };
  load.accounts.items[0]!.today = { money: 0, unpriced: 2 };
  load.accounts.items[0]!.narrowed_today = { money: 0, unpriced: 1 };
  const unpriced = (row: CostRow, count: number): CostRow => ({ ...row, amounts: { ...row.amounts, cost: { money: row.amounts.cost.money, unpriced: count } } });
  const [deep, standard, none] = load.costs.tier.rows;
  load.costs.tier.rows = [unpriced(deep!, 0), unpriced(standard!, 2), { ...unpriced(none!, 1), amounts: { ...none!.amounts, cost: { money: 0, unpriced: 4 } } }];
  load.costs.day.rows = load.costs.day.rows.map((row) => unpriced(row, 6));
  load.costs.day.total = { ...load.costs.day.total, cost: { money: load.costs.day.total.cost.money, unpriced: 6 } };
  const page = pageOf(load, at(load));
  assert.equal(page.runs[0]?.cost, "$0.00 +3 unpriced");
  assert.equal(page.runs[0]?.agents?.[0]?.cost, "$6.10 +1 unpriced");
  assert.deepEqual([page.limits[0]?.today, page.limits[0]?.chosen], ["$0.00 +2 unpriced", "$0.00 +1 unpriced"]);
  assert.deepEqual(page.spend.total, { key: "all", today: "$18.39 +6 unpriced", week: "$18.39 +6 unpriced" });
  assert.deepEqual(page.spend.byTier, [
    { key: "deep", today: "$10.10", week: "$10.10" },
    { key: "standard", today: "$7.94 +2 unpriced", week: "$7.94 +2 unpriced" },
    { key: "no tier", today: "$0.00 +4 unpriced", week: "$0.00 +4 unpriced" },
  ]);
});

test("a sum of Spend adds the days of the week, money and unpriced requests apart", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const [today] = load.costs.project.rows;
  const before = { ...today!, key: [today!.key[0]!, { by: "day" as const, day: "2030-01-01" }], amounts: { ...today!.amounts, cost: { money: 1_600_003, unpriced: 2 } } };
  load.costs.project.rows = [before, today!];
  assert.deepEqual(spendOf(load, at(load)).byProject, [{ key: "shop-backend", today: "$18.39", week: "$20.00 +2 unpriced" }]);
});

/** A window of the test's own: of the export-214 account known by its fingerprint, at 22:14. */
function window(change: Partial<LimitView>, resets: string | null = "2030-01-04T23:00:00.000Z"): LimitView {
  return {
    limit: { account: { kind: "fingerprint", fingerprint: "6f415836ad1e13bf" }, window: { kind: "weekly" }, used: 460_000, resets_at: resets },
    read_at: "2030-01-04T22:10:00.000Z",
    used_now: 460_000,
    burn_per_hour: null,
    used_up_at: null,
    ...change,
  };
}

test("a window may have no rate, and its time used up is a forecast ahead or the fact that it is full (B10, D16)", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const account = load.accounts.items[3]!;
  account.limits = [
    window({}),
    window({ burn_per_hour: 90_000, used_now: 800_000, used_up_at: "2030-01-04T23:34:00.000Z" }, "2030-01-05T02:00:00.000Z"),
    window({ used_now: 1_000_000, used_up_at: "2030-01-04T21:40:00.000Z" }),
    window({ used_now: 1_000_000, burn_per_hour: 120_000 }, null),
    window({ used_now: 960_000 }),
  ];
  const rows = limitsOf(load, at(load))[3]!.windows;
  assert.deepEqual(
    rows.map((row) => [row.percent, row.level, row.burn, row.reset, row.usedUp]),
    [
      ["46%", "room", "no rate", "resets in 46m at 23:00", null],
      ["80%", "near", "9%/h", "resets in 3h46m at 02:00", "out in 1h20m"],
      ["100%", "at", "no rate", "resets in 46m at 23:00", "full"],
      ["100%", "at", "12%/h", "reset time unknown", "full"],
      ["96%", "at", "no rate", "resets in 46m at 23:00", null],
    ],
  );
  const later = limitsOf(load, at(load, 80))[3]!.windows;
  assert.deepEqual(later[1] && [later[1].burn, later[1].usedUp], ["9%/h", "full"], "a forecast whose time came is the window used up");
  assert.deepEqual(
    later[0] && [later[0].percent, later[0].level, later[0].burn, later[0].reset, later[0].usedUp],
    ["0%", "room", "no rate", "reset at 23:00", null],
    "past its reset a window is empty, with neither a rate nor a time",
  );
  assert.deepEqual(rows.map((row) => row.label), ["wk", "wk", "wk", "wk", "wk"]);
});

/** A cache of the test's own. */
function cached(session: SessionView, warm: boolean, coldAt: string, lifetime = 3_600_000): SessionView {
  return { ...session, cache: { warm, lifetime, cold_at: coldAt, cold_start: { money: 4_100_000, unpriced: 0 } } };
}

test("a card says nothing of a cache where its session has no clock of one (B16, D23), and Cache lists the warm ones first", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const run = load.live.items[0]!.run.id;
  const tree = load.trees.get(run)!.item;
  const sessions = tree.sessions;
  // The coordinator's session is warm for 38 minutes more, developer-2's went cold, and the
  // reviewer's goes cold in 9 minutes: the cache that a request wrote last, whichever its model.
  const coordinator = sessionOf(tree, "coordinator");
  const developer = sessionOf(tree, "developer-2");
  const reviewer = sessionOf(tree, "reviewer");
  sessions[coordinator] = cached(sessions[coordinator]!, true, "2030-01-04T22:52:00.000Z");
  sessions[developer] = cached(sessions[developer]!, false, "2030-01-04T22:01:00.000Z", 300_000);
  sessions[reviewer] = cached(sessions[reviewer]!, true, "2030-01-04T22:23:00.000Z", 300_000);
  load.needs.items[0] = cached(load.needs.items[0]!, true, "2030-01-04T22:23:00.000Z", 300_000);
  load.inbox = { read: "not_served" };
  const page = pageOf(load, at(load));
  assert.deepEqual(
    page.runs[0]?.agents?.map((agent) => [agent.name, agent.cache]),
    [
      ["coordinator", "warm 38m"],
      ["developer-1", null],
      ["researcher", null],
      ["developer-2", "cold"],
      ["reviewer", "warm 9m"],
    ],
  );
  assert.deepEqual(
    page.cache.map((row) => [row.agent, row.run, row.state, row.warm, row.lifetime, row.coldStart]),
    [
      ["reviewer", "shop-backend/export-214", "9m", true, "5m", "$4.10"],
      ["coordinator", "shop-backend/export-214", "38m", true, "1h00m", "$4.10"],
      ["developer-2", "shop-backend/export-214", "cold", false, "5m", "$4.10"],
    ],
  );
  assert.deepEqual([page.needs[0]?.cache, page.needs[0]?.coldStart], ["9m", "$4.10"]);
  const later = pageOf(load, at(load, 10));
  assert.deepEqual(later.cache.map((row) => [row.agent, row.state]), [["coordinator", "28m"], ["reviewer", "cold"], ["developer-2", "cold"]]);
  assert.equal(later.needs[0]?.cache, "cold");
});

test("an item that an in-session worker raised names the worker beside the session of its host, and one of the session's own agent names none", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  if (load.inbox.read !== "whole") throw new Error("the log has an inbox");
  const [asked] = load.inbox.page.items;
  const worker = [...load.trees.values()].flatMap((tree) => tree.item.agents).find((view) => view.agent.hosting === "in_session")!.agent.id;
  const names = (session: string | null, agent: string | null): string | null => {
    (load.inbox as { page: { items: unknown[] } }).page.items = [{ ...asked!, session, agent }];
    return needsOf(load, at(load))[0]!.worker;
  };
  assert.equal(names(asked!.session!, asked!.agent!), null);
  assert.equal(names(asked!.session!, worker), worker);
  // Of a session that no loaded answer holds, the agent in the tree of the run tells.
  assert.deepEqual([names("a-session-of-another-page", worker), names("a-session-of-another-page", asked!.agent!)], [worker, null]);
  assert.deepEqual([names(null, worker), names(asked!.session!, null)], [null, null]);
});

test("the sessions that wait keep the order of the API, numbered from 1 where no inbox is served, and a turn done for the person is said apart (D11)", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  load.inbox = { read: "not_served" };
  const [waiting] = load.needs.items;
  const idle: SessionView = { ...waiting!, session: { ...waiting!.session, id: "a-session-done-for-you" }, state: "idle", idle_for: "person", since: "2030-01-04T22:13:00.000Z" };
  load.needs.items = [idle, waiting!];
  const rows = needsOf(load, at(load));
  assert.deepEqual(
    rows.map((row) => [row.number, row.id, row.what, row.since]),
    [
      [1, "a-session-done-for-you", "idle for you", "1m"],
      [2, "01b8eec3-8040-74d5-907d-13a4b93e5f9f", "waiting", "12m"],
    ],
  );
  load.needs.items.reverse();
  assert.deepEqual(needsOf(load, at(load)).map((row) => row.number + row.id.slice(0, 4)), ["101b8", "2a-se"]);
});

test("the head names the home node by its id where no landscape names it, and counts the nodes online", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const home = load.nodes.items[0]!;
  load.nodes.items = [{ ...home, name: null }, { ...home, node: "another-node", home: false, name: "desk" }];
  const page = pageOf(load, at(load, 0, "projects: shop-backend"));
  assert.deepEqual(page.head, { node: home.node, online: "2 nodes online", projects: "projects: shop-backend", time: "Fri 4 Jan  22:14" });
});

test("the state of a run and the name of an account read as the Cockpit said them before the shell held their words, which every tab says alike", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const run = load.live.items[0]!;
  const states: [number, RunOutcome | null][] = [
    [0, null],
    [1, null],
    [2, null],
    [2, "given_up"],
    [0, "met"],
    [0, "failed"],
    [0, "stopped"],
    [0, "closed"],
    [0, "not_started"],
  ];
  load.live.items = states.map(([needs, outcome], at) => ({
    ...run,
    run: { ...run.run, id: `a-run-${at}`, end: outcome === null ? null : { at: load.live.at, outcome } },
    needs_you: needs,
  }));
  const account = load.accounts.items[0]!;
  load.accounts.items = [
    account,
    { ...account, reference: { kind: "fingerprint", fingerprint: "a1b2c3d4e5f60718" }, account: null },
    { ...account, reference: { kind: "listed", account: "an-account-not-in-the-answer" }, account: null },
  ];
  const page = pageOf(load, at(load));
  assert.deepEqual(
    page.runs.slice(0, states.length).map((block) => [block.state, block.tone]),
    [
      ["running", "running"],
      ["needs you", "needs"],
      ["needs you (2)", "needs"],
      ["given up", "ended"],
      ["met", "ended"],
      ["failed", "ended"],
      ["stopped", "ended"],
      ["closed", "ended"],
      ["not started", "ended"],
    ],
  );
  assert.deepEqual(page.limits.map((row) => row.name), [account.account!.name, "a1b2c3d4", "an-account-not-in-the-answer"]);
});

test("a quiet run stands after the runs that run, counted apart, with its times, the time left to its close and a duration that stands", async () => {
  const load = structuredClone(await loaded("export-214", 4332));
  const run = load.live.items[0]!;
  const view = (id: string, name: string, change: Partial<RunView>): RunView => ({
    ...run,
    run: { ...run.run, id, name, end: null },
    needs_you: 0,
    duration: 32 * MINUTE,
    quiet_since: null,
    closes_at: null,
    ...change,
  });
  // The newest first, as the API gives them: the quiet run before the one that runs.
  load.live.items = [
    view("a-quiet-run", "session-a", { quiet_since: "2030-01-04T21:54:00.000Z", closes_at: "2030-01-04T22:54:00.000Z" }),
    view("a-running-run", "session-c", {}),
  ];
  const closed = view("a-closed-run", "session-b", { quiet_since: "2030-01-04T20:00:00.000Z", closes_at: "2030-01-04T21:00:00.000Z" });
  load.ended.items = [{ ...closed, run: { ...closed.run, end: { at: "2030-01-04T21:00:00.000Z", outcome: "closed" } } }];
  const rows = (minutes: number, zone = ZONE) => {
    const page = pageOf(load, { ...at(load, minutes), zone });
    return { counts: [page.live, page.quiet], rows: page.runs.map((block) => [block.name, block.state, block.tone, block.closesIn, block.duration]) };
  };
  const now = rows(0);
  assert.deepEqual(now.counts, [1, 1], "one live run that runs, and one quiet");
  const left = now.rows[1]![3];
  assert.ok(left === "40m" || left === "39m", `the time left to the close at 22:54, from ${load.at}: ${left}`);
  assert.deepEqual(now.rows, [
    ["session-c", "running", "running", null, "32m"],
    ["session-a", "quiet since 21:54, closes 22:54", "quiet", left, "32m"],
    ["session-b", "closed 21:00", "ended", null, "32m"],
  ]);
  const later = rows(10).rows;
  assert.deepEqual(
    later.map((row) => row[4]),
    ["42m", "32m", "32m"],
    "ten minutes on, the run that runs moves on, the quiet one stands at the last end of its sessions",
  );
  assert.notEqual(later[1]![3], left, "the time left to the close counts down");
  assert.equal(rows(60).rows[1]![3], null, "past its close the quiet run says no time left, until the daemon closes it");
  assert.deepEqual(
    rows(0, "Europe/Vienna").rows.map((row) => row[1]),
    ["running", "quiet since 22:54, closes 23:54", "closed 22:00"],
    "the times in the zone of the installation",
  );
});

test("the model is pure: the same load at the same time gives the same page", async () => {
  const load = await loaded("ep-7", 10789);
  assert.deepEqual(pageOf(load, at(load, 7)), pageOf(load, at(load, 7)));
  assert.deepEqual(cacheOf(load, at(load)), cacheOf(load, at(load)));
});
