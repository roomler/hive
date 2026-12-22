// The tree of cards of one run, from one answer of `GET /v1/runs/{run}/tree` and the cards of
// other kinds: which card stands under which, in what order, which subtrees fold, and what a
// subtree adds up to.
//
// - **The order is the API's.** The agents come in the order of the tree, a parent before its
//   children and siblings by their start, and each names its parent, so the page builds the tree
//   from the list and never orders the agents again. A card of another kind stands among its
//   siblings by its time: before the first sibling agent that started after it. The card number
//   of an agent is its place in the API's order, from 1, as the Cockpit numbers it (B17).
// - **An agent whose parent is not in the answer** stands under the run, and its card says so.
// - **The page makes no figure of its own.** From one answer it groups, counts the items of, and
//   adds the figures of, and nothing else: a card with agents under it shows how many agents it and
//   its subtree are, itself among them, the sum of their cost, marked where requests of unknown
//   cost are among them, the state of the most urgent of them, and how many of them wait for the
//   person. A card of another kind is no agent, so an agent with such cards alone under it shows no
//   such line. Time does not add up along the tree (`docs/concepts/run.md`, Durations), so no
//   duration of a subtree is made. It reads no event.
// - **What folds.** When a run is first drawn, the subtree of an agent folds where every agent in
//   it has ended, it has at least one child, and the run is live or holds more than
//   `UNFOLDED_MOST` cards. The run card never folds, and neither does a card directly under it. A
//   subtree that ends while the run is drawn stays as it is, so that no live update folds what the
//   person reads; the person folds and opens any subtree by the button of its card.

import type { AgentView, CostSum, RunTree, RunView, SessionView } from "../../../api/generated.ts";
import { waitsForPerson } from "../../../shell/words.ts";

/** A run with more cards than this folds its finished subtrees when it is first drawn, live or
 * ended. */
export const UNFOLDED_MOST = 40;

/** The state of a subtree, the most urgent first: a session in it waits for the person, an agent
 * in it runs, or every agent in it has ended. */
export type SubtreeState = "needs" | "running" | "ended";

/** What a card and its subtree add up to, from one answer: every figure counts the card itself. */
export interface Subtree {
  /** The card, where it is of an agent, and every agent under it. */
  agents: number;
  /** The cost of the card and of every agent under it. */
  cost: CostSum;
  /** The state of the most urgent of them. */
  state: SubtreeState;
  /** How many of them wait for the person. */
  waits: number;
}

/** What the tree needs of a card of another kind (`OtherCard` of `../kinds.ts`). */
export interface Placed {
  id: string;
  /** The agent that it stands under, or `null` for the run. */
  parent: string | null;
  /** Its start, which places it among its siblings. */
  at: string;
  ended: boolean;
}

/** One card of the tree. */
export interface CardNode {
  /** The agent's id, or the id of a card of another kind. */
  id: string;
  kind: "agent" | "other";
  /** The card number of an agent, its place in the API's order from 1, and `null` for a card of
   * another kind. */
  number: number | null;
  /** The card that it stands under, or `null` for the run. */
  parent: string | null;
  /** Whether it names a parent that the answer does not hold. */
  orphan: boolean;
  /** 1 for a card under the run. */
  depth: number;
  /** The cards under it, in the order of the tree. */
  children: string[];
  /** Whether it has ended. */
  ended: boolean;
  subtree: Subtree;
}

/** The tree of cards of one run. */
export interface CardTree {
  run: RunView;
  cards: Map<string, CardNode>;
  /** The cards under the run, in the order of the tree. */
  roots: string[];
  /** Every card in the order of the tree: a card, then its subtree, then its next sibling. */
  order: string[];
}

/** The state of one agent: whether its current session waits for the person, or it runs. */
function stateOf(view: AgentView, sessions: readonly SessionView[]): SubtreeState {
  if (view.agent.end != null) return "ended";
  const current = view.current == null ? undefined : sessions.find((session) => session.session.id === view.current);
  return current !== undefined && waitsForPerson(current) ? "needs" : "running";
}

const URGENCY: Record<SubtreeState, number> = { needs: 2, running: 1, ended: 0 };

/** The children of one parent: its agents in the API's order, and the cards of other kinds each
 * before the first agent that started after it, those of one time by their ids. */
