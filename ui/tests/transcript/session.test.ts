// The session behind a conversation as the page follows it: whose it is, which tools run, from which place
// of the log they are read, and when it is loaded again.

import assert from "node:assert/strict";
import { test } from "node:test";

import { computed, ref } from "vue";

import { Api } from "../../src/api/client.ts";
import type { Frame } from "../../src/api/stream.ts";
import type { Shell } from "../../src/shell/context.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { LiveHub, RETRY_MS } from "../../src/shell/live/store.ts";
import { followSession } from "../../src/transcript/now/follow.ts";
import { nowOf } from "../../src/transcript/now/say.ts";
import { HandClock } from "../kit/clock.ts";

const AT = "2030-01-04T22:14:30.000Z";

async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
}

/** The daemon of the test: a run with one session, of an agent with a worker in it. */
class Daemon {
  state = "running";
  /** Whether the worker ended. */
  ended = false;
  events: { kind: string; id: string; tool: string; agent?: string }[] = [];
  /** The agents of which the time of their tools is not known. */
  unknown: string[] = [];
  readonly asked: string[] = [];
  /** What an answer of the log waits for. */
  log: Promise<void> | null = null;
  fails: { status: number; error: string } | null = null;
  /** The title of the session, and who gave it. */
  title: { text: string; by: string } | null = null;

  answer(target: string): Response {
    const [path = "", search = ""] = target.split("?");
    const query = new URLSearchParams(search);
    this.asked.push(path === "/v1/events" ? `events after ${query.get("after")} in ${[...query].filter(([name]) => !["after", "limit"].includes(name)).join()}` : path);
    if (this.fails !== null) return new Response(JSON.stringify({ error: this.fails.error, message: "no" }), { status: this.fails.status });
    const session = { session: { id: "s1", agent: "a1", generation: 1, started_at: AT, end: null }, run: "r1", state: this.state, since: AT };
    const said = (body: object): Response => new Response(JSON.stringify({ at: AT, cursor: `log.${this.events.length}`, ...body }));
    if (path === "/v1/titles") return said({ items: this.title === null ? [] : [{ session: query.get("session"), title: { text: this.title.text }, by: this.title.by }] });
    if (path === "/v1/sessions/s1") return said({ item: session });
    if (path === "/v1/runs/r1/tree") {
      const time = (agent: string) => ({ total: 0, model: 0, tools: 0, waiting: 0, ...(this.unknown.includes(agent) ? { tools_unknown: true } : {}) });
      return said({ item: { run: { run: { id: "r1", name: "export" } }, sessions: [session], agents: [{ agent: { id: "a1", name: "lead" }, time: time("a1") }, { agent: { id: "a2", name: "counter", end: this.ended ? { at: AT } : null }, time: time("a2") }] } });
    }
    const from = Number(query.get("after")?.split(".")[1] ?? 0);
    const page = this.events.slice(from, from + 2).map((one, n) => ({ state: "read", cursor: `log.${from + n + 1}`, event: { id: `${one.kind} ${one.id}`, at: AT, agent: one.agent ?? "a1", kind: one.kind, turn: "t", data: { harness_id: one.id, tool: one.tool } } }));
    return said({ items: page, next: from + 2 < this.events.length ? `log.${from + 2}` : null });
  }
}

function running(daemon: Daemon, whose = { session: "s1", agent: null as string | null }, serves: string[] = []) {
  const clock = new HandClock();
  const api = new Api(async (target) => {
    const answer = daemon.answer(target);
    if (target.startsWith("/v1/events")) await daemon.log;
    return answer;
  }, { token: () => "t" });
  const streams: { after: string | null; give: (frame: Frame) => void }[] = [];
  const live = new LiveHub(clock, async (after) => {
    let give: (frame: Frame) => void = () => {};
    const waiting: Frame[] = [];
    streams.push({ after, give: (frame) => (waiting.push(frame), give(frame)) });
    return (async function* () {
      for (;;) {
        if (waiting.length === 0) await new Promise<void>((done) => (give = () => done()));
        yield waiting.shift()!;
      }
    })();
  });
  const shell: Shell = { api, live, clock, installation: ref({ zone: "UTC", serves } as never), projects: ref([]), chosen: ref(["p1"]), within: computed(() => []), goWithin: () => {} };
  const session = followSession(shell, whose);
  const go = async (ms = RELOAD_GAP_MS): Promise<void> => {
    await settle();
    clock.move(ms);
    await settle();
  };
  return { shell, session, clock, streams, go, tools: () => session.known.value?.running?.map((call) => call.tool) };
}

const event = (run: string): Frame => ({ kind: "event", id: "log.9", data: { state: "read", event: { run } } as never });

