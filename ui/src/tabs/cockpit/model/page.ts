// The page of the Cockpit from a load: each panel by its function, at the time that the page
// shows. Pure: the same load and the same time give the same page.
//
// A figure that runs to now (the duration of a live run, the time of its live agents) is the figure
// of its answer moved on by the time from the `at` of that answer to the time shown, and a wait or
// a countdown is counted from the time shown, as the terminal cockpit counts them (B16). The time
// shown is the daemon's time, moved on at each of its whole minutes (`../follow.ts`), so a page
// made at the time of its answers shows the figures of those answers. Every rule of a figure is the
// terminal cockpit's, in the module `page` of `hive-tui`, and its words are the shell's: the state of
// a run, the words of a cache and the name of an account among them, which every tab says alike.

import type {
  AccountView,
  AnswerInForce,
  AgentView,
  CostKey,
  CostSum,
  CostTable,
  InboxItemView,
  LimitView,
  NeedsYouKind,
  RunTree,
  RunView,
  SessionView,
  Words,
} from "../../../api/generated.ts";
import { visible } from "../../../shell/visible.ts";
import { accountName, agentState, cacheWords, countdown, dayOf, head, money, percent, runState, since, span, timeOfDay } from "../../../shell/words.ts";
import { emptyOf, endedToday, holdsNothing, type Loaded } from "../load.ts";
import {
  MISSING,
  PARTIAL,
  READ_FIRST,
  READ_IN_SESSION,
  type SaidRow,
  type Text,
  type AccountRow,
  type AgentRow,
  type CacheRow,
  type CockpitPage,
  type EndedSaid,
  eventsLost,
  type HeadRow,
  type Level,
  type More,
  MORE_ENDED,
  NO_RUN_LIVE,
  NO_RUN_SHOWN,
  NO_RUN_TODAY,
  type NeedRow,
  type RunBlock,
  SANITIZER_OTHER,
  sanitizerClosed,
  secretsToRotate,
  type SpendPanel,
  type SpendRow,
  type TodayCache,
  type WindowRow,
} from "./rows.ts";
import { calls, isUnderWay, takesAnswer, wentOf, wentSaid } from "./went.ts";

/** What every panel needs beside the load: the time shown, in milliseconds since 1970, the zone
 * of the installation, and the chosen projects' words. */
export interface Seen {
  now: number;
  zone: string;
  projects: string;
}

/** A share above which a window is near its limit, and one above which it is at it, as the
 * terminal cockpit marks them. */
export const NEAR_ABOVE = 750_000;
export const AT_ABOVE = 950_000;

/** The whole of a window, in parts per million. */
const WHOLE = 1_000_000;

/** The page of a load at a time. */
export function pageOf(loaded: Loaded, seen: Seen): CockpitPage {
  return {
    head: headOf(loaded, seen),
    needs: needsOf(loaded, seen),
    inboxUnread: loaded.inbox.read === "failed",
    sanitizer: sanitizerOf(loaded, seen),
    lost: eventsLost(loaded.unknownEvents),
    runs: runsOf(loaded, seen),
    live: loaded.live.items.filter((view) => !isQuiet(view, seen)).length,
    quiet: loaded.live.items.filter((view) => isQuiet(view, seen)).length,
    more: moreOf(loaded),
    limits: limitsOf(loaded, seen),
    spend: spendOf(loaded, seen),
    cache: cacheOf(loaded, seen),
    today: todayOf(loaded),
    nothing: nothingOf(loaded) && loaded.sanitizer === null && loaded.unknownEvents === 0,
  };
}

/** What Needs you says of the sanitizer above its rows, a line for each thing, and none where it does all that it is for. */
export function sanitizerOf(loaded: Pick<Loaded, "sanitizer">, seen: Pick<Seen, "now">): string[] {
  if (loaded.sanitizer === null) return [];
  const { closed, rotate } = loaded.sanitizer;
  const said = closed == null ? [] : [sanitizerClosed(since(Date.parse(closed.since), seen.now), visible(closed.why))];
  if (rotate != null) {
    const secrets = secretsToRotate(rotate.first.map(({ handle }) => visible(handle)), rotate.count);
    return secrets === null ? said : [...said, secrets];
  }
  return closed == null ? [SANITIZER_OTHER] : said;
}

