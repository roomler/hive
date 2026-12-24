// Answers of the API made in the test, for the tests of what the graph asks and when: a run `r1` of
// project `p1` with two agents, its lists, its findings, and what is inside a card. Each answer bears a cursor of
// its own, `c1`, `c2` and so on in the order in which they are asked, so that a test reads which
// answer a load holds as its oldest. The names are invented.

import { Api, type Send } from "../../src/api/client.ts";
import { EMPTY_FROM } from "../../src/api/empty.ts";

/** What the made answers say. */
export interface Made {
  /** The `narrowed` of a narrowed answer: the chosen projects with their subtrees. */
  narrowed?: string[];
  /** The end of the run, where it ended. */
  ended?: string;
  /** The `next` of the list of runs: more runs than it holds. */
  next?: string;
  /** The `left_out` of the list of runs: how many empty runs it left out. */
  leftOut?: number;
  /** The revision of the API that the installation names: that of the parameter `empty` where it names
   * none. */
  revision?: number;
  /** The `quiet_since` and the `closes_at` of a run opened around a session started by hand. */
  quiet?: { since: string; closes: string };
  /** The findings about the run, newest first: none where it names none. */
  findings?: unknown[];
}

/** The counter of the cursors given. */
export interface Counter {
  next: number;
}

/** The answer to a target, by its path. */
export type Answer = (target: string, cursor: string) => unknown;

const RUN_VIEW = (made: Made) => ({
  agent_time: 0,
  agents: 2,
  cost: { money: 0, unpriced: 0 },
  duration: 0,
  needs_you: 0,
  project_path: "acme/app",
  quiet_since: made.quiet?.since ?? null,
  closes_at: made.quiet?.closes ?? null,
  requests: 0,
  run: {
    id: "r1",
    name: "nightly-docs",
    owner: "u1",
    project: "p1",
    started_at: "2026-03-02T09:00:00Z",
    started_by: { kind: "person", id: "u1" },
    trigger: "manual",
    end: made.ended === undefined ? null : { at: made.ended, outcome: "succeeded" },
  },
});

const AGENT = (id: string, parent: string | null) => ({
  agent: { id, name: `worker-${id}`, hosting: "own_session", parent, run: "r1" },
  cost: { money: 0, unpriced: 0 },
  generations: 1,
  project: "p1",
  requests: 0,
  time: { model: 0, tools: 0, total: 0, waiting: 0 },
  tokens: { input: 0, output: 0, cache_read: 0, cache_write: [] },
});

/** The answers of one run. */
export function made(made: Made = {}): Answer {
  return (target, cursor) => {
    const at = "2026-03-02T10:00:30Z";
    const path = target.split("?")[0];
    const narrowed = target.includes("project=") ? (made.narrowed ?? null) : null;
    const page = (items: unknown[], next: string | null = null) => ({ at, cursor, items, narrowed, next });
    if (path === "/v1/installation") return { zone: "UTC", api: { major: 1, revision: made.revision ?? EMPTY_FROM } };
    if (path === "/v1/runs") return { ...page([RUN_VIEW(made)], made.next ?? null), ...(target.includes("empty=false") ? { left_out: made.leftOut ?? 0 } : {}) };
    if (path === "/v1/runs/r1/tree") return { at, cursor, item: { run: RUN_VIEW(made), agents: [AGENT("a1", null), AGENT("a2", "a1")], sessions: [] } };
    if (path === "/v1/nodes" || path === "/v1/accounts" || path === "/v1/events") return page([]);
    if (path === "/v1/findings") return page(made.findings ?? []);
    if (path?.startsWith("/v1/agents/")) return { at, cursor, item: { tools: [] } };
    return undefined;
  };
}

/** A client of the API over `answer`, with every target asked, in order. */
export function answering(answer: Answer): { api: Api; asked: string[]; counter: Counter; send: { now: Send } } {
  const asked: string[] = [];
  const counter: Counter = { next: 1 };
  const send = {
    now: (async (target: string) => {
      asked.push(target);
      const body = answer(target, `c${counter.next}`);
      counter.next += 1;
      if (body === undefined) return new Response(JSON.stringify({ error: "not_found", message: `no answer for ${target}` }), { status: 404 });
      return new Response(JSON.stringify(body), { status: 200, headers: { "Content-Type": "application/json" } });
    }) as Send,
  };
  const api = new Api((target, init) => send.now(target, init), { token: () => "a-credential-of-the-test" });
  return { api, asked, counter, send };
}
