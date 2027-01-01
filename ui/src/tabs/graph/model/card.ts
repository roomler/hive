// The words of the run card and of an agent card: a pure function of one answer of the tree, the
// names of the nodes and the accounts, and the time of that answer. Every figure is one that the
// API gives, written by the words of the shell (`../../../shell/words.ts`), the same as the
// Cockpit writes it in its row of the agent, with the figures of its subtree from `./tree.ts`
// beside them.
//
// | Line of the card (`docs/concepts/run.md`) | Words |
// |---|---|
// | identity | `#3`, the name, the role or what the harness reported |
// | placement | on two lines: the harness, or `in-session`, and the tier, or the model where the placement was observed; the account and the node, each by its name |
// | session | `g10`; `warm 38m` or `cold`, or nothing where no request wrote a cache; `ctx 41%`, or nothing where the window is not known |
// | work | the state: `done`, `running`, `WAITING 12m`, `no session`; the tasks `4/6`; `own session` |
// | totals | the time, `2h31m`, and its parts `model 1h12m`, `tools 22m`, `waiting 57m`, or where the time of the tools is not known `tools not known` and `other 1h19m`; `141 req`; the cost |
// | in all | where it has agents under it, what it and they add up to: `8 agents in all`, itself among them, their cost, `$54.49`, or `$54.49+` where requests of unknown cost are among them, and the most urgent state: `1 needs you`, `running` or `all ended` |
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
// agents under it has a line of what it and its subtree add up to, folded or not, made from the
// same answer (`./tree.ts`). The line counts the card itself, as its cost and its state do, so
// where a single card stands under the run, that card says the agents and the cost of the run, and a
// folded card hides one agent fewer than it says. The line is narrow, so on it alone a sum with
// requests of unknown cost is `$54.49+`, and its words for a reader and its title say `at least
// $54.49, 3 requests unpriced`; the card's own cost is the shell's, `$0.51 +1 unpriced`. Where one
// waits for the person the line says how many do, since the state of a group would read as if all of
// it waited, and the line of the state above says whether the card itself is one. Time does not roll
// up, so the line holds no duration.

import type { AccountView, AgentView, NodeView, RunTree, RunView } from "../../../api/generated.ts";
import { accountName, agentState, cacheWords, money, percent, type RunTone, runState, span, type StateInk } from "../../../shell/words.ts";
import { INDENTED_DEPTH_MOST } from "../layout/sizes.ts";
import type { Strip } from "./strip.ts";
import type { CardNode, Subtree } from "./tree.ts";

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

/** What a card and its subtree add up to. */
export interface InAllWords {
  /** `8`, how many agents they are, the card itself among them. */
  agents: string;
  /** `agents in all`, the words after the number, which alone of the line are cut for room. */
  counted: string;
  /** The cost of the card and its subtree: `$54.49`, or `$54.49+` where it holds requests of
   * unknown cost. */
  cost: string;
  /** Where it holds requests of unknown cost, what `cost` stands for: `at least $54.49, 3 requests
   * unpriced`. */
  atLeast: string | null;
  /** The state of the most urgent of them: `1 needs you`, `running` or `all ended`. */
  state: string;
  /** The whole line, for its title: `40 agents in all, at least $54.49, 3 requests unpriced, 1 needs
   * you`. */
  whole: string;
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
  /** `model 1h12m`, `tools 22m`, `waiting 57m`, or `tools not known` and `other 57m`. */
  model: string;
  tools: string;
  waiting: string;
  requests: string;
  cost: string;
  /** Where its parent is not in the answer: the words that say so. */
  orphan: string | null;
  /** Its level where it stands deeper than the indent goes: `level 9`. */
  level: string | null;
  /** Where it has agents under it, what it and its subtree add up to. */
  inAll: InAllWords | null;
}

/** The words of a count of a thing, `1 agent` or `7 agents`: the one home of the plural of the graph's
 * words. */
export function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}

/** The words of the state of a card and its subtree, the most urgent of its agents, with how many of
 * them wait for the person: `1 needs you`, `2 need you`. */
function inAllState(subtree: Subtree): string {
  if (subtree.state === "needs") return subtree.waits === 1 ? "1 needs you" : `${subtree.waits} need you`;
  return subtree.state === "running" ? "running" : "all ended";
}

/** The words of what a card and its subtree add up to, two agents or more. */
function inAllOf(subtree: Subtree): InAllWords {
  const { unpriced } = subtree.cost;
  const priced = money({ money: subtree.cost.money, unpriced: 0 });
  const atLeast = unpriced === 0 ? null : `at least ${priced}, ${count(unpriced, "request")} unpriced`;
  const agents = `${subtree.agents}`;
  const counted = "agents in all";
  const state = inAllState(subtree);
  return { agents, counted, cost: atLeast === null ? priced : `${priced}+`, atLeast, state, whole: `${agents} ${counted}, ${atLeast ?? priced}, ${state}` };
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
export function agentCardOf(tree: RunTree, view: AgentView, node: CardNode, names: Names, at: string): AgentCardWords {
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
    // Where the time of its tools is not known, what is left is neither tools nor waiting.
    tools: view.time.tools_unknown === true ? "tools not known" : `tools ${span(view.time.tools)}`,
    waiting: `${view.time.tools_unknown === true ? "other" : "waiting"} ${span(view.time.waiting)}`,
    requests: `${view.requests} req`,
    cost: money(view.cost),
    orphan: node.orphan ? "started by an agent that is not in this answer" : null,
    level: node.depth > INDENTED_DEPTH_MOST ? `level ${node.depth}` : null,
    // A card with cards of another kind alone under it adds up nothing but itself.
    inAll: node.subtree.agents > 1 ? inAllOf(node.subtree) : null,
  };
}

/** The words of a card that find searches, in the order of the card, the words of its strip where
 * it shows one (`./strip.ts`) among them. */
export function wordsOf(card: AgentCardWords, strip: Strip | null): string[] {
  return [
    card.number,
    card.name,
    card.role,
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
    card.hosting,
    card.duration,
    card.requests,
    card.cost,
  ].filter((word) => word !== "");
}