/** Whether nothing has run on the installation and no account is known (D49): the load holds no
 * narrowing, no live run, no run that ended today, no account and no item of the inbox, and the list of the runs that
 * ended with no time, which the load asked then, holds none either. The runs of today alone say
 * nothing of the days before them. */
export function nothingOf(loaded: Loaded): boolean {
  return holdsNothing(loaded) && loaded.everEnded !== null && loaded.everEnded.items.length === 0;
}

/** What the lists that the API cut hold beyond the page. The list of ended runs is asked since the
 * start of today (`../load.ts`), so where it gives `next`, more runs ended today than the page
 * holds, whenever they started. */
export function moreOf(loaded: Loaded): More {
  return {
    needs: loaded.needs.next != null || (loaded.inbox.read === "whole" && loaded.inbox.page.next != null),
    live: loaded.live.next != null,
    ended: loaded.ended.next != null,
    empty: emptyOf(loaded),
  };
}

/** What Runs says of the runs that ended today beside its rows, where it shows `shown` runs and the
 * API cut the list of the runs that ended since the start of today or not. The list holds only
 * runs that ended today, so its words are exact (B16's D42): read whole, a panel with no run says
 * that none ended today; cut, the foot says that more ended today than are shown, and a panel with
 * no run says only that none is live. Where the lists left out `left` empty runs, a panel with no run
 * says neither, since the foot counts them. */
export function endedSaid(shown: number, cut: boolean, left = 0): EndedSaid {
  return {
    empty: shown > 0 ? null : left > 0 ? NO_RUN_SHOWN : cut ? NO_RUN_LIVE : NO_RUN_TODAY,
    foot: cut ? MORE_ENDED : null,
  };
}

/** The milliseconds from the `at` of an answer to the time shown, and none before it. */
function elapsed(at: string, seen: Seen): number {
  return Math.max(0, seen.now - Date.parse(at));
}

/** The path of a project, or its id where the tree does not hold it. */
function projectPath(loaded: Loaded, project: string): string {
  return loaded.projects.items.find((view) => view.project.id === project)?.path ?? project;
}

/** A run of the page by its id: live, or ended. */
function runOf(loaded: Loaded, run: string): RunView | undefined {
  return loaded.live.items.find((view) => view.run.id === run) ?? loaded.ended.items.find((view) => view.run.id === run);
}

/** `<project path>/<run name>`, or the run's id where the page does not hold the run. */
function runPath(loaded: Loaded, run: string, project: string): string {
  const view = runOf(loaded, run);
  return view === undefined ? `${projectPath(loaded, project)}/${run}` : `${view.project_path}/${view.run.name}`;
}

/** The agent of a loaded tree. */
function agentOf(loaded: Loaded, run: string, agent: string): AgentView | undefined {
  return loaded.trees.get(run)?.item.agents.find((view) => view.agent.id === agent);
}

/** The in-session worker that raised an item, or `null` where the agent of the session did, or none: a
 * worker asks in the session of its host. Where no loaded answer holds the session, its tree tells. */
function workerOf(loaded: Loaded, item: InboxItemView, session: SessionView | undefined): string | null {
  if (item.agent == null || item.session == null) return null;
  const own = session === undefined ? item.run == null || agentOf(loaded, item.run, item.agent)?.agent.hosting !== "in_session" : session.session.agent === item.agent;
  return own ? null : item.agent;
}

/** A session that a loaded answer holds: one that waits, or one of a loaded tree. */
function sessionOf(loaded: Loaded, id: string): SessionView | undefined {
  const waits = loaded.needs.items.find((view) => view.session.id === id);
  if (waits !== undefined) return waits;
  for (const tree of loaded.trees.values()) {
    const held = tree.item.sessions.find((view) => view.session.id === id);
    if (held !== undefined) return held;
  }
  return undefined;
}

/** The node of a session by its name, or its id where it has none, and nothing where the
 * installation has no other: what is done to a session then needs no word of where. */
function onOf(loaded: Loaded, session: SessionView | null | undefined): string | null {
  if (session == null || loaded.nodes.items.length < 2) return null;
  const { node } = session.session.placement;
  return loaded.nodes.items.find((view) => view.node === node)?.name ?? node;
}

