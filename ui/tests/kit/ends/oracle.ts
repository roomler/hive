// What the Cockpit has to show, from the API itself: for each part of the page, the rows and the
// text of each of their cells that the answers of the API give at the same checkpoint, written by
// the words of the shell (`src/shell/words.ts`, held to the terminal cockpit's cases).
//
// The oracle asks the server with the token of its home, at targets that it writes itself, and
// never reads what the page loaded nor calls the loader or the model of the Cockpit: it states the
// rules of each figure again, from the page of the Cockpit (`docs/concepts/cockpit.md`) and the
// rules of the terminal cockpit (B16). So a page that asked the wrong route or the wrong
// narrowing, dropped a row, kept a stale answer, or drew a figure by another rule shows other rows
// than the oracle, and the flow fails.
//
// The oracle makes every figure at the `at` of its first answer, the time of the checkpoint, as the
// page makes its figures at the time of its answers, and moves them on at the next whole minute of
// the daemon's time (B16, D28). So the oracle gives the page at that minute too (`next`), which a
// flow that looks after the tick of the page finds. The zone is the installation's. Neither time
// nor zone is the machine's.
//
// The runs that ended today are asked since the start of the day of the answers in that zone
// (D48), which the oracle finds by a walk of its own, minute by minute, and gives as
// `endedSince`, so that a flow holds the page's request to it.
//
// Nothing has run on the installation where no run is live and none ever ended, and the runs of
// today say nothing of the days before them (D49). So where the page has no narrowing, no live
// run, no run that ended today and no account, the oracle asks the runs that ended with no time,
// a page of one, and gives the one sentence only where that page is empty too. It gives
// `everAsked` where it asked, so that a flow holds that the page asked the same.

import type {
  AccountRef,
  AccountView,
  AccountViewPage,
  AgentView,
  CostKey,
  CostSum,
  CostTable,
  InboxItemView,
  InboxItemViewPage,
  Installation,
  LimitView,
  NodeViewPage,
  ProjectViewPage,
  RunTreeOne,
  RunViewPage,
  SessionView,
  SessionViewPage,
} from "../../../src/api/generated.ts";
import { agentState, countdown, dayOf, head, money, nextMinute, percent, since, span, timeOfDay } from "../../../src/shell/words.ts";
import type { Row, Shown, Table } from "./driver.ts";
import type { Server } from "./servers.ts";

/** The parts of the Cockpit that a flow reads, each by its rows and its cells. */
export const PARTS = {
  cursor: { name: "the cursor of the load", rows: ".cockpit[data-cursor]", cells: ":scope > .none", id: "data-cursor" },
  head: { name: "the head", rows: ".cockpit > .summary", cells: ":scope > span" },
  nothing: { name: "the sentence of an installation with no run", rows: ".cockpit > .nothing", cells: "" },
  titles: { name: "the titles of the panels", rows: ".cockpit h2", cells: "" },
  empty: { name: "the sentences of the empty panels", rows: ".cockpit .panel .empty", cells: "" },
  needs: { name: "Needs you", rows: ".cockpit .needs li[data-id]", cells: ":scope > span", id: "data-id" },
  said: { name: "the words of the items of Needs you", rows: ".cockpit .needs li[data-id] > .said", cells: ".label, .words > p, .missing" },
  runs: { name: "Runs", rows: ".cockpit .runs article[data-id]", cells: ":scope > h3, :scope > .figures > span", id: "data-id" },
  agents: { name: "the agents of Runs", rows: ".cockpit .runs tbody > tr[data-id]", cells: "td:not(.parts), th", id: "data-id" },
  limits: { name: "Limits", rows: ".cockpit .limits .account[data-id]", cells: "h3, p > span, dt, dd > span", id: "data-id" },
  spend: { name: "Spend", rows: ".cockpit .spend tbody > tr", cells: "th, td" },
  today: { name: "the cache of today", rows: ".cockpit .cache > .today", cells: ":scope > span" },
  cache: { name: "Cache", rows: ".cockpit .cache li[data-id]", cells: ":scope > span", id: "data-id" },
} as const satisfies Record<string, Table>;

