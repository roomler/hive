// The words of the run card and of an agent card: a pure function of one answer of the tree, the
// names of the nodes and the accounts, and the time of that answer. Every figure is one that the
// API gives, written by the words of the shell (`../../../shell/words.ts`), the same as the
// Cockpit writes it in its row of the agent, with the figures of its subtree from `./tree.ts`
// beside them.
//
// | Line of the card (`docs/concepts/run.md`) | Words |
// |---|---|
// | identity | `#3`, the name, the role or what the harness reported, `own session` or `in-session` |
// | placement | the harness, or `in-session`; the tier, or the model where the placement was observed; the account by its name; the node by its name |
// | session | `g10`; `warm 38m` or `cold`, or nothing where no request wrote a cache; `ctx 41%`, or nothing where the window is not known |
// | work | the state: `done`, `running`, `WAITING 12m`, `no session`; the tasks `4/6` |
// | totals | the time, `2h31m`, and its parts `model 1h12m`, `tools 22m`, `waiting 57m`; `141 req`; the cost |
// | below | where it has children: `7 agents below`, their cost with its own, the most urgent state |
//
// The run card says the run's name, its project, its trigger, its shape and its ticket, its state,
// its run time beside its agent time (`3h12m`, `7h40m of agent time`), its requests, its agents,
// its tasks and its cost.
//
// Every figure is the API's at the `at` of the answer: the page asks the tree again at each whole
// minute of the daemon's time while the run is live (`../follow.ts`), and moves no figure by a
// clock of its own. A countdown of a cache counts from that `at`.
//
// Cost and state roll up from each card to its parent (`docs/concepts/run.md`): every card with
// children has a line of what its subtree adds up to, folded or not, made from the same answer
// (`./tree.ts`). Time does not roll up, so that line holds no duration.

import type { AccountView, AgentView, NodeView, RunTree, RunView } from "../../../api/generated.ts";
import { accountName, agentState, cacheWords, money, percent, type RunTone, runState, span, type StateInk } from "../../../shell/words.ts";
import { INDENTED_DEPTH_MOST } from "../layout/sizes.ts";
import type { Strip } from "./strip.ts";
import type { CardNode, SubtreeState } from "./tree.ts";

/** The names that a card shows in the place of ids. */
export interface Names {
  nodes: readonly NodeView[];
  accounts: readonly AccountView[];
}

/** The run card. */
export interface RunCardWords {
  id: string;
  name: string;
  project: string;
  /** `person`, `schedule`, `loop`, `ticket` or `run`. */
  trigger: string;
  /** `one agent`, `swarm feature-delivery`, `workflow episode`, or nothing where none is named. */
  shape: string;
  /** `#214`, or nothing. */
  ticket: string;
  state: string;
  tone: RunTone;
  /** From the trigger to the outcome, or to the time of the answer, as the API gives it. */
  duration: string;
  /** `7h40m of agent time`. */
  agentTime: string;
  requests: string;
  /** `16 agents`. */
  agents: string;
  /** `4/6`, or nothing. */
  tasks: string;
  cost: string;
}

/** What the subtree under a card adds up to. */
export interface BelowWords {
  /** `7 agents below`. */
  agents: string;
  /** The cost of the card and its subtree. */
  cost: string;
  /** The state of the most urgent of them. */
  state: string;
}

/** An agent card. */
export interface AgentCardWords {
  id: string;
  /** `#3`. */
  number: string;
  name: string;
  role: string;
  /** `own session` or `in-session`. */
  hosting: string;
  harness: string;
  tier: string;
  account: string;
  node: string;
  /** `g10`, or nothing for a worker in its parent's session. */
  generation: string;
  cache: string | null;
  context: string | null;
  state: string;
  ink: StateInk;
  /** `4/6`, or nothing. */
  tasks: string;
  duration: string;
  /** `model 1h12m`, `tools 22m`, `waiting 57m`. */
  model: string;
  tools: string;
  waiting: string;
  requests: string;
  cost: string;
  /** Where its parent is not in the answer: the words that say so. */
  orphan: string | null;
  /** Its level where it stands deeper than the indent goes: `level 9`. */
  level: string | null;
  /** Where it has children, what its subtree adds up to. */
  below: BelowWords | null;
  /** Whether its subtree is folded. */
  folded: boolean;
}