/** The head. */
export function headOf(loaded: Loaded, seen: Seen): HeadRow {
  const home = loaded.nodes.items.find((view) => view.home);
  const online = loaded.nodes.items.filter((view) => view.state === "online").length;
  return {
    node: home?.name ?? home?.node ?? "",
    online: `${online} ${online === 1 ? "node" : "nodes"} online`,
    projects: seen.projects,
    time: head(seen.now, seen.zone),
  };
}

/** Needs you. Where the inbox was read: its items, in its order, by what waiting costs, and after
 * them each session that waits and that no item names on which it waits, so no wait is lost and none stands twice.
 * Else the sessions that wait, in the order of the API, newest first: numbered by their places where
 * the inbox is not served, and with no number where it was not read, since the numbers are then
 * those of items that the page does not hold. */
export function needsOf(loaded: Loaded, seen: Seen): NeedRow[] {
  if (loaded.inbox.read !== "whole") {
    const served = loaded.inbox.read === "failed";
    return loaded.needs.items.map((session, at) => waitingOf(loaded, session, served ? null : at + 1, seen));
  }
  const { items, next } = loaded.inbox.page;
  // An item that a rule took stands until the person may no longer overturn it, and its session may
  // wait again meanwhile, so it names none. An answered one names it while the session may wait on it still.
  const named = new Set(items.filter((item) => item.state === "open" || isUnderWay(item)).map((item) => item.session));
  const others = loaded.needs.items.filter((session) => !named.has(session.session.id));
  return [
    ...items.map((item) => itemOf(loaded, item, seen)),
    // Past a cut of the inbox an item may name the session, so nothing is said of its answer.
    ...others.map((session) => ({ ...waitingOf(loaded, session, null, seen), elsewhere: next == null })),
  ];
}

/** A session that waits, as a row with no item. */
function waitingOf(loaded: Loaded, session: SessionView, number: number | null, seen: Seen): NeedRow {
  const cache = session.cache ?? null;
  return {
    id: session.session.id,
    item: null,
    state: null,
    went: null,
    waits: true,
    session: session.session.id,
    worker: null,
    number,
    agent: agentOf(loaded, session.run, session.session.agent)?.agent.name ?? session.session.id,
    run: runPath(loaded, session.run, session.project),
    node: onOf(loaded, session),
    what: session.state === "waiting" ? "waiting" : "idle for you",
    since: since(Date.parse(session.since), seen.now),
    cache: cache === null ? null : cacheWords(cache, seen.now, ""),
    coldStart: cache === null ? null : money(cache.cold_start),
    notes: [],
    said: null,
    unseen: [],
    elsewhere: false,
  };
}

/** The kind of an item in words, as the page of the inbox names it (`docs/concepts/needs-you.md`). A
 * kind of a later revision says that it needs the person, and no more. */
const KINDS: Record<NeedsYouKind["kind"], string> = {
  permission: "permission",
  question: "question",
  plan: "plan",
  gate: "gate",
  done: "done, awaiting you",
  limit: "limit",
  budget: "budget",
  failure: "failure",
  review: "review",
  secret: "secret",
  firing: "firing",
  handle: "handle",
};

/** What became of an item that waits for the person no more, or `null` where it waits, may wait, or was answered and
 * its session may wait on it still. */
function overOf(item: InboxItemView): string | null {
  const { state } = item;
  return (state === "answered" && !isUnderWay(item)) || state === "expired" || state === "withdrawn" ? state : null;
}

/** That an answer was given: with which option, and by which rule where it was one. */
function answeredBy(answer: AnswerInForce): string {
  return `answered${answer.choice == null ? "" : ` with option ${answer.choice + 1}`}${answer.by.kind === "rule" ? ` by the rule ${answer.by.rule}` : ""}`;
}

/** Where an item stands that waits, or whose session may wait on it still: how it was answered and how far that came,
 * what holds it, what will become of it, and what waiting costs. */