/** What the Cockpit has to show at one checkpoint. */
export interface Expected {
  /** The cursor of the first answer, which the page writes into `data-cursor`. */
  cursor: string;
  /** The time since which the runs that ended today are asked: the start of the day of the answers
   * in the zone of the installation, as the API writes a time. */
  endedSince: string;
  /** Whether the oracle asked the runs that ended with no time, a page of one, which it asks
   * where the page holds nothing else, to tell whether any run ever ended (D49). */
  everAsked: boolean;
  /** The time of the answers, at which the page makes its figures, in milliseconds since 1970. */
  now: number;
  /** Whether the page shows one sentence in the place of its panels. */
  nothing: boolean;
  /** The ended runs of today, which a flow opens by their buttons. */
  ended: string[];
  /** Every part of the page with its rows. */
  shown: Shown[];
  /** Every part of the page with its rows at the next whole minute of the time of the answers,
   * which the page shows once the minute turned before a flow looked. */
  next: Shown[];
}

/** What the oracle is asked: the chosen projects, or `null` for all, and the ended runs of today
 * whose trees the page opened. */
export interface Asking {
  projects: string[] | null;
  opened?: ReadonlySet<string>;
}

/** The ended runs that the Cockpit asks for. */
const ENDED_MOST = 50;

/** The days of Spend, today among them. */
const WEEK = 7;

/** The words of the end of a run. The words of the state of an agent are the shell's, which the
 * table of the words holds (`tests/shell/words.cases.json`). */
const RUN_ENDS: Record<string, string> = {
  met: "met",
  given_up: "given up",
  failed: "failed",
  stopped: "stopped",
  closed: "closed",
  not_started: "not started",
};

/** The query of a target, with the projects where some are chosen. */
function query(asking: Asking, rest: string): string {
  const project = asking.projects === null ? "" : `project=${asking.projects.join(",")}`;
  const all = [rest, project].filter((part) => part !== "").join("&");
  return all === "" ? "" : `?${all}`;
}

/** The start of `day` in `zone`, as the API writes a time: the first minute whose day in the zone
 * is `day`, walked to minute by minute from fourteen hours before midnight UTC of that day, as far
 * as any zone lies ahead, through a day and a half. */
function startOf(day: string, zone: string): string {
  const midnight = Date.parse(`${day}T00:00:00.000Z`);
  for (let minute = midnight - 14 * 3_600_000; minute < midnight + 22 * 3_600_000; minute += 60_000) {
    if (dayOf(minute, zone) === day) return new Date(minute).toISOString();
  }
  throw new Error(`no minute of ${day} in ${zone}`);
}

/** The day `count` days before `day`. */
function before(day: string, count: number): string {
  return new Date(Date.parse(`${day}T00:00:00Z`) - count * 86_400_000).toISOString().slice(0, 10);
}

function plus(a: CostSum, b: CostSum): CostSum {
  return { money: a.money + b.money, unpriced: a.unpriced + b.unpriced };
}

const NONE: CostSum = { money: 0, unpriced: 0 };

function sameRef(a: AccountRef, b: AccountRef): boolean {
  if (a.kind === "listed") return b.kind === "listed" && b.account === a.account;
  return b.kind === "fingerprint" && b.fingerprint === a.fingerprint;
}