function siblings(agents: readonly AgentView[], others: readonly Placed[]): string[] {
  const waiting = [...others].sort((a, b) => Date.parse(a.at) - Date.parse(b.at) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const ids: string[] = [];
  for (const view of agents) {
    const start = view.started_at == null ? null : Date.parse(view.started_at);
    while (start !== null && waiting.length > 0 && Date.parse(waiting[0]!.at) < start) ids.push(waiting.shift()!.id);
    ids.push(view.agent.id);
  }
  ids.push(...waiting.map((other) => other.id));
  return ids;
}

/** The tree of one answer and the cards of other kinds of the same run. */
export function treeOf(tree: RunTree, others: readonly Placed[]): CardTree {
  const views = new Map(tree.agents.map((view) => [view.agent.id as string, view]));
  const parentOf = (named: string | null | undefined): string | null => (named != null && views.has(named) ? named : null);
  const agentsUnder = new Map<string | null, AgentView[]>();
  const othersUnder = new Map<string | null, Placed[]>();
  for (const view of tree.agents) {
    const parent = parentOf(view.agent.parent);
    agentsUnder.set(parent, [...(agentsUnder.get(parent) ?? []), view]);
  }
  for (const other of others) {
    const parent = parentOf(other.parent);
    othersUnder.set(parent, [...(othersUnder.get(parent) ?? []), other]);
  }
  const childrenOf = (parent: string | null): string[] => siblings(agentsUnder.get(parent) ?? [], othersUnder.get(parent) ?? []);
  const cards = new Map<string, CardNode>();
  const order: string[] = [];
  const number = new Map(tree.agents.map((view, index) => [view.agent.id as string, index + 1]));
  const otherOf = new Map(others.map((other) => [other.id, other]));
  /** Builds the card `id` at `depth` and its subtree, and gives the card. */
  const build = (id: string, parent: string | null, depth: number): CardNode => {
    order.push(id);
    const view = views.get(id);
    const children = view === undefined ? [] : childrenOf(id);
    const nodes = children.map((child) => build(child, id, depth + 1));
    const state = view === undefined ? (otherOf.get(id)?.ended === false ? "running" : "ended") : stateOf(view, tree.sessions);
    const own: Subtree =
      view === undefined ? { agents: 0, cost: { money: 0, unpriced: 0 }, state, waits: 0 } : { agents: 1, cost: view.cost, state, waits: state === "needs" ? 1 : 0 };
    const subtree = nodes.reduce<Subtree>(
      (sum, node) => ({
        agents: sum.agents + node.subtree.agents,
        cost: { money: sum.cost.money + node.subtree.cost.money, unpriced: sum.cost.unpriced + node.subtree.cost.unpriced },
        state: URGENCY[node.subtree.state] > URGENCY[sum.state] ? node.subtree.state : sum.state,
        waits: sum.waits + node.subtree.waits,
      }),
      own,
    );
    const named = view === undefined ? otherOf.get(id)?.parent : view.agent.parent;
    const node: CardNode = {
      id,
      kind: view === undefined ? "other" : "agent",
      number: number.get(id) ?? null,
      parent,
      orphan: named != null && parent === null,
      depth,
      children,
      ended: view === undefined ? otherOf.get(id)?.ended !== false : view.agent.end != null,
      subtree,
    };
    cards.set(id, node);
    return node;
  };
  const roots = childrenOf(null);
  for (const root of roots) build(root, null, 1);
  return { run: tree.run, cards, roots, order };
}

/** The subtrees that fold when the run is first drawn: of every agent that has children, whose
 * subtree has ended, where the run is live or holds more than `UNFOLDED_MOST` cards. A card
 * directly under the run never folds by itself. A folded card under a folded card is left out,
 * since the one above hides it. */
export function foldedAtFirst(tree: CardTree): Set<string> {
  const folded = new Set<string>();
  const live = tree.run.run.end == null;
  if (!live && tree.order.length <= UNFOLDED_MOST) return folded;
  for (const id of tree.order) {
    const card = tree.cards.get(id)!;
    if (card.kind !== "agent" || card.depth === 1 || card.children.length === 0 || card.subtree.state !== "ended") continue;
    if (above(tree, id).some((one) => folded.has(one))) continue;
    folded.add(id);
  }
  return folded;
}

/** The cards that are drawn, in the order of the tree: every card that no folded card stands
 * above. A folded card itself is drawn. */
export function shown(tree: CardTree, folded: ReadonlySet<string>): string[] {
  const hidden = new Set<string>();
  const ids: string[] = [];
  for (const id of tree.order) {
    const card = tree.cards.get(id)!;
    if (card.parent !== null && (hidden.has(card.parent) || folded.has(card.parent))) {
      hidden.add(id);
      continue;
    }
    ids.push(id);
  }
  return ids;
}

/** The cards above a card, from the root down, which find opens where it goes to a card in a
 * folded subtree. */
export function above(tree: CardTree, card: string): string[] {
  const ids: string[] = [];
  let parent = tree.cards.get(card)?.parent ?? null;
  while (parent !== null) {
    ids.unshift(parent);
    parent = tree.cards.get(parent)?.parent ?? null;
  }
  return ids;
}