function standsOf(item: InboxItemView, seen: Seen): string[] {
  const notes: string[] = [];
  const word = wentOf(item);
  if (item.state === "answered" && item.answer != null && word !== null) notes.push(answeredBy(item.answer), wentSaid(word));
  else if (item.state !== "open" && item.state !== "taken") notes.push("in a state that this page does not know");
  const aside = item.aside_until == null ? null : Date.parse(item.aside_until);
  if (aside !== null && aside > seen.now) notes.push(`put aside until ${when(aside, seen)}`);
  if (item.state === "taken" && item.answer?.by.kind === "rule") notes.push(`answered by the rule ${item.answer.by.rule}, and open to be overturned`);
  if (item.rule_takes != null) {
    const left = countdown(seen.now, Date.parse(item.rule_takes.at));
    notes.push(`the rule ${item.rule_takes.rule} takes the recommendation ${left === null ? "now" : `in ${left}`}`);
  }
  // What was answered expires no more.
  if (item.deadline != null && item.state !== "answered") {
    const left = countdown(seen.now, Date.parse(item.deadline));
    notes.push(left === null ? "past its deadline" : `expires in ${left}`);
  }
  if (item.blocked > 0) notes.push(`${item.blocked} blocked`);
  if (item.late_costs != null) {
    notes.push(`a late answer costs ${item.unpriced ? "at least " : ""}${money({ money: item.late_costs, unpriced: 0 })}`);
  }
  return notes;
}

/** An item of the inbox. */
function itemOf(loaded: Loaded, item: InboxItemView, seen: Seen): NeedRow {
  const run = item.run ?? null;
  const agent = item.agent ?? null;
  const name = run === null || agent === null ? undefined : agentOf(loaded, run, agent)?.agent.name;
  const cold = item.cold_at == null ? null : (countdown(seen.now, Date.parse(item.cold_at)) ?? "cold");
  const over = overOf(item);
  const went = wentOf(item);
  const notes = over === null ? standsOf(item, seen) : [over];
  const session = item.session == null ? undefined : sessionOf(loaded, item.session);
  return {
    id: item.item,
    item: item.item,
    state: item.state,
    went,
    waits: over === null && (item.state !== "answered" || calls(item, seen.now)),
    session: session?.state === "ended" ? null : (item.session ?? null),
    worker: workerOf(loaded, item, session),
    number: item.number,
    agent: name ?? item.session ?? agent ?? "Hive",
    run: run !== null && item.project != null ? runPath(loaded, run, item.project) : (run ?? (item.project == null ? "" : projectPath(loaded, item.project))),
    node: onOf(loaded, session),
    what: KINDS[item.kind.kind] ?? "needs you",
    since: since(Date.parse(item.raised_at), seen.now),
    cache: cold,
    coldStart: null,
    notes,
    said: saidOf(item),
    // Both speak of the answer to come, and an item that waits no more takes none. Nor does one whose answer came as
    // far as a word that the page does not know.
    unseen: over === null && (item.state !== "answered" || takesAnswer(item.state, went)) ? unseenOf(item) : [],
    elsewhere: over === null && item.way.kind === "attach",
  };
}

/** The text of `words` with every character that hides or turns the text around it written as its
 * escape (`../../../shell/visible.ts`). */
export function plain(words: Words): string {
  return visible(words.text);
}

/** The words of an item. An API that gives none leaves every one out, and the options keep their
 * numbers, which are their places in the item. */
function saidOf(item: InboxItemView): SaidRow {
  const words = (one: Words | null | undefined): Text | null => (one == null ? null : { words: plain(one), cut: one.cut });
  return {
    question: words(item.said?.question),
    options: item.options.map((_, place) => {
      const option = item.said?.options[place];
      return { number: place + 1, recommended: item.recommended === place, text: words(option?.text), then: words(option?.then) };
    }),
    answer: words(item.said?.answer),
  };
}

/** What Hive says before the way to answer: that the question, or what an option says or does, is
 * missing, or was cut by the API, and where the whole is read. */
export function unseenOf(item: InboxItemView): string[] {
  const texts = [item.said?.question, ...item.options.flatMap((_, place) => [item.said?.options[place]?.text, item.said?.options[place]?.then])];
  const said: string[] = [];
  if (texts.some((words) => words == null)) said.push(MISSING);
  if (texts.some((words) => words?.cut === true)) said.push(PARTIAL);
  if (said.length > 0) said.push(item.session == null ? READ_FIRST : READ_IN_SESSION);
  return said;
}

