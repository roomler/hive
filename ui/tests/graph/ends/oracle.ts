// What the graph has to show of a run, from the API itself: each card drawn, in the order of the
// tree, with its place in the tree for a reader and the text of each of its words, as the answers
// of the API give them at the same checkpoint, written by the words of the shell
// (`src/shell/words.ts`, held to the terminal cockpit's cases).
//
// The oracle asks the server with the token of its home, at targets that it writes itself, and
// never reads what the page loaded nor imports the loader or the model of the graph
// (`src/tabs/graph/`): it states the rules again, from the page of the run (`docs/concepts/run.md`,
// The execution graph) and the design of the graph. So a page that asked the wrong route, dropped
// or doubled a card, placed one under the wrong parent, folded what it must not, kept a stale
// answer, or wrote a figure by another rule shows other cards than the oracle, and the flow fails.
//
// - **The order** is the API's: a parent before its children, siblings in the order of the answer.
//   The number of an agent is its place in that order, from 1. An agent whose parent is not in the
//   answer stands under the run, and says so.
// - **What folds at first:** where the run is live or holds more than forty agents, the subtree of
//   every agent with children, not directly under the run, all of whose agents ended, and under no
//   such agent. A card under a folded card is not drawn.
// - **A card with children** says how many agents it and its subtree are, itself among them, their
//   cost, and the state of the most urgent of them: how many wait for the person, where any does,
//   then `running` where one runs.
// - **The strip** of an agent of more than one session says its last generation, how many
//   sessions it had and how many of them began by a rotation: `g10 of 10, 9 rotations`.
// - **Find** reads every agent card of the tree, those in a folded subtree too, in the order of the
//   tree, by the words of the card that a person reads beside its name and its figures, the words
//   of its strip among them: never the split of its time or what its subtree adds up to. A card matches where each word of
//   the text is a part of one of its words, whatever the case.
// - **The timeline** of an open card holds a row for each session of the agent by its generation,
//   with its start and its end as times of day in the zone of the installation, its day before
//   them where that is not the day of the answer, why it began and why it ended, and its figures.
// - **Every figure** is made at the `at` of the answer of the tree, the time of the checkpoint.

import type { AccountView, AgentView, CostSum, NodeView, RunTreeOne, RunView, SessionView } from "../../../src/api/generated.ts";
import { accountName, agentState, cacheWords, dayOf, head, money, percent, runState, span, timeOfDay, waitsForPerson } from "../../../src/shell/words.ts";
import type { Row, Shown, Table } from "../../kit/ends/driver.ts";
import type { Server } from "../../kit/ends/servers.ts";

/** The cards of the canvas, each by its id and the text of each of its words that a reader hears:
 * the strip of the generations is drawn for the eye alone, and said beside it. */
export const CARDS: Table = { name: "cards", rows: ".canvas .card", cells: "p > :not([aria-hidden=true])", id: "data-card" };

/** A run with more agents than this folds its finished subtrees when it is first drawn. */
const UNFOLDED_MOST = 40;

/** The deepest level that the layout indents; a deeper agent says its level. */
const INDENTED_MOST = 8;

/** One card as the page has to draw it. */
export interface Card {
  id: string;
  /** The card that it stands under, or `null` for the run card. */
  parent: string | null;
  /** Its level in the tree: 1 for the run card. */
  level: number;
  /** How many cards stand under its parent, drawn, and its place among them from 1. */
  setsize: number;
  posinset: number;
  /** Whether its subtree is open, or `null` where it has no child. */
  expanded: boolean | null;
  /** What a reader hears of it. */
  label: string;
  words: string[];
  /** The words that find reads of it, none for the run card. */
  find: string[];
}

/** What the graph has to show of a run at one checkpoint. */
export interface Expected {
  run: string;
  at: string;
  /** The cards drawn, in the order of the tree. */
  cards: Card[];
  /** The agents whose subtree is folded. */
  folded: Set<string>;
  /** The agent of the most generations, the first in the order of the tree of those. */
  most: string | null;
  shown: Shown[];
}