test("a session that works is read from the start of its log once, page by page, and then on from there", async () => {
  const daemon = new Daemon();
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Read" }, { kind: "tool.finished", id: "1", tool: "Read" }, { kind: "tool.called", id: "2", tool: "Bash" }];
  const { session, streams, go, tools } = running(daemon);
  await go(0);
  assert.deepEqual(tools(), ["Bash"]);
  assert.deepEqual(daemon.asked, ["/v1/sessions/s1", "/v1/runs/r1/tree", "events after null in session,s1", "events after log.2 in session,s1"]);
  assert.equal(session.known.value!.agent!.agent.name, "lead");
  assert.deepEqual(streams.map((one) => one.after), ["log.3"], "the stream of the page follows the load");
  daemon.events.push({ kind: "tool.finished", id: "2", tool: "Bash" });
  daemon.asked.length = 0;
  streams[0]!.give(event("another"));
  await go();
  assert.deepEqual(daemon.asked, [], "an event of another run asks nothing");
  streams[0]!.give(event("r1"));
  await go();
  assert.deepEqual([daemon.asked, tools()], [["/v1/runs/r1/tree", "events after log.3 in session,s1"], []]);
  session.stop();
});

test("whose conversation it is, is known before the log was read, and what runs is not said until then", async () => {
  const daemon = new Daemon();
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Bash" }];
  let release: () => void = () => {};
  daemon.log = new Promise((done) => (release = done));
  const { session, go, streams, tools } = running(daemon);
  await go(0);
  assert.equal(session.known.value!.tree.run.run.name, "export");
  assert.deepEqual([session.known.value!.running, session.now.value, streams.length], [null, Date.parse(AT), 1]);
  release();
  await go();
  assert.deepEqual(tools(), ["Bash"]);
  // While it is read again, what was known of the calls stays.
  daemon.log = new Promise((done) => (release = done));
  streams[0]!.give(event("r1"));
  await go();
  assert.deepEqual(tools(), ["Bash"]);
  session.stop();
  release();
  await settle();
});

test("no word says that no tool runs where nobody saw the calls of the agent", async () => {
  const none = ["The agent works, and no tool runs", "The worker runs, and none of its tools does"];
  const unseen = ["The agent works", "The worker runs"];
  const end = { kind: "tool.finished", id: "1", tool: "Read" };
  const call = { ...end, kind: "tool.called" };
  for (const [who, unknown, events, words, named] of [
    ["the import alone", true, [], unseen, []],
    ["hooks", false, [call, end], none, []],
    ["telemetry alone", true, [end], unseen, []],
    ["a call that runs is named all the same", true, [call], ["A tool runs", "A tool runs"], ["Read"]],
  ] as const) {
    for (const [at, agent] of [null, "a2"].entries()) {
      const daemon = new Daemon();
      // Of the other of the two it is the other way round, and says nothing.
      const [own, other] = agent === null ? ["a1", "a2"] : ["a2", "a1"];
      daemon.unknown = [unknown ? own : other];
      daemon.events = events.map((one) => ({ ...one, agent: own }));
      const { session, go } = running(daemon, { session: "s1", agent });
      await go(0);
      const { worker, session: host, running: calls } = session.known.value!;
      assert.ok(daemon.asked.some((one) => one.startsWith("events")), "the log was read");
      const said = nowOf(host, worker, calls);
      assert.deepEqual([said.words, said.tools.map((one) => one.tool)], [words[at], named], who);
      session.stop();
    }
  }
});

test("a session whose turn is done is read from now on", async () => {
  const daemon = new Daemon();
  daemon.state = "idle";
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Read" }];
  const { session, streams, go, tools } = running(daemon);
  await go(0);
  assert.deepEqual([daemon.asked, tools()], [["/v1/sessions/s1", "/v1/runs/r1/tree"], []]);
  daemon.state = "running";
  daemon.events.push({ kind: "tool.called", id: "2", tool: "Bash" });
  streams[0]!.give(event("r1"));
  await go();
  assert.deepEqual([daemon.asked.at(-1), tools()], ["events after log.1 in session,s1", ["Bash"]]);
  session.stop();
});

test("what ran in the turn before is not said of the next one while the log is read", async () => {
  const daemon = new Daemon();
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Read" }];
  const { session, streams, go, tools } = running(daemon);
  await go(0);
  assert.deepEqual(tools(), ["Read"]);
  // The turn was stopped, and no end of its call was written.
  daemon.state = "idle";
  streams[0]!.give(event("r1"));
  await go();
  let release: () => void = () => {};
  daemon.log = new Promise((done) => (release = done));
  daemon.state = "running";
  streams[0]!.give(event("r1"));
  await go();
  assert.equal(session.known.value!.running, null);
  release();
  await go();
  assert.notEqual(session.known.value!.running, null);
  session.stop();
});