/** A time to come or gone: the time of day, with the day before it where it is another one. */
function when(at: number, seen: Seen): string {
  return dayOf(at, seen.zone) === dayOf(seen.now, seen.zone) ? timeOfDay(at, seen.zone) : head(at, seen.zone);
}

/** Whether an agent's time runs to now: it started, and it has not ended. */
function running(view: AgentView): boolean {
  return view.agent.end == null && view.started_at != null;
}

/** Whether a live run is quiet: every session of a run started by hand ended, and it waits for its
 * close. */
function isQuiet(view: RunView, seen: Seen): boolean {
  return runState(view, seen.zone).tone === "quiet";
}

/** The runs: the live ones that run, then the quiet ones, then those that ended today, each newest
 * first, and each run once, in the order of the terminal cockpit (B16). */
export function runsOf(loaded: Loaded, seen: Seen): RunBlock[] {
  const block = (view: RunView): RunBlock => runBlock(loaded, view, elapsed(loaded.live.at, seen), seen);
  const running = loaded.live.items.filter((view) => !isQuiet(view, seen)).map(block);
  const quiet = loaded.live.items.filter((view) => isQuiet(view, seen)).map(block);
  const ended = endedToday(loaded, seen.zone).map((view) => runBlock(loaded, view, 0, seen));
  return [...running, ...quiet, ...ended];
}

function runBlock(loaded: Loaded, view: RunView, moved: number, seen: Seen): RunBlock {
  const tree = loaded.trees.get(view.run.id);
  const end = view.run.end ?? null;
  const runningAgents = tree === undefined ? 0 : tree.item.agents.filter(running).length;
  const state = runState(view, seen.zone);
  // The duration of a quiet run stands at the last end of its sessions, which the view gives.
  const quiet = state.tone === "quiet";
  return {
    id: view.run.id,
    name: view.run.name,
    project: view.project_path,
    duration: span(view.duration + (quiet ? 0 : moved)),
    agentTime: span(view.agent_time + moved * runningAgents),
    cost: money(view.cost),
    tasks: view.tasks == null ? null : `${view.tasks.done}/${view.tasks.of}`,
    state: state.words,
    closesIn: quiet && view.closes_at != null ? countdown(seen.now, Date.parse(view.closes_at)) : null,
    tone: state.tone,
    agents: tree === undefined ? null : agentsOf(tree.item, loaded, seen, end === null ? elapsed(tree.at, seen) : 0),
  };
}

/** The rows of one tree, in its order, with their numbers from 1 and their branches. `moved` is
 * the time from the answer of the tree to the time shown, for a live run, and none for one that
 * ended: the time of each agent that runs moves on by it. */
export function agentsOf(tree: RunTree, loaded: Loaded, seen: Seen, moved: number): AgentRow[] {
  const drawn = branches(tree.agents);
  const parents = new Map(tree.agents.map((view) => [view.agent.id, view.agent.parent ?? null]));
  const levelOf = (id: string): number => {
    let level = 1;
    for (let parent = parents.get(id) ?? null; parent !== null && level <= parents.size; parent = parents.get(parent) ?? null) level += 1;
    return level;
  };
  return tree.agents.map((view, at) => {
    const own = view.agent.hosting === "own_session";
    const session = tree.sessions.find((one) => one.session.id === view.current) ?? null;
    const placement = session?.session.placement ?? null;
    // No clock of a cache says that no request of the session wrote one, not that none read one:
    // the cell says nothing of a cache then (B16, D23).
    const cache = !own || session?.cache == null ? null : cacheWords(session.cache, seen.now, "warm ");
    const share = own ? (session?.context?.share ?? null) : null;
    const state = agentState(view.agent.end?.outcome ?? null, session, seen.now);
    const role = view.agent.role ?? null;
    return {
      id: view.agent.id,
      session: own && session !== null && session.state !== "ended" ? session.session.id : null,
      last: own && session?.state === "ended" ? { session: session.session.id, ended: when(Date.parse(session.since), seen) } : null,
      number: at + 1,
      branch: drawn[at] ?? "",
      level: levelOf(view.agent.id),
      name: view.agent.name,
      role: role === null ? "" : role.kind === "role" ? role.role : role.name,
      harness: own ? (placement?.harness ?? "") : "in-session",
      tier: placement === null ? "" : placement.kind === "chosen" ? placement.tier : (placement.model ?? ""),
      account: placement?.account == null ? "" : accountName(loaded.accounts.items, placement.account),
      node: placement === null ? "" : (loaded.nodes.items.find((node) => node.node === placement.node)?.name ?? ""),
      on: onOf(loaded, session),
      generation: own && view.generations > 0 ? `g${view.generations}` : "",
      duration: span(view.time.total + (running(view) ? moved : 0)),
      cache,
      context: share === null ? null : `ctx ${percent(share)}`,
      state: state.words,
      waiting: state.ink === "alarm",
      dim: state.ink === "dim",
      requests: `${view.requests} req`,
      cost: money(view.cost),
    };
  });
}