/** The state of a card and its subtree, most urgent first. */
type Urgency = 2 | 1 | 0;

function plus(a: CostSum, b: CostSum): CostSum {
  return { money: a.money + b.money, unpriced: a.unpriced + b.unpriced };
}

function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}

/** The cost of a card and its subtree as a reader hears it: a sum that holds requests of unknown
 * cost is the least that it can be. */
function atLeast(sum: CostSum): string {
  const priced = money({ money: sum.money, unpriced: 0 });
  return sum.unpriced === 0 ? priced : `at least ${priced}, ${count(sum.unpriced, "request")} unpriced`;
}

/** The cards that the graph draws of `run` on the server now. `folded` is the folds that the page
 * keeps from its first drawing of the run, or `null` for those of a first drawing now. */
export async function graph(server: Pick<Server, "ask">, run: string, folded: ReadonlySet<string> | null = null): Promise<Expected> {
  const tree = (await server.ask(`/v1/runs/${encodeURIComponent(run)}/tree`)) as RunTreeOne;
  const nodes = ((await server.ask("/v1/nodes")) as { items: NodeView[] }).items;
  const accounts = ((await server.ask("/v1/accounts")) as { items: AccountView[] }).items;
  const now = Date.parse(tree.at);
  const { agents, sessions } = tree.item;
  const view = tree.item.run;
  const ids = new Set(agents.map((agent) => agent.agent.id as string));
  const parentOf = (agent: AgentView): string | null => (agent.agent.parent != null && ids.has(agent.agent.parent) ? agent.agent.parent : null);
  const children = new Map<string | null, AgentView[]>();
  for (const agent of agents) children.set(parentOf(agent), [...(children.get(parentOf(agent)) ?? []), agent]);
  const sessionOf = (agent: AgentView): SessionView | null => sessions.find((one) => one.session.id === agent.current) ?? null;

  // The order of the tree, each agent with its depth under the run.
  const order: { agent: AgentView; depth: number }[] = [];
  const walk = (parent: string | null, depth: number): void => {
    for (const agent of children.get(parent) ?? []) {
      order.push({ agent, depth });
      walk(agent.agent.id, depth + 1);
    }
  };
  walk(null, 1);
  const number = new Map(agents.map((agent, at) => [agent.agent.id as string, at + 1]));

  // What each card and its subtree add up to, from the leaves up.
  const inAll = new Map<string, { agents: number; cost: CostSum; urgency: Urgency; waits: number }>();
  for (const { agent } of [...order].reverse()) {
    const session = sessionOf(agent);
    const urgency: Urgency = agent.agent.end != null ? 0 : session !== null && waitsForPerson(session) ? 2 : 1;
    let sum = { agents: 1, cost: agent.cost, urgency, waits: urgency === 2 ? 1 : 0 };
    for (const child of children.get(agent.agent.id) ?? []) {
      const theirs = inAll.get(child.agent.id)!;
      sum = {
        agents: sum.agents + theirs.agents,
        cost: plus(sum.cost, theirs.cost),
        urgency: Math.max(sum.urgency, theirs.urgency) as Urgency,
        waits: sum.waits + theirs.waits,
      };
    }
    inAll.set(agent.agent.id, sum);
  }

  const live = view.run.end == null;
  const first = new Set<string>();
  if (live || agents.length > UNFOLDED_MOST) {
    for (const { agent, depth } of order) {
      const id = agent.agent.id;
      if (depth === 1 || (children.get(id) ?? []).length === 0 || inAll.get(id)!.urgency !== 0) continue;
      // A folded card under a folded card is left out, since the one above hides it.
      let up = parentOf(agent);
      while (up !== null && !first.has(up)) up = parentOf(agents.find((one) => one.agent.id === up)!);
      if (up === null) first.add(id);
    }
  }
  const folds = new Set(folded ?? first);

  // The cards drawn: every agent under no folded card.
  const hidden = new Set<string>();
  const drawn: { agent: AgentView; depth: number }[] = [];
  for (const one of order) {
    const parent = parentOf(one.agent);
    if (parent !== null && (hidden.has(parent) || folds.has(parent))) {
      hidden.add(one.agent.agent.id);
      continue;
    }
    drawn.push(one);
  }
  const drawnUnder = (parent: string | null): string[] => drawn.filter((one) => parentOf(one.agent) === parent).map((one) => one.agent.agent.id);

  /** The words of the strip of an agent, where it had more than one session. */
  const strip = (id: string): string[] => {
    const own = sessions.filter((one) => one.session.agent === id);
    if (own.length < 2) return [];
    const last = Math.max(...own.map((one) => one.session.generation));
    const rotations = own.filter((one) => one.session.rotation != null).length;
    return [`g${last} of ${own.length}, ${count(rotations, "rotation")}`];
  };

  const state = runState(view);
  const tasks = (progress: { done: number; of: number } | null | undefined): string[] => (progress == null ? [] : [`tasks ${progress.done}/${progress.of}`]);
  const shape = view.run.shape ?? null;
  const roots = drawnUnder(null);
  const cards: Card[] = [
    {
      id: view.run.id,
      parent: null,
      level: 1,
      setsize: 1,
      posinset: 1,
      expanded: roots.length > 0 ? true : null,
      label: `Run ${view.run.name}, ${state.words}`,
      words: [
        view.run.name,
        state.words,
        view.project_path,
        view.run.trigger,
        ...(shape === null ? [] : [shape.kind === "one_agent" ? "one agent" : shape.kind === "swarm" ? `swarm ${shape.swarm}` : `workflow ${shape.workflow}`]),
        ...(view.run.ticket == null ? [] : [`#${view.run.ticket}`]),
        span(view.duration),
        `${span(view.agent_time)} of agent time`,
        `${view.requests} req`,
        count(view.agents, "agent"),
        ...tasks(view.tasks),
        money(view.cost),
      ],
      find: [],
    },
  ];
  for (const { agent, depth } of drawn) {
    const id = agent.agent.id;
    const parent = parentOf(agent);
    const siblings = drawnUnder(parent);
    const own = agent.agent.hosting === "own_session";
    const session = sessionOf(agent);
    const placement = session?.session.placement ?? null;
    const said = agentState(agent.agent.end?.outcome ?? null, session, now);
    const role = agent.agent.role ?? null;
    const hasChildren = (children.get(id) ?? []).length > 0;
    const sum = inAll.get(id)!;
    const name = `#${number.get(id)} ${agent.agent.name}`;
    const place = [
      own ? (placement?.harness ?? "") : "in-session",
      placement === null ? "" : placement.kind === "chosen" ? placement.tier : (placement.model ?? ""),
      placement?.account == null ? "" : accountName(accounts, placement.account),
      placement === null ? "" : (nodes.find((one) => one.node === placement.node)?.name ?? ""),
    ].filter((word) => word !== "");
    const cache = own && session?.cache != null ? [cacheWords(session.cache, now, "warm ")] : [];
    const share = own ? (session?.context?.share ?? null) : null;
    const context = share === null ? [] : [`ctx ${percent(share)}`];
    const generation = own && agent.generations > 0 ? [`g${agent.generations}`] : [];
    cards.push({
      id,
      parent: parent ?? view.run.id,
      level: depth + 1,
      setsize: siblings.length,
      posinset: siblings.indexOf(id) + 1,
      expanded: hasChildren ? !folds.has(id) : null,
      label: `${name}, ${said.words}`,
      words: [
        name,
        ...(role === null ? [] : [role.kind === "role" ? role.role : role.name]),
        ...(depth > INDENTED_MOST ? [`level ${depth}`] : []),
        ...(agent.agent.parent != null && parent === null ? ["started by an agent that is not in this answer"] : []),
        ...place,
        ...generation,
        ...cache,
        ...context,
        ...strip(id),
        said.words,
        ...tasks(agent.tasks),
        ...(own ? ["own session"] : []),
        span(agent.time.total),
        `model ${span(agent.time.model)}`,
        agent.time.tools_unknown ? "tools not known" : `tools ${span(agent.time.tools)}`,
        `${agent.time.tools_unknown ? "other" : "waiting"} ${span(agent.time.waiting)}`,
        `${agent.requests} req`,
        money(agent.cost),
        ...(hasChildren ? [`${count(sum.agents, "agent")} in all`, atLeast(sum.cost), sum.urgency === 2 ? `${sum.waits} ${sum.waits === 1 ? "needs" : "need"} you` : sum.urgency === 1 ? "running" : "all ended"] : []),
      ],
      find: [
        name,
        ...(role === null ? [] : [role.kind === "role" ? role.role : role.name]),
        own ? "own session" : "in-session",
        ...place,
        ...generation,
        ...cache,
        ...context,
        ...strip(id),
        said.words,
        ...(agent.tasks == null ? [] : [`${agent.tasks.done}/${agent.tasks.of}`]),
        span(agent.time.total),
        `${agent.requests} req`,
        money(agent.cost),
      ],
    });
  }
  const most = agents.reduce<AgentView | null>((best, agent) => (best === null || agent.generations > best.generations ? agent : best), null);
  const rows: Row[] = cards.map((card) => ({ id: card.id, cells: card.words }));
  return { run: view.run.id, at: tree.at, cards, folded: folds, most: most?.agent.id ?? null, shown: [{ table: CARDS, rows }] };
}

