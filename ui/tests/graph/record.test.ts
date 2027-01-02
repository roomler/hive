// The check of the recorded answers of the graph (`./record.ts`): over a server that answers what was
// recorded, but for what a row changes in the tree of a run. What the contract may gain is held rule by
// rule in `../kit/gained.test.ts`. No mock runs.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Server } from "../kit/ends/servers.ts";
import { revision } from "../kit/record.ts";
import { differing, fixture, path } from "./record.ts";

type Agent = { name?: string; time: Record<string, unknown> } & Record<string, unknown>;

/** What a mock answers now of each log: what was recorded, with the first agent of the tree as `change`
 * makes it, where the log is `ep-7`. */
function answers(change: (agent: Agent) => void): (log: string) => Promise<Server> {
  return async (log) => {
    let after = 0;
    const server: Partial<Server> = {
      async release(to) {
        after = to;
      },
      async ask(target) {
        if (target === "/v1/installation") return { api: { major: 1, revision: revision() } };
        const answer = fixture(log, after).answers.find((one) => one.asked === target)?.answer;
        assert.ok(answer !== undefined, `${log} at ${after} holds no answer to ${target}`);
        if (log === "ep-7" && target.endsWith("/tree")) change((answer as { item: { agents: Agent[] } }).item.agents[0]!);
        return answer;
      },
      stop: () => Promise.resolve(),
    };
    return server as Server;
  };
}

const CHANGED = [638, 6386, 10789].map((after) => path("ep-7", after));

for (const [what, differ, names, change] of [
  ["what was recorded", [], [], () => undefined],
  ["a field that the contract gained and lets be left out", [], ["AgentTime.tools_unknown"], (agent) => (agent.time.tools_unknown = true)],
  ["a field that the document does not know there", CHANGED, [], (agent) => (agent.tools_unknown = true)],
  ["another value beside a field that it gained", CHANGED, [], (agent) => Object.assign(agent.time, { tools_unknown: true, total: 1 })],
  ["a recorded field that is gone", CHANGED, [], (agent) => delete agent.project],
] as [string, string[], string[], (agent: Agent) => void][]) {
  test(`${what}: ${differ.length === 0 ? "no fixture of the graph is wrong" : "the fixtures of that log are wrong"}`, async () => {
    const gained = new Set<string>();
    assert.deepEqual(await differing(false, answers(change), gained), differ);
    assert.deepEqual([...gained], names);
  });
}
