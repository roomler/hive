// Trees of runs made for the tests of the tree and the layout: answers of `runs.tree` of a given
// shape, and trees of every shape drawn from a seed, so that a rule of the layout is held over many
// trees and a failure names the seed that broke it. The names are invented.

import type { AgentView, RunTree, RunTreeOne, RunView, SessionView } from "../../src/api/generated.ts";
import { fixtures } from "../kit/record.ts";

/** One agent of a shape: the index of its parent in the list, or `null`, how many generations it
 * had, whether it ended, and whether its current session waits for the person. A parent comes
 * before its children in the list. */
export interface ShapeAgent {
  parent: number | null;
  generations: number;
  ended: boolean;
  waits?: boolean;
}

/** A shape of a tree. */
export interface Shape {
  agents: ShapeAgent[];
  /** Whether the run ended. */
  ended: boolean;
}

/** A generator of numbers in [0, 1) from a seed (mulberry32), the same numbers for the same seed on
 * every system. */
export function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
  };
}

/** A tree of `cards` agents drawn from a seed, at most `depth` levels deep. */
export function drawnShape(seed: number, cards: number, depth: number): Shape {
  const next = seeded(seed);
  const levels: number[] = [];
  const agents: ShapeAgent[] = [];
  for (let index = 0; index < cards; index += 1) {
    const candidates = agents.map((_, at) => at).filter((at) => levels[at]! < depth);
    const parent = index === 0 || next() < 0.15 || candidates.length === 0 ? null : candidates[Math.floor(next() * candidates.length)]!;
    levels.push(parent === null ? 1 : levels[parent]! + 1);
    agents.push({ parent, generations: 1 + Math.floor(next() * next() * 12), ended: next() < 0.6, waits: next() < 0.05 });
  }
  return { agents, ended: next() < 0.3 };
}

/** The run of forty cards that the ticket names, live: a coordinator, three leads under it, a
 * worker of ten generations, a finished subtree of seven, and workers of one generation, three
 * levels deep. */
export function fortyCards(): Shape {
  const agents: ShapeAgent[] = [{ parent: null, generations: 1, ended: false }];
  for (let lead = 0; lead < 3; lead += 1) agents.push({ parent: 0, generations: 1, ended: lead === 2 });
  agents.push({ parent: 1, generations: 10, ended: false });
  for (let worker = 0; worker < 6; worker += 1) agents.push({ parent: 3, generations: 1, ended: true });
  while (agents.length < 40) agents.push({ parent: 1 + (agents.length % 2), generations: 1 + (agents.length % 3), ended: agents.length % 4 === 0 });
  return { agents, ended: false };
}

const START = Date.parse("2026-03-02T09:00:00Z");

/** The id of the agent at `index` of a shape. */
export function agentId(index: number): string {
  return `a${String(index + 1).padStart(3, "0")}`;
}

/** An answer of `runs.tree` of a shape: the agents in the order of the tree, siblings by their
 * start, which is the order of their indexes; their figures made from their index alone. */
export function answerOf(shape: Shape, run = "r1"): RunTree {
  const children = new Map<number | null, number[]>();
  shape.agents.forEach((agent, index) => children.set(agent.parent, [...(children.get(agent.parent) ?? []), index]));
  const order: number[] = [];
  const visit = (index: number): void => {
    order.push(index);
    for (const child of children.get(index) ?? []) visit(child);
  };
  for (const root of children.get(null) ?? []) visit(root);
  const at = (index: number): string => new Date(START + index * 60_000).toISOString();
  const sessions: SessionView[] = [];
  const agents: AgentView[] = order.map((index) => {
    const shaped = shape.agents[index]!;
    const id = agentId(index);
    const current = shaped.ended ? null : `${id}-g${shaped.generations}`;
    for (let generation = 1; generation <= shaped.generations; generation += 1) {
      const last = generation === shaped.generations;
      sessions.push({
        compactions: 0,
        cost: { money: 1, unpriced: 0 },
        project: "p1",
        requests: 1,
        run,
        session: {
          agent: id,
          generation,
          id: `${id}-g${generation}`,
          placement: { node: "n1", account: { provider: "acme", name: "main" } },
          started_at: at(index),
          end: last && !shaped.ended ? null : { at: at(index), reason: "rotated" },
          rotation: generation === 1 ? null : "context",
        },
        since: at(index),
        state: last && !shaped.ended ? (shaped.waits === true ? "waiting" : "running") : "ended",
        tokens: {},
      } as unknown as SessionView);
    }
    return {
      agent: {
        id,
        name: `agent-${index + 1}`,
        hosting: "own_session",
        parent: shaped.parent === null ? null : agentId(shaped.parent),
        run,
        end: shaped.ended ? { at: at(index + 1), outcome: "done" } : null,
      },
      cost: { money: index + 1, unpriced: index % 3 },
      current,
      generations: shaped.generations,
      project: "p1",
      requests: index + 1,
      started_at: at(index),
      time: { model: 0, tools: 0, waiting: 0 },
      tokens: {},
    } as unknown as AgentView;
  });
  const view = {
    agent_time: 0,
    agents: agents.length,
    cost: { money: 0, unpriced: 0 },
    duration: 0,
    needs_you: 0,
    project_path: "acme/app",
    requests: 0,
    run: {
      id: run,
      name: "nightly-docs",
      owner: "u1",
      project: "p1",
      started_at: at(0),
      started_by: { kind: "person", id: "u1" },
      trigger: "manual",
      end: shape.ended ? { at: at(shape.agents.length + 1), outcome: "met" } : null,
    },
  } as unknown as RunView;
  return { run: view, agents, sessions };
}

/** The tree of the run of ep-7 at its last checkpoint, as the mock answered it. */
export function ep7(): RunTree {
  const answer = fixtures("ep-7", 10789).find((one) => !one.narrowed && /^\/v1\/runs\/[^/]+\/tree$/.test(one.asked));
  if (answer === undefined) throw new Error("the fixture of ep-7 holds no tree");
  return (answer.answer as RunTreeOne).item;
}