/** What the page shows of each card for a reader, as a flow reads it with `READER`. */
export interface Heard {
  id: string;
  level: number;
  setsize: number;
  posinset: number;
  expanded: boolean | null;
  label: string;
}

/** The script that reads what a reader hears of each card drawn, in the order of the page. */
export const READER = `[...document.querySelectorAll(".canvas [role=treeitem]")].map((card) => ({
  id: card.dataset.card,
  level: Number(card.getAttribute("aria-level")),
  setsize: Number(card.getAttribute("aria-setsize")),
  posinset: Number(card.getAttribute("aria-posinset")),
  expanded: card.hasAttribute("aria-expanded") ? card.getAttribute("aria-expanded") === "true" : null,
  label: card.getAttribute("aria-label"),
}))`;

/** What a reader has to hear of each card of `expected`. */
export function heard(expected: Expected): Heard[] {
  return expected.cards.map(({ id, level, setsize, posinset, expanded, label }) => ({ id, level, setsize, posinset, expanded, label }));
}

/** The runs of the list, each by its id, its name, its project and its state. */
export const RUNS: Table = { name: "runs", rows: ".picker li", cells: "a, span", id: "data-id" };

/** The list of runs that the graph shows with every project, or with `project` chosen: the live
 * runs, then the ended runs of the first page of fifty, newest first, as the API gives each, which
 * narrows them to the chosen project and its subtree. */