/** The rows of the Cockpit that the server's answers give, as the module says. */
export async function cockpit(server: Server, asking: Asking): Promise<Expected> {
  const ask = <T>(target: string): Promise<T> => server.ask(target) as Promise<T>;
  const installation = await ask<Installation>("/v1/installation");
  const zone = installation.zone;
  const nodes = await ask<NodeViewPage>(`/v1/nodes${query(asking, "")}`);
  const projects = await ask<ProjectViewPage>("/v1/projects");
  const needs = await ask<SessionViewPage>(`/v1/sessions${query(asking, "needs_you=true")}`);
  const inbox = installation.serves.includes("inbox") ? await ask<InboxItemViewPage>(`/v1/inbox${query(asking, "")}`) : null;
  const live = await ask<RunViewPage>(`/v1/runs${query(asking, "ended=false")}`);
  const answered = Date.parse(nodes.at);
  const today = dayOf(answered, zone);
  const endedSince = startOf(today, zone);
  const ended = await ask<RunViewPage>(`/v1/runs${query(asking, `ended=true&ended_since=${encodeURIComponent(endedSince)}&limit=${ENDED_MOST}`)}`);
  // A run that the live list holds stands once, as the live list gave it.
  const endedToday = ended.items.filter(
    (view) => view.run.end != null && dayOf(Date.parse(view.run.end.at), zone) === today && !live.items.some((one) => one.run.id === view.run.id),
  );
  const opened = asking.opened ?? new Set<string>();
  const trees = new Map<string, RunTreeOne>();
  for (const view of [...live.items, ...endedToday.filter((one) => opened.has(one.run.id))]) {
    trees.set(view.run.id, await ask<RunTreeOne>(`/v1/runs/${encodeURIComponent(view.run.id)}/tree`));
  }
  const accounts = await ask<AccountViewPage>(`/v1/accounts${query(asking, "")}`);
  const days = `from=${before(today, WEEK - 1)}&to=${today}`;
  const cost = (by: string): Promise<CostTable> => ask<CostTable>(`/v1/cost${query(asking, `by=${by}&${days}`)}`);
  const byDay = await cost("day");
  const byProject = await cost("project,day");
  const byTier = await cost("tier,day");
  const byRole = await cost("role,day");
  // No narrowing, no live run, no run that ended today and no account: whether any run ever ended
  // decides whether nothing has run, and a page of one with no time says it.
  const everAsked = asking.projects === null && live.items.length === 0 && ended.items.length === 0 && accounts.items.length === 0 && (inbox?.items ?? []).length === 0;
  const everEnded = everAsked ? await ask<RunViewPage>(`/v1/runs${query(asking, "ended=true&limit=1")}`) : null;
  const nothing = everEnded !== null && everEnded.items.length === 0;

  const pathOf = (project: string): string => projects.items.find((view) => view.project.id === project)?.path ?? project;
  const runPath = (run: string, project: string): string => {
    const view = [...live.items, ...ended.items].find((one) => one.run.id === run);
    return view === undefined ? `${pathOf(project)}/${run}` : `${view.project_path}/${view.run.name}`;
  };
  const agentName = (run: string, agent: string): string | null =>
    trees.get(run)?.item.agents.find((view) => view.agent.id === agent)?.agent.name ?? null;
  const accountName = (reference: AccountRef): string => {
    const listed = accounts.items.find((view) => sameRef(view.reference, reference))?.account ?? null;
    if (listed !== null) return listed.name;
    return reference.kind === "listed" ? reference.account : reference.fingerprint.slice(0, 8);
  };
  /** What the page shows at `now`. */
  const pageAt = (now: number): Omit<Expected, "next"> => {
    const warmFor = (session: SessionView): string | null =>
      session.cache != null && session.cache.warm ? countdown(now, Date.parse(session.cache.cold_at)) : null;

    const home = nodes.items.find((view) => view.home);
    const online = nodes.items.filter((view) => view.state === "online").length;
    const chosenWords =
      asking.projects === null ? "projects: all" : `projects: ${asking.projects.map((id) => pathOf(id)).join(", ")}`;
    const shown: Shown[] = [
      { table: PARTS.cursor, rows: [{ id: nodes.cursor, cells: [] }] },
      {
        table: PARTS.head,
        rows: [{ id: null, cells: [home?.name ?? home?.node ?? "", `${online} ${online === 1 ? "node" : "nodes"} online`, chosenWords, head(now, zone)] }],
      },
      { table: PARTS.nothing, rows: nothing ? [{ id: null, cells: [NOTHING_SENTENCE] }] : [] },
    ];
    if (nothing) {
      for (const table of [PARTS.titles, PARTS.empty, PARTS.needs, PARTS.said, PARTS.runs, PARTS.limits, PARTS.spend, PARTS.cache]) shown.push({ table, rows: [] });
      return { cursor: nodes.cursor, endedSince, everAsked, now, nothing, ended: [], shown };
    }

    // Needs you: the items of the inbox in its order, then the sessions that wait and that no item
    // names; the sessions alone, in the order of the API, where the inbox is not served.
    const items = inbox?.items ?? [];
    const itemRow = (item: InboxItemView): Row => {
      const name = item.run != null && item.agent != null ? agentName(item.run, item.agent) : null;
      const cells = [name ?? item.session ?? item.agent ?? "Hive"];
      if (item.run != null && item.project != null) cells.push(runPath(item.run, item.project));
      else if (item.project != null) cells.push(pathOf(item.project));
      cells.push(`${item.kind.kind === "done" ? "done, awaiting you" : item.kind.kind} ${since(Date.parse(item.raised_at), now)}`);
      if (item.cold_at != null) {
        const left = countdown(now, Date.parse(item.cold_at));
        cells.push(left === null ? "cache cold" : `cold in ${left}`);
      }
      if (item.blocked > 0) cells.push(`${item.blocked} blocked`);
      return { id: item.item, cells };
    };
    /** The words of an item, each beside what Hive says of it, and what is missing by name. */
    const saidRow = (item: InboxItemView): Row => {
      const cells = [item.said?.question?.text ?? "what it asks is missing"];
      for (const place of item.options.keys()) {
        const option = item.said?.options[place];
        cells.push(`${place + 1}.${item.recommended === place ? " recommended" : ""}`, option?.text?.text ?? "the words of this option are missing");
        cells.push("then", option?.then?.text ?? "what the agent then does is missing");
      }
      if (item.said?.answer != null) cells.push("answered", item.said.answer.text);
      return { id: null, cells };
    };
    const unnamed = needs.items.filter((session) => !items.some((item) => item.state === "open" && item.session === session.session.id));
    const needRows: Row[] = items.map(itemRow);
    for (const session of unnamed) {
      const cells = [
        agentName(session.run, session.session.agent) ?? session.session.id,
        runPath(session.run, session.project),
        `${session.state === "waiting" ? "waiting" : "idle for you"} ${since(Date.parse(session.since), now)}`,
      ];
      if (session.cache != null) {
        const left = warmFor(session);
        cells.push(left === null ? "cache cold" : `cold in ${left}`, `cold start ${money(session.cache.cold_start)}`);
      }
      if (inbox !== null) cells.push("cannot be answered here");
      needRows.push({ id: session.session.id, cells });
    }

    // Runs: the live ones in the order of the API, then those that ended today.
    const runRows: Row[] = [];
    const agentRows: Row[] = [];
    for (const view of [...live.items, ...endedToday]) {
      const tree = trees.get(view.run.id);
      const isLive = view.run.end == null;
      const moved = isLive ? Math.max(0, now - Date.parse(live.at)) : 0;
      const agentsRunning = tree === undefined ? 0 : tree.item.agents.filter((agent) => agent.agent.end == null && agent.started_at != null).length;
      const end = view.run.end ?? null;
      const state =
        end !== null
          ? (RUN_ENDS[end.outcome] ?? end.outcome)
          : view.needs_you === 0
            ? "running"
            : view.needs_you === 1
              ? "needs you"
              : `needs you (${view.needs_you})`;
      const cells = [view.run.name, view.project_path, span(view.duration + moved), `agent time ${span(view.agent_time + moved * agentsRunning)}`, money(view.cost)];
      if (view.tasks != null) cells.push(`tasks ${view.tasks.done}/${view.tasks.of}`);
      cells.push(state);
      runRows.push({ id: view.run.id, cells });
      if (tree !== undefined) agentRows.push(...agentsOf(tree, isLive ? Math.max(0, now - Date.parse(tree.at)) : 0));
    }

    function agentsOf(tree: RunTreeOne, moved: number): Row[] {
      const agents = tree.item.agents;
      const glyphs = treeGlyphs(agents);
      return agents.map((view, at) => {
        const own = view.agent.hosting === "own_session";
        const session = tree.item.sessions.find((one) => one.session.id === view.current) ?? null;
        const placement = session === null ? null : session.session.placement;
        const end = view.agent.end ?? null;
        const runs = end === null && view.started_at != null;
        // A session with no clock of a cache says nothing of a cache (B16, D23).
        let cache = "";
        if (own && session !== null && session.cache != null) {
          const left = warmFor(session);
          cache = left === null ? "cold" : `warm ${left}`;
        }
        const share = own && session !== null ? (session.context?.share ?? null) : null;
        // The outcome of its end, `WAITING`, the state of its session, `no session` where that
        // session ended and the agent has not (B16, D19), or `other` for a later state.
        const state = agentState(end?.outcome ?? null, session, now).words;
        let tier = "";
        if (placement !== null) tier = placement.kind === "chosen" ? placement.tier : (placement.model ?? "");
        return {
          id: view.agent.id,
          cells: [
            String(at + 1),
            `${glyphs[at]}${view.agent.name}`,
            own ? (placement?.harness ?? "") : "in-session",
            tier,
            placement?.account == null ? "" : accountName(placement.account),
            placement === null ? "" : (nodes.items.find((node) => node.node === placement.node)?.name ?? ""),
            own && view.generations > 0 ? `g${view.generations}` : "",
            span(view.time.total + (runs ? moved : 0)),
            cache,
            share === null ? "" : `ctx ${percent(share)}`,
            state,
            `${view.requests} req`,
            money(view.cost),
          ],
        };
      });
    }

    // Limits: every account in the person's order, each window whole.
    const limitRows: Row[] = accounts.items.map((view: AccountView) => {
      const cells = [`${view.order == null ? "" : `${view.order}. `}${accountName(view.reference)}`, `today ${money(view.today)}`];
      if (view.narrowed_today != null) cells.push(`chosen projects ${money(view.narrowed_today)}`);
      for (const limit of view.limits) cells.push(...windowCells(limit));
      return { id: view.reference.kind === "listed" ? view.reference.account : view.reference.fingerprint, cells };
    });

    function windowCells(limit: LimitView): string[] {
      const window = limit.limit.window;
      const resets = limit.limit.resets_at ?? null;
      const left = resets === null ? null : countdown(now, Date.parse(resets));
      const passed = resets !== null && left === null;
      const used = passed ? 0 : limit.used_now;
      const cells = [window.kind === "five_hour" ? "5h" : window.kind === "weekly" ? "wk" : window.name, percent(used)];
      if (used > 950_000) cells.push("at the limit");
      else if (used > 750_000) cells.push("near the limit");
      cells.push(limit.burn_per_hour == null || passed ? "no rate" : `${percent(limit.burn_per_hour)}/h`);
      if (resets === null) cells.push("reset time unknown");
      else cells.push(left === null ? `reset at ${timeOfDay(Date.parse(resets), zone)}` : `resets in ${left} at ${timeOfDay(Date.parse(resets), zone)}`);
      const usedUp = passed ? null : (limit.used_up_at ?? null);
      if (usedUp !== null) cells.push(Date.parse(usedUp) > now ? `out in ${span(Date.parse(usedUp) - now)}` : "full");
      else if (used === 1_000_000) cells.push("full");
      return cells;
    }

    // Spend: today and the seven days, all, then by project, tier and role, the most spent first.
    const dayOfKey = (key: CostKey[]): string | null => {
      for (const one of key) if (one.by === "day") return one.day;
      return null;
    };
    const todayOf = byDay.rows.find((row) => dayOfKey(row.key) === today)?.amounts ?? null;
    const spendEmpty: string[] = [];
    const spendRows: Row[] = [{ id: null, cells: ["All", money(todayOf?.cost ?? NONE), money(byDay.total.cost)] }];
    const keyWords = (key: CostKey | undefined): string => {
      if (key?.by === "project") return pathOf(key.project);
      if (key?.by === "tier") return key.tier ?? "no tier";
      if (key?.by === "role") return key.role ?? "no role";
      return "other";
    };
    for (const [title, table] of [
      ["By project", byProject],
      ["By tier", byTier],
      ["By role", byRole],
    ] as const) {
      spendRows.push({ id: null, cells: [title] });
      const sums = new Map<string, { today: CostSum; week: CostSum }>();
      for (const row of table.rows) {
        const key = keyWords(row.key[0]);
        const had = sums.get(key) ?? { today: NONE, week: NONE };
        sums.set(key, {
          today: dayOfKey(row.key) === today ? plus(had.today, row.amounts.cost) : had.today,
          week: plus(had.week, row.amounts.cost),
        });
      }
      const lines = [...sums].sort(([a, x], [b, y]) => y.week.money - x.week.money || y.week.unpriced - x.week.unpriced || (a < b ? -1 : a > b ? 1 : 0));
      if (lines.length === 0) {
        spendRows.push({ id: null, cells: ["Nothing spent in these seven days."] });
        spendEmpty.push("Nothing spent in these seven days.");
      }
      for (const [key, sum] of lines) spendRows.push({ id: null, cells: [key, money(sum.today), money(sum.week)] });
    }

    // Cache: the cache of today, then the live sessions with a cache, the one that goes cold first.
    const todayCells = ["today:"];
    if (todayOf !== null) {
      const tokens = todayOf.tokens;
      const prompt = tokens.input + tokens.cache_read + tokens.cache_write.reduce((sum, write) => sum + write.tokens, 0);
      if (prompt > 0) todayCells.push(`cache hit ${Math.floor((tokens.cache_read * 100) / prompt)}%`);
    }
    todayCells.push(`cold starts ${todayOf?.cold_starts ?? 0} ${money(todayOf?.cold_start_cost ?? NONE)}`);
    const caches: { row: Row; warm: boolean; coldAt: number }[] = [];
    for (const [run, tree] of trees) {
      for (const session of tree.item.sessions) {
        if (session.cache == null || session.session.end != null) continue;
        const left = warmFor(session);
        caches.push({
          warm: left !== null,
          coldAt: Date.parse(session.cache.cold_at),
          row: {
            id: session.session.id,
            cells: [
              agentName(run, session.session.agent) ?? session.session.id,
              runPath(run, session.project),
              left === null ? "cold" : `cold in ${left}`,
              `lifetime ${span(session.cache.lifetime)}`,
              `cold start ${money(session.cache.cold_start)}`,
            ],
          },
        });
      }
    }
    caches.sort((a, b) => {
      if (a.warm !== b.warm) return a.warm ? -1 : 1;
      const order = a.warm ? a.coldAt - b.coldAt : b.coldAt - a.coldAt;
      return order !== 0 ? order : a.row.id! < b.row.id! ? -1 : 1;
    });

    const empty: string[] = [];
    if (needRows.length === 0) empty.push("Nothing needs you.");
    // Where the API cut the list of the runs that ended today, more ended today than are shown.
    if (runRows.length === 0) empty.push(ended.next != null ? "No run is live." : "No run is live, and none ended today.");
    for (const view of [...live.items, ...endedToday]) {
      const tree = trees.get(view.run.id);
      if (tree !== undefined && tree.item.agents.length === 0) empty.push("No agent has started in this run yet.");
    }
    if (limitRows.length === 0) empty.push("No account is known yet.");
    for (const view of accounts.items) if (view.limits.length === 0) empty.push("No limit read yet.");
    empty.push(...spendEmpty);
    if (caches.length === 0) empty.push("No live session holds a cache.");

    shown.push(
      {
        table: PARTS.titles,
        rows: [`Needs you (${needRows.length})`, `Runs (${live.items.length} live)`, "Limits", "Spend", "Cache"].map((title) => ({ id: null, cells: [title] })),
      },
      { table: PARTS.needs, rows: needRows },
      { table: PARTS.said, rows: items.map(saidRow) },
      { table: PARTS.runs, rows: runRows },
      { table: PARTS.agents, rows: agentRows },
      { table: PARTS.limits, rows: limitRows },
      { table: PARTS.spend, rows: spendRows },
      { table: PARTS.today, rows: [{ id: null, cells: todayCells }] },
      { table: PARTS.cache, rows: caches.map(({ row }) => row) },
      { table: PARTS.empty, rows: empty.map((text) => ({ id: null, cells: [text] })) },
    );
    return { cursor: nodes.cursor, endedSince, everAsked, now, nothing, ended: endedToday.filter((view) => !opened.has(view.run.id)).map((view) => view.run.id), shown };
  };
  return { ...pageAt(answered), next: pageAt(nextMinute(answered)).shown };
}

