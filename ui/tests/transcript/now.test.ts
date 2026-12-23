// What runs in a session now, from the events of its log, and the sentence that says it.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { AgentView, Event, EventItem, SessionView } from "../../src/api/generated.ts";
import { Calls } from "../../src/transcript/now/calls.ts";
import { nowOf, stateOf } from "../../src/transcript/now/say.ts";

let ids = 0;
function event(kind: string, minute: number, data: Record<string, unknown> = {}, turn: string | null = "t1"): EventItem {
  const at = `2030-01-04T22:${String(minute).padStart(2, "0")}:00.000Z`;
  return { state: "read", again: false, cursor: `c.${(ids += 1)}`, stored_version: 1, event: { id: `e${ids}`, at, kind, turn, agent: "a1", data } as unknown as Event };
}
const called = (minute: number, tool: string, id: string | null, turn = "t1") => event("tool.called", minute, { harness_id: id, tool, class: null }, turn);
const finished = (minute: number, tool: string, id: string | null) => event("tool.finished", minute, { harness_id: id, tool, outcome: "ok" });
const names = (calls: Calls): string[] => calls.running().map((call) => call.tool);

test("a call runs until its end, by the id of the harness, and by its tool where there is none", () => {
  const calls = new Calls();
  calls.take([called(1, "Bash", "a"), called(3, "Read", "b"), called(2, "Bash", null), called(4, "Bash", null)], "a1");
  assert.deepEqual(names(calls), ["Bash", "Bash", "Read", "Bash"], "the oldest first");
  assert.equal(calls.running()[0]!.at, Date.parse("2030-01-04T22:01:00.000Z"));
  calls.take([finished(5, "Read", "b"), finished(5, "Bash", "a"), finished(6, "Bash", null)], "a1");
  assert.deepEqual(calls.running().map((call) => call.at), [Date.parse("2030-01-04T22:04:00.000Z")], "the end of no id ends the oldest call of the tool");
});

test("the end of a turn ends the calls of that turn, and an event that comes again begins none", () => {
  const calls = new Calls();
  const first = called(1, "Bash", "a", "t1");
  calls.take([first, called(2, "Read", "b", "t2"), event("turn.ended", 3, {}, "t1")], "a1");
  assert.deepEqual(names(calls), ["Read"]);
  calls.take([first, { state: "left", again: true, cursor: "c", id: "x" }, event("tool.finished", 4, { harness_id: "unknown", tool: "Write" })], "a1");
  assert.deepEqual(names(calls), ["Read"]);
});

test("the calls of another agent of the same session are not the agent's", () => {
  const calls = new Calls();
  calls.take([called(1, "Bash", "a")], "a2");
  assert.deepEqual(names(calls), []);
});

const SINCE = "2030-01-04T22:00:00.000Z";
function session(state: string, more: object = {}): SessionView {
  return { state, since: SINCE, idle_for: null, session: { end: null }, ...more } as unknown as SessionView;
}
const RUNS = [{ tool: "Bash", at: 5 }];

test("the sentence names the tool that runs only while the session works, and holds no name of a tool itself", () => {
  const running = nowOf(session("running"), null, [{ tool: "Hive says stop", at: 5 }]);
  assert.deepEqual(running, { words: "A tool runs", since: null, tools: [{ tool: "Hive says stop", at: 5 }], more: 0 });
  const five = nowOf(session("running"), null, Array.from({ length: 5 }, (_, at) => ({ tool: "Bash", at })));
  assert.deepEqual([five.words, five.tools.length, five.more], ["5 tools run", 3, 2]);
  assert.deepEqual(nowOf(session("running"), null, []), { words: "The agent works, and no tool runs", since: Date.parse(SINCE), tools: [], more: 0 });
  for (const [state, more, words] of [
    ["waiting", {}, "The session waits for you"],
    ["idle", { idle_for: "person" }, "The session waits for you"],
    ["idle", { idle_for: "workers" }, "The turn is done, and the agent waits for its workers"],
    ["idle", {}, "The turn is done"],
    ["lost", {}, "Hive no longer hears of the session"],
    ["ended", { session: { end: { at: SINCE } } }, "The session ended"],
  ] as const) {
    const said = nowOf(session(state, more), null, RUNS);
    assert.deepEqual([said.words, said.tools], [words, []], state);
  }
});

test("until the log was read no word says that no tool runs", () => {
  const worker = { agent: { end: null } } as unknown as AgentView;
  assert.deepEqual([nowOf(session("running"), null, null).words, nowOf(session("running"), worker, null).words, nowOf(session("idle"), null, null).words], ["The agent works", "The worker runs", "The turn is done"]);
});

test("the head says where the session or the worker stands, and nothing where Hive does not know", () => {
  const words = (view: SessionView, worker: AgentView | null = null): string | null => stateOf(view, worker)?.words ?? null;
  assert.deepEqual(stateOf(session("running"), null), { words: "in a turn", at: SINCE, over: false });
  assert.deepEqual(stateOf(session("idle", { session: { end: { at: "2030-01-04T23:00:00.000Z" } } }), null), { words: "ended", at: "2030-01-04T23:00:00.000Z", over: true });
  assert.deepEqual([session("starting"), session("compacting"), session("idle"), session("idle", { idle_for: "person" }), session("waiting"), session("lost"), session("ended"), session("a_later_state")].map((one) => words(one)), ["starts", "in a turn", "idle", "waits for you", "waits for you", "not heard of", "ended", null]);
  const worker = (end: object | null) => ({ agent: { end }, started_at: SINCE }) as unknown as AgentView;
  assert.deepEqual(stateOf(session("idle"), worker(null)), { words: "works", at: SINCE, over: false }, "a worker goes by its own end");
  assert.equal(words(session("running"), worker({ at: SINCE })), "ended");
});

test("a worker has its own calls and its own end", () => {
  const worker = (end: object | null) => ({ agent: { end } }) as unknown as AgentView;
  assert.equal(nowOf(session("running"), worker({ at: SINCE }), RUNS).words, "The worker ended");
  assert.equal(nowOf(session("waiting"), worker(null), RUNS).words, "A tool runs", "the session waits, and not the worker");
  assert.equal(nowOf(session("idle", { idle_for: "workers" }), worker(null), RUNS).words, "A tool runs", "the turn of the host is done, and not the worker");
  assert.equal(nowOf(session("ended"), worker(null), RUNS).words, "The session ended");
  assert.equal(nowOf(session("running"), worker(null), []).words, "The worker runs, and none of its tools does");
});