/** The branches before each agent of a tree, in its order, as `hive tree` draws them: `|- ` for
 * an agent with a later sibling, `` `- `` for the last, and `|  ` or three spaces for each agent
 * above it. The coordinator has none. */
export function branches(agents: AgentView[]): string[] {
  const out: string[] = [];
  const open: { id: string; last: boolean }[] = [];
  agents.forEach((view, at) => {
    while (open.length > 0 && open.at(-1)!.id !== (view.agent.parent ?? null)) open.pop();
    const last = !agents.slice(at + 1).some((later) => (later.agent.parent ?? null) === (view.agent.parent ?? null));
    const above = open.slice(1).map((agent) => (agent.last ? "   " : "|  ")).join("");
    out.push(open.length === 0 ? "" : `${above}${last ? "`- " : "|- "}`);
    open.push({ id: view.agent.id, last });
  });
  return out;
}

/** The label of a window. */
function label(limit: LimitView): string {
  const window = limit.limit.window;
  return window.kind === "five_hour" ? "5h" : window.kind === "weekly" ? "wk" : window.name;
}

function levelOf(used: number): Level {
  return used > AT_ABOVE ? "at" : used > NEAR_ABOVE ? "near" : "room";
}

/** A window as the time shown finds it. Its reading is as of the answer, and once its reset has
 * passed since, the window is empty, with neither a rate nor a time at which it is used up, as the
 * API answers then (B10, D16). */
function windowRow(limit: LimitView, seen: Seen): WindowRow {
  const resets = limit.limit.resets_at ?? null;
  const left = resets === null ? null : countdown(seen.now, Date.parse(resets));
  const reset = resets !== null && left === null;
  const used = reset ? 0 : limit.used_now;
  const usedUp = reset ? null : (limit.used_up_at ?? null);
  return {
    label: label(limit),
    used,
    percent: percent(used),
    level: levelOf(used),
    burn: limit.burn_per_hour == null || reset ? "no rate" : `${percent(limit.burn_per_hour)}/h`,
    reset:
      resets === null
        ? "reset time unknown"
        : left === null
          ? `reset at ${timeOfDay(Date.parse(resets), seen.zone)}`
          : `resets in ${left} at ${timeOfDay(Date.parse(resets), seen.zone)}`,
    usedUp:
      usedUp !== null
        ? Date.parse(usedUp) > seen.now
          ? `out in ${span(Date.parse(usedUp) - seen.now)}`
          : "full"
        : used === WHOLE
          ? "full"
          : null,
  };
}

/** Limits: every account in the person's order, every window whole, the share of the chosen
 * projects beside it. */
export function limitsOf(loaded: Loaded, seen: Seen): AccountRow[] {
  return loaded.accounts.items.map((view: AccountView) => ({
    id: view.reference.kind === "listed" ? view.reference.account : view.reference.fingerprint,
    order: view.order == null ? null : String(view.order),
    name: accountName(loaded.accounts.items, view.reference),
    windows: view.limits.map((limit) => windowRow(limit, seen)),
    today: money(view.today),
    chosen: view.narrowed_today == null ? null : money(view.narrowed_today),
  }));
}

/** Two sums as one. Both parts are whole numbers within what a reader of JSON holds exactly, and
 * the API sums them so too, so nothing is rounded. */
function add(a: CostSum, b: CostSum): CostSum {
  return { money: a.money + b.money, unpriced: a.unpriced + b.unpriced };
}

const NOTHING: CostSum = { money: 0, unpriced: 0 };

/** The words of the first key of a row of cost. */
function keyWords(loaded: Loaded, key: CostKey | undefined): string {
  switch (key?.by) {
    case "project":
      return projectPath(loaded, key.project);
    case "tier":
      return key.tier ?? "no tier";
    case "role":
      return key.role ?? "no role";
    default:
      return "other";
  }
}

/** The day of a row: its key by day. */
function dayOfRow(key: CostKey[]): string | null {
  const day = key.find((one) => one.by === "day");
  return day?.by === "day" ? day.day : null;
}

/** The lines of a table by one key and the day, today and the week, the most spent first. */
function lines(loaded: Loaded, table: CostTable): SpendRow[] {
  const sums = new Map<string, { today: CostSum; week: CostSum }>();
  for (const row of table.rows) {
    const key = keyWords(loaded, row.key[0]);
    const sum = sums.get(key) ?? { today: NOTHING, week: NOTHING };
    sums.set(key, {
      today: dayOfRow(row.key) === loaded.today ? add(sum.today, row.amounts.cost) : sum.today,
      week: add(sum.week, row.amounts.cost),
    });
  }
  return [...sums.entries()]
    .sort(([a, x], [b, y]) => y.week.money - x.week.money || y.week.unpriced - x.week.unpriced || (a < b ? -1 : a > b ? 1 : 0))
    .map(([key, sum]) => ({ key, today: money(sum.today), week: money(sum.week) }));
}

/** Spend: today and the last seven days, by project, tier and role. */
export function spendOf(loaded: Loaded, seen: Seen): SpendPanel {
  void seen;
  const today = loaded.costs.day.rows.find((row) => dayOfRow(row.key) === loaded.today)?.amounts.cost ?? NOTHING;
  return {
    total: { key: "all", today: money(today), week: money(loaded.costs.day.total.cost) },
    byProject: lines(loaded, loaded.costs.project),
    byTier: lines(loaded, loaded.costs.tier),
    byRole: lines(loaded, loaded.costs.role),
  };
}

/** The cache of today: the cache read against every class of input, and the cold starts. */
export function todayOf(loaded: Loaded): TodayCache {
  const amounts = loaded.costs.day.rows.find((row) => dayOfRow(row.key) === loaded.today)?.amounts ?? null;
  if (amounts === null) return { hit: null, coldStarts: "0", coldStartCost: money(NOTHING) };
  const tokens = amounts.tokens;
  const prompt = tokens.input + tokens.cache_read + tokens.cache_write.reduce((sum, write) => sum + write.tokens, 0);
  return {
    hit: prompt === 0 ? null : `${Math.floor((tokens.cache_read * 100) / prompt)}%`,
    coldStarts: String(amounts.cold_starts),
    coldStartCost: money(amounts.cold_start_cost),
  };
}

/** Cache: the live sessions with a cache, the one that goes cold first at the top, then those
 * gone cold, the one that went cold last first, each with what a cold start costs. */
export function cacheOf(loaded: Loaded, seen: Seen): CacheRow[] {
  const rows: (CacheRow & { coldAt: number })[] = [];
  for (const [run, tree] of loaded.trees) {
    for (const session of tree.item.sessions) {
      const cache = session.cache ?? null;
      if (cache === null || session.session.end != null) continue;
      const state = cacheWords(cache, seen.now, "");
      rows.push({
        id: session.session.id,
        agent: agentOf(loaded, run, session.session.agent)?.agent.name ?? session.session.id,
        run: runPath(loaded, run, session.project),
        state,
        warm: cache.warm && countdown(seen.now, Date.parse(cache.cold_at)) !== null,
        lifetime: span(cache.lifetime),
        coldStart: money(cache.cold_start),
        coldAt: Date.parse(cache.cold_at),
      });
    }
  }
  return rows
    .sort((a, b) => (a.warm === b.warm ? (a.warm ? a.coldAt - b.coldAt : b.coldAt - a.coldAt) || (a.id < b.id ? -1 : 1) : a.warm ? -1 : 1))
    .map(({ coldAt, ...row }) => {
      void coldAt;
      return row;
    });
}