/** The sentence of an installation on which nothing has run. */
export const NOTHING_SENTENCE =
  "Nothing has run on this installation yet. A session of a harness with the hooks of Hive appears here as it starts.";

/** The branches before each agent of a tree, as `hive tree` draws them: for each agent above it
 * but the coordinator, `|  ` where that agent has a later sibling and three spaces where not, then
 * `|- ` where the agent has a later sibling and `` `- `` where it is the last. */
function treeGlyphs(agents: AgentView[]): string[] {
  const parentOf = new Map(agents.map((view) => [view.agent.id, view.agent.parent ?? null]));
  const hasLater = (at: number): boolean => {
    const parent = agents[at]!.agent.parent ?? null;
    return agents.slice(at + 1).some((later) => (later.agent.parent ?? null) === parent);
  };
  const indexOf = new Map(agents.map((view, at) => [view.agent.id, at]));
  return agents.map((view, at) => {
    const chain: number[] = [];
    for (let parent = parentOf.get(view.agent.id) ?? null; parent !== null; parent = parentOf.get(parent) ?? null) {
      const index = indexOf.get(parent);
      if (index === undefined || chain.includes(index)) break;
      chain.unshift(index);
    }
    if (chain.length === 0) return "";
    const above = chain.slice(1).map((index) => (hasLater(index) ? "|  " : "   ")).join("");
    return `${above}${hasLater(at) ? "|- " : "`- "}`;
  });
}

/** The ended runs of `expected` whose rows a flow opens, by their selectors. */
export function openButtons(expected: Expected): string[] {
  return expected.ended.map((run) => `.cockpit .runs article[data-id="${run}"] h3 > button`);
}