test("a worker goes by its own calls and its own end, also while the turn of its host is done", async () => {
  const daemon = new Daemon();
  daemon.state = "idle";
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Read", agent: "a2" }, { kind: "tool.called", id: "2", tool: "Bash" }];
  const { session, streams, go, tools } = running(daemon, { session: "s1", agent: "a2" });
  await go(0);
  assert.deepEqual([daemon.asked.at(-1), tools()], ["events after null in run,r1", ["Read"]]);
  const { worker, session: host, running: calls } = session.known.value!;
  assert.equal(worker!.agent.name, "counter");
  assert.equal(nowOf(host, worker, calls).words, "A tool runs");
  daemon.ended = true;
  daemon.asked.length = 0;
  streams[0]!.give(event("r1"));
  await go();
  assert.deepEqual(daemon.asked, ["/v1/runs/r1/tree"], "nothing runs in a worker that ended");
  session.stop();
});

test("the title is asked for as the view opens and as a turn begins or ends, and one that came stays", async () => {
  const daemon = new Daemon();
  daemon.title = { text: "Count the \u{202e}barns", by: "harness" };
  const { session, streams, go } = running(daemon, undefined, ["titles"]);
  const asked = async (): Promise<number> => {
    daemon.asked.length = 0;
    streams[0]!.give(event("r1"));
    await go();
    return daemon.asked.filter((path) => path === "/v1/titles").length;
  };
  await go(0);
  assert.equal(daemon.asked.filter((path) => path === "/v1/titles").length, 1);
  assert.deepEqual(session.title.value, { by: "Titled by the harness", words: "Count the \\u{202e}barns" });
  daemon.title = { text: "Mend the gate", by: "given" };
  assert.equal(await asked(), 0, "an event in the turn asks for no title");
  daemon.state = "waiting";
  assert.equal(await asked(), 0, "a session that waits is in its turn");
  daemon.state = "idle";
  assert.equal(await asked(), 1);
  assert.deepEqual(session.title.value, { by: "Named", words: "Mend the gate" });
  daemon.title = null;
  daemon.state = "running";
  assert.equal(await asked(), 1);
  assert.equal(session.title.value!.words, "Mend the gate", "the end of the file holds none, which takes none away");
  session.stop();
});

test("no title is asked of a daemon that does not serve them, or for the conversation of a worker", async () => {
  for (const [agent, serves] of [[null, ["transcripts"]], ["a2", ["titles"]]] as const) {
    const daemon = new Daemon();
    daemon.title = { text: "Count the barns", by: "harness" };
    const { session, go } = running(daemon, { session: "s1", agent }, [...serves]);
    await go(0);
    assert.ok(session.known.value !== null && !daemon.asked.includes("/v1/titles"));
    assert.equal(session.title.value, null);
    session.stop();
  }
});

test("a load that fails says so and is made again, a log that is another one is read from its start, and nothing waits after the end", async () => {
  const daemon = new Daemon();
  daemon.events = [{ kind: "tool.called", id: "1", tool: "Read" }];
  const { session, clock, streams, go, shell } = running(daemon);
  await go(0);
  daemon.fails = { status: 410, error: "cursor_unknown" };
  streams[0]!.give(event("r1"));
  await go();
  assert.equal(session.behind.value, true);
  daemon.fails = null;
  await go(RETRY_MS);
  assert.equal(session.behind.value, false);
  assert.equal(daemon.asked.at(-1), "events after null in session,s1");
  const before = session.now.value!;
  await go(30_000);
  assert.equal(session.now.value! - before, 30_000 - ((before - Date.parse(AT)) % 30_000), "the time moves at the whole minute");
  session.stop();
  shell.live.stop();
  assert.equal(clock.waiting, 0);
});

test("a page that is hidden gives the stream of the page back at once, and loads again when it is shown", async () => {
  const daemon = new Daemon();
  const { shell, session, go, streams } = running(daemon);
  await go(0);
  assert.equal(shell.live.state.value, "connecting");
  session.rests();
  shell.live.hidden();
  await go(0);
  assert.equal(shell.live.state.value, "idle");
  daemon.events.push({ kind: "tool.called", id: "1", tool: "Bash" });
  session.wakes();
  shell.live.shown();
  await go();
  assert.deepEqual(streams.map((one) => one.after), ["log.0", "log.1"], "the stream starts after the load");
  assert.equal(session.known.value!.running!.length, 1);
  shell.live.stop(true);
  session.rests();
  assert.equal(shell.live.state.value, "ended", "a credential that ended stays so");
  session.stop();
});