/** The words of the state of a subtree, the most urgent of its agents. */
export const SUBTREE_WORDS: Record<SubtreeState, string> = { needs: "needs you", running: "running", ended: "all ended" };

/** The words of a count of a thing, `1 agent` or `7 agents`: the one home of the plural of the graph's
 * words. */
export function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}

/** The run card of a tree, its times in `zone`, the zone of the installation: a run opened around
 * a session started by hand reads as quiet, with the time of its close (`runState`). */
export function runCardOf(view: RunView, zone: string): RunCardWords {
  const run = view.run;
  const shape = run.shape ?? null;
  const state = runState(view, zone);
  return {
    id: run.id,
    name: run.name,
    project: view.project_path,
    trigger: run.trigger,
    shape: shape === null ? "" : shape.kind === "one_agent" ? "one agent" : shape.kind === "swarm" ? `swarm ${shape.swarm}` : `workflow ${shape.workflow}`,
    ticket: run.ticket == null ? "" : `#${run.ticket}`,
    state: state.words,
    tone: state.tone,
    duration: span(view.duration),
    agentTime: `${span(view.agent_time)} of agent time`,
    requests: `${view.requests} req`,
    agents: count(view.agents, "agent"),
    tasks: view.tasks == null ? "" : `${view.tasks.done}/${view.tasks.of}`,
    cost: money(view.cost),
  };
}

/** The card of an agent of a tree, at the time of its answer `at`. */
export function agentCardOf(tree: RunTree, view: AgentView, node: CardNode, names: Names, at: string, folded: boolean): AgentCardWords {
  const now = Date.parse(at);
  const own = view.agent.hosting === "own_session";
  const session = tree.sessions.find((one) => one.session.id === view.current) ?? null;
  const placement = session?.session.placement ?? null;
  // No clock of a cache says that no request of the session wrote one, not that none read one: the
  // card says nothing of a cache then, as the Cockpit's row (B16, D23).
  const cache = !own || session?.cache == null ? null : cacheWords(session.cache, now, "warm ");
  const share = own ? (session?.context?.share ?? null) : null;
  const state = agentState(view.agent.end?.outcome ?? null, session, now);
  const role = view.agent.role ?? null;
  return {
    id: view.agent.id,
    number: `#${node.number ?? 0}`,
    name: view.agent.name,
    role: role === null ? "" : role.kind === "role" ? role.role : role.name,
    hosting: own ? "own session" : "in-session",
    harness: own ? (placement?.harness ?? "") : "in-session",
    tier: placement === null ? "" : placement.kind === "chosen" ? placement.tier : (placement.model ?? ""),
    account: placement?.account == null ? "" : accountName(names.accounts, placement.account),
    node: placement === null ? "" : (names.nodes.find((one) => one.node === placement.node)?.name ?? ""),
    generation: own && view.generations > 0 ? `g${view.generations}` : "",
    cache,
    context: share === null ? null : `ctx ${percent(share)}`,
    state: state.words,
    ink: state.ink,
    tasks: view.tasks == null ? "" : `${view.tasks.done}/${view.tasks.of}`,
    duration: span(view.time.total),
    model: `model ${span(view.time.model)}`,
    tools: `tools ${span(view.time.tools)}`,
    waiting: `waiting ${span(view.time.waiting)}`,
    requests: `${view.requests} req`,
    cost: money(view.cost),
    orphan: node.orphan ? "started by an agent that is not in this answer" : null,
    level: node.depth > INDENTED_DEPTH_MOST ? `level ${node.depth}` : null,
    below:
      node.children.length === 0
        ? null
        : { agents: `${count(node.subtree.agents, "agent")} below`, cost: money(node.subtree.cost), state: SUBTREE_WORDS[node.subtree.state] },
    folded,
  };
}

/** The words of a card that find searches, in the order of the card, the words of its strip where
 * it shows one (`./strip.ts`) among them. */
export function wordsOf(card: AgentCardWords, strip: Strip | null): string[] {
  return [
    card.number,
    card.name,
    card.role,
    card.hosting,
    card.harness,
    card.tier,
    card.account,
    card.node,
    card.generation,
    card.cache ?? "",
    card.context ?? "",
    strip?.said ?? "",
    card.state,
    card.tasks,
    card.duration,
    card.requests,
    card.cost,
  ].filter((word) => word !== "");
}
