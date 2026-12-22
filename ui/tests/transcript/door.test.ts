// Whose conversation an agent opens: its own session, or for an in-session worker the session that it was
// started in.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { RunTree } from "../../src/api/generated.ts";
import { followed, whoseOfAgent } from "../../src/transcript/door.ts";

const at = (minute: number): string => `2030-01-04T22:${String(minute).padStart(2, "0")}:00.000Z`;

function tree(agents: [id: string, parent: string | null, hosting: string, started: number][], sessions: [id: string, agent: string, generation: number, started: number][]): RunTree {
  return {
    agents: agents.map(([id, parent, hosting, started]) => ({ agent: { id, parent, hosting }, started_at: at(started) })),
    sessions: sessions.map(([id, agent, generation, started]) => ({ session: { id, agent, generation, started_at: at(started) } })),
  } as unknown as RunTree;
}

const RUN = tree(
  [["lead", null, "own_session", 0], ["worker", "lead", "in_session", 12], ["below", "worker", "in_session", 31], ["early", "lead", "in_session", 0], ["own", "lead", "in_session", 5], ["none", "lead", "own_session", 5]],
  [["s2", "lead", 2, 10], ["s1", "lead", 1, 1], ["s3", "lead", 3, 30], ["w1", "own", 1, 6]],
);

test("an agent opens the last of its sessions", () => {
  assert.deepEqual(whoseOfAgent(RUN, "lead"), { session: "s3", agent: null });
  assert.deepEqual(whoseOfAgent(RUN, "own"), { session: "w1", agent: null }, "a worker that the harness gave a session of its own");
});

test("an in-session worker opens its own conversation, beside that of the session that it was started in", () => {
  assert.deepEqual(whoseOfAgent(RUN, "worker"), { session: "s2", agent: "worker" });
  assert.deepEqual(whoseOfAgent(RUN, "below"), { session: "s3", agent: "below" }, "started by a worker");
  assert.deepEqual(whoseOfAgent(RUN, "early"), { session: "s1", agent: "early" }, "before the first session was heard of");
});

test("an agent of which the run holds no session opens none", () => {
  assert.equal(whoseOfAgent(RUN, "none"), null);
  assert.equal(whoseOfAgent(RUN, "unknown"), null);
  assert.equal(whoseOfAgent(tree([["a", "b", "in_session", 1], ["b", "a", "in_session", 1]], []), "a"), null, "a ring of parents ends");
});

test("a click with a key held or another button is the browser's, which opens the link beside the page", () => {
  const plain = { button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false };
  assert.equal(followed(plain), true);
  for (const more of [{ button: 1 }, { ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }]) assert.equal(followed({ ...plain, ...more }), false, JSON.stringify(more));
});