export async function runs(server: Pick<Server, "ask">, project: string | null = null): Promise<Shown[]> {
  const rowsOf = (page: { items: RunView[] }): Row[] =>
    page.items.map((view) => ({ id: view.run.id, cells: [view.run.name, view.project_path, runState(view).words] }));
  const narrowed = project === null ? "" : `&project=${encodeURIComponent(project)}`;
  const live = (await server.ask(`/v1/runs?ended=false${narrowed}`)) as { items: RunView[] };
  const ended = (await server.ask(`/v1/runs?ended=true&limit=50${narrowed}`)) as { items: RunView[] };
  return [{ table: RUNS, rows: [...rowsOf(live), ...rowsOf(ended)] }];
}

/** What find matched of the text: the cards in the order of the tree, and the count in words. */
export interface Found {
  cards: string[];
  said: string;
}

/** What find matches of `text` in `every`, the cards of a run drawn with no fold. */
export function finds(every: Expected, text: string): Found {
  const wordsIn = (words: readonly string[]): string[] => words.flatMap((word) => word.toLowerCase().split(/\s+/)).filter((word) => word !== "");
  const asked = wordsIn([text]);
  const agents = every.cards.slice(1);
  if (asked.length === 0) return { cards: [], said: "" };
  const cards = agents.filter((card) => {
    const own = wordsIn(card.find);
    return asked.every((word) => own.some((one) => one.includes(word)));
  });
  return { cards: cards.map((card) => card.id), said: `${cards.length} of ${count(agents.length, "card")}` };
}

/** The table of the generations of the open card, a row for each session. */
export const GENERATIONS: Table = { name: "generations", rows: ".inside-card .timeline tbody tr", cells: "th, td", id: "data-id" };

/** One bar of the timeline, as the eye sees it. */
export interface Bar {
  generation: string;
  rotated: boolean;
  live: boolean;
}

/** The script that reads the bars of the timeline of the open card, in the order of the page. */
export const BARS = `[...document.querySelectorAll(".inside-card .timeline .track .bar")].map((bar) => ({
  generation: bar.textContent.trim(),
  rotated: bar.classList.contains("rotated"),
  live: bar.classList.contains("bar-live"),
}))`;

/** What the open card of `agent` shows of its sessions. */
export interface Timeline {
  agent: string;
  name: string;
  /** The cost of the agent, as its card says it. */
  cost: string;
  /** How many of its sessions began by a rotation. */
  rotations: number;
  bars: Bar[];
  shown: Shown[];
}

/** What the open card of `agent` in `run` shows of its sessions on the server now. */
export async function timeline(server: Pick<Server, "ask">, run: string, agent: string): Promise<Timeline> {
  const tree = (await server.ask(`/v1/runs/${encodeURIComponent(run)}/tree`)) as RunTreeOne;
  const nodes = ((await server.ask("/v1/nodes")) as { items: NodeView[] }).items;
  const accounts = ((await server.ask("/v1/accounts")) as { items: AccountView[] }).items;
  const { zone } = (await server.ask("/v1/installation")) as { zone: string };
  const now = Date.parse(tree.at);
  const view = tree.item.agents.find((one) => one.agent.id === agent);
  if (view === undefined) throw new Error(`no agent ${agent} in the run ${run}`);
  const own = tree.item.sessions.filter((one) => one.session.agent === agent).sort((a, b) => a.session.generation - b.session.generation);
  const when = (time: number): string => (dayOf(time, zone) === dayOf(now, zone) ? timeOfDay(time, zone) : head(time, zone).replace(/\s+/g, " "));
  const rows: Row[] = own.map((one, index) => {
    const start = Date.parse(one.session.started_at);
    const end = one.session.end ?? null;
    const placement = one.session.placement;
    return {
      id: one.session.id,
      cells: [
        `g${one.session.generation}`,
        when(start),
        end === null ? "live" : when(Date.parse(end.at)),
        span((end === null ? now : Date.parse(end.at)) - start),
        one.session.rotation ?? (index === 0 ? "first" : "continued"),
        end === null ? "" : end.cause.kind,
        placement.kind === "chosen" ? placement.tier : (placement.model ?? ""),
        placement.account == null ? "" : accountName(accounts, placement.account),
        nodes.find((node) => node.node === placement.node)?.name ?? "",
        `${one.compactions}`,
        one.context?.share == null ? "" : `ctx ${percent(one.context.share)}`,
        `${one.requests} req`,
        money(one.cost),
      ],
    };
  });
  return {
    agent,
    name: view.agent.name,
    cost: money(view.cost),
    rotations: own.filter((one) => one.session.rotation != null).length,
    bars: own.map((one) => ({ generation: `g${one.session.generation}`, rotated: one.session.rotation != null, live: one.session.end == null })),
    shown: [{ table: GENERATIONS, rows }],
  };
}

/** Whether `run` lies outside the project `chosen` and its subtree, by the paths of the tree of
 * projects. */
export async function outside(server: Pick<Server, "ask">, run: string, chosen: string): Promise<boolean> {
  const tree = (await server.ask(`/v1/runs/${encodeURIComponent(run)}/tree`)) as RunTreeOne;
  const projects = ((await server.ask("/v1/projects")) as { items: { path: string; project: { id: string } }[] }).items;
  const path = projects.find((one) => one.project.id === chosen)?.path;
  if (path === undefined) throw new Error(`no project ${chosen}`);
  const own = tree.item.run.project_path;
  return own !== path && !own.startsWith(`${path}/`);
}
