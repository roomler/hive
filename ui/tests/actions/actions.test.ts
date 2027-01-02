// Stop and pause in the Cockpit: what each press sends, what is said of the command and how long, and
// the buttons drawn in every state. The daemon is a fake that the test answers; the clicks of a person
// are the flows of `ends/`.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import type { Component } from "vue";

import { Api, Refused, Unreached } from "../../src/api/client.ts";
import { Press } from "../../src/api/press.ts";
import type { Accepted } from "../../src/api/generated.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { Commands, FOLLOW_MINUTES, type Held, SEND_MS, type Order } from "../../src/tabs/cockpit/actions/commands.ts";
import { AGAIN_MOST_MS, AGAIN_MS, READ_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { Question } from "../../src/tabs/cockpit/actions/question.ts";
import { aboutOf, type Action, broke, namesOf, openOf, questionOf, type Row, saidOf, type Stand, whoSaid } from "../../src/tabs/cockpit/actions/steer.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { drawn } from "./within.ts";

const SESSION = "019af232-b200-7301-8000-000000000000";
const ROW: Row = { id: SESSION, name: "reviewer", run: "shop/export-214", node: null };
const WHO = '"reviewer", "shop/export-214", session 00000000';
const TAKEN: Accepted = { command: "c", event: "e", cursor: "m1.ab.9" };
const press = (): Press => new Press("a control of a test");

/** What a session of the fake daemon says of itself. */
type View = { state: string; since: string };

/** The commands of a page over a daemon that answers each command as `answers` gives, in turn. */
function page(...answers: (Accepted | Error | Promise<Accepted>)[]) {
  const sent: string[] = [];
  const asked: string[] = [];
  const listeners = new Set<(mark: Mark) => void>();
  const clock = new HandClock();
  const daemon: { view: View | Error | Promise<never>; nodes: number | Error | Promise<never> } = { view: { state: "running", since: "t0" }, nodes: 1 };
  const api = {
    async command(by: Press, id: string, values: object): Promise<Accepted> {
      by.use();
      sent.push(`${id} ${JSON.stringify(values)}`);
      const answer = answers[sent.length - 1];
      if (answer === undefined) throw new Error("a command that the test does not answer");
      if (answer instanceof Error) throw answer;
      return answer;
    },
    async get(id: string, ask?: { values: { session: string } }): Promise<unknown> {
      asked.push(ask === undefined ? id : `${id} ${ask.values.session}`);
      const answer = id === "nodes.list" ? daemon.nodes : daemon.view;
      if (answer instanceof Error) throw answer;
      if (answer instanceof Promise) return answer;
      return typeof answer === "number" ? { items: Array.from({ length: answer }) } : { item: answer };
    },
  };
  const live = {
    subscribe(listener: (mark: Mark) => void): () => void {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  const given = { api, live, clock } as unknown as ConstructorParameters<typeof Commands>[0];
  const commands = new Commands(given);
  const question = new Question(given, commands);
  /** The time moves, and what was asked in it is answered. */
  const moved = async (ms: number): Promise<void> => {
    clock.move(ms);
    await new Promise((done) => setImmediate(done));
  };
  /** The live stream marks something stale, and the page has the time to ask. */
  const marked = async (): Promise<void> => {
    for (const listener of listeners) listener(all());
    await moved(AGAIN_MS);
    await moved(RELOAD_GAP_MS);
  };
  const stand = (session = SESSION): Stand | undefined => commands.held.value.get(session)?.stand;
  const send = (action: Action, session = SESSION, panel: Held["panel"] = "needs"): Promise<boolean> => commands.send(press(), { action, on: session }, { who: WHO, panel });
  return { commands, question, sent, asked, daemon, marked, moved, stand, send, listeners, clock };
}

test("each action is one command on the session, and the daemon that took it has not done it yet", async () => {
  const { send, sent, stand, commands } = page(TAKEN, TAKEN);
  await send("stop");
  assert.deepEqual(stand(), { at: "taken" });
  assert.doesNotMatch(commands.news.value!.text, /stopped|ended/, "a stop that is recorded is no stop yet");
  await send("pause");
  assert.deepEqual(sent, [`sessions.stop {"session":"${SESSION}"}`, `sessions.interrupt {"session":"${SESSION}"}`]);
});

test("while a command on a session is on its way no other is sent to it, from any panel", async () => {
  let answer: (accepted: Accepted) => void = () => undefined;
  const { send, sent, stand } = page(new Promise<Accepted>((done) => (answer = done)));
  const pausing = send("pause");
  assert.deepEqual(stand(), { at: "sending" });
  await send("stop", SESSION, "runs");
  assert.equal(sent.length, 1);
  answer(TAKEN);
  await pausing;
  assert.deepEqual(stand(), { at: "taken" });
});

test("what became of a command outlives its row, and stands until the person puts it away or asks another of the session", async () => {
  const refusal = new Refused(422, { error: "command_refused", message: "The setting steer is off.", parameter: null, cursor: null });
  const { commands, send } = page(refusal, refusal, TAKEN);
  const other = SESSION.replace(/0$/, "1");
  const leave = commands.beside("needs", SESSION);
  await send("stop");
  assert.deepEqual(commands.alone("needs"), [], "the row says it");
  leave();
  assert.deepEqual(commands.alone("needs").map(([session, held]) => [session, held.who, held.stand.at]), [[SESSION, WHO, "refused"]]);
  assert.deepEqual(commands.alone("runs"), [], "it stands in the panel in which it was asked for");
  assert.equal(commands.news.value!.text, `Stop of ${WHO}: Not stopped. The setting steer is off.`);
  // That of another session leaves it, and the next one of the same session takes its place.
  await send("stop", other);
  assert.equal(commands.alone("needs").length, 2);
  await send("pause");
  assert.deepEqual(commands.alone("needs").map(([session, held]) => [session, held.action]), [[other, "stop"], [SESSION, "pause"]]);
  commands.putAway(other);
  assert.deepEqual(commands.alone("needs").map(([session]) => session), [SESSION]);
  assert.notEqual(commands.news.value, null, "the words that a reader is told are of the other");
  commands.putAway(SESSION);
  assert.equal(commands.news.value, null);
});

test("an interrupt from the conversation is the command of a pause, and its words go as soon as no turn runs", async () => {
  const { commands, sent, stand, daemon, marked, moved } = page(TAKEN);
  await commands.send(press(), { action: "interrupt", on: SESSION }, { who: WHO, panel: "conversation" });
  await moved(0);
  assert.deepEqual(sent, [`sessions.interrupt {"session":"${SESSION}"}`]);
  assert.equal(commands.news.value!.text, `Interrupt of ${WHO}: The interrupt is recorded, and the daemon now interrupts the turn. Where that does not reach the session, or may not have, Needs you says so.`);
  await marked();
  assert.deepEqual(stand(), { at: "taken" }, "the turn that it ends may still run");
  daemon.view = { state: "idle", since: "t1" };
  await marked();
  assert.equal(stand(), undefined);
});

test("a command that the daemon had no room for, or does not serve, began nothing", () => {
  const no = (status: number, error: string, again = false): Stand => broke("interrupt", new Refused(status, { error, message: "No." } as never, again));
  assert.deepEqual(no(503, "busy"), { at: "refused", why: "Not interrupted. No." });
  assert.deepEqual(no(501, "not_built"), { at: "refused", why: "Not interrupted. No." });
  assert.equal(no(503, "busy", true).at, "unknown", "the first send may have been taken");
  assert.equal(no(500, "internal").at, "unknown");
});

test("a stop reads as done once the daemon says that the session ended, and not before", async () => {
  for (const answer of [TAKEN, new Unreached("the daemon did not answer")]) {
    const { send, stand, daemon, marked, moved, asked, listeners } = page(answer);
    await send("stop");
    const before = stand();
    await moved(0);
    assert.deepEqual(asked, [`sessions.get ${SESSION}`]);
    assert.deepEqual(stand(), before, "the session still runs");
    daemon.view = new Unreached("the daemon did not answer");
    await marked();
    assert.deepEqual(stand(), before, "a look that fails says nothing");
    daemon.view = { state: "ended", since: "t1" };
    await marked();
    assert.deepEqual(stand(), { at: "ended" });
    assert.equal(listeners.size, 0, "nothing is left to look for");
  }
});

test("after a stop the page says that the end is recorded and where to look, and after another command that the session ended", async () => {
  for (const [action, said] of [
    ["stop", /: The end of the session is recorded\. Where its harness runs on, or Hive cannot tell, Needs you says so after about a minute\.$/],
    ["pause", /: The session ended\.$/],
    ["interrupt", /: The session ended\.$/],
  ] as const) {
    const { commands, daemon, marked, moved } = page(TAKEN);
    await commands.send(press(), { action, on: SESSION }, { who: WHO, panel: "needs" });
    await moved(0);
    daemon.view = { state: "ended", since: "t1" };
    await marked();
    assert.match(commands.news.value!.text, said);
  }
});

test("a session that ended before the answer to its stop came reads as ended with no event after it", async () => {
  const { send, stand, daemon, moved } = page(TAKEN);
  daemon.view = { state: "ended", since: "t1" };
  await send("stop");
  await moved(0);
  assert.deepEqual(stand(), { at: "ended" });
});

test("a session that the daemon no longer knows is said to be so, and is asked for no more", async () => {
  for (const action of ["stop", "pause"] as const) {
    const { send, stand, daemon, moved, listeners, clock } = page(TAKEN);
    daemon.view = new Refused(404, null);
    await send(action);
    await moved(0);
    assert.deepEqual(stand(), { at: "gone" });
    assert.deepEqual([listeners.size, clock.waiting], [0, 0]);
  }
});

test("a look that failed is tried again after a pause that grows, with no event, and what it then reads is said", async () => {
  const { send, stand, daemon, moved, asked } = page(TAKEN);
  daemon.view = new Unreached("the daemon did not answer");
  await send("stop");
  await moved(0);
  assert.equal(asked.length, 1);
  let pause = AGAIN_MS;
  for (let look = 2; look < 8; look += 1) {
    await moved(pause - 1);
    assert.equal(asked.length, look - 1, `the look ${look} waits`);
    await moved(1);
    assert.equal(asked.length, look);
    pause = Math.min(2 * pause, AGAIN_MOST_MS);
  }
  assert.equal(pause, AGAIN_MOST_MS);
  daemon.view = { state: "ended", since: "t1" };
  await moved(pause);
  assert.deepEqual(stand(), { at: "ended" });
});

test("a stop is followed for ten minutes, and then says what is known of its session, which is asked for no more", async () => {
  for (const [view, want] of [
    [{ state: "running", since: "t0" }, /^The session has not ended 10 minutes later\. Look at it\.$/],
    [new Unreached("the daemon did not answer"), /^Whether the session ended is not known, .* 10 minutes\. Look at it\.$/],
    [new Promise<never>(() => undefined), /^Whether the session ended is not known, /],
    // The daemon answered for a while, and then no more.
    [10, /^The session had not ended less than a minute after the stop, when the daemon last answered about it\. Whether it ended since is not known\. Look at it\.$/],
    [500, /^The session had not ended [78] minutes after the stop, when/],
  ] as const) {
    const { send, stand, daemon, moved, asked, listeners, clock } = page(TAKEN);
    if (typeof view !== "number") daemon.view = view;
    await send("stop");
    for (let second = 0; second < FOLLOW_MINUTES * 60 - 1; second += 1) {
      if (second === view) daemon.view = new Unreached("the daemon did not answer");
      await moved(1_000);
    }
    assert.deepEqual(stand(), { at: "taken" }, "not before its time");
    for (let second = 0; second < 1 + READ_MS / 1_000; second += 1) await moved(1_000);
    assert.equal(stand()?.at, "still");
    assert.match(saidOf("stop", stand()!), want);
    assert.deepEqual([listeners.size, clock.waiting], [0, 0], "nothing is left to look for");
    assert.ok(asked.length < 30, `${asked.length} looks`);
  }
});

test("a pause is followed for ten minutes as a stop is, and events that come close together make one look", async () => {
  for (const view of [new Unreached("the daemon did not answer"), { state: "idle", since: "t1" }]) {
    const { send, stand, daemon, moved, marked, asked, clock, listeners } = page(TAKEN);
    daemon.view = view;
    await send("pause");
    // The live stream marks something four times in each second, of this session or of another.
    for (let quarter = 0; quarter < 4 * (FOLLOW_MINUTES * 60 + 60); quarter += 1) {
      for (const listener of listeners) listener(all());
      await moved(250);
    }
    assert.deepEqual([stand(), clock.waiting, listeners.size], [{ at: "taken" }, 0, 0]);
    const looks = asked.length;
    assert.ok(looks <= (FOLLOW_MINUTES * 60_000) / AGAIN_MS + 2, `${looks} looks`);
    daemon.view = { state: "running", since: "t2" };
    await marked();
    assert.equal(asked.length, looks, "nothing is asked behind it");
  }
});

test("the looks at a new command begin with the shortest pause again", async () => {
  const other = SESSION.replace(/0$/, "1");
  const { send, daemon, moved, asked } = page(TAKEN, TAKEN);
  daemon.view = new Unreached("the daemon did not answer");
  await send("stop");
  for (let second = 0; second < 200; second += 1) await moved(1_000);
  await send("stop", other);
  await moved(0);
  const looks = asked.length;
  await moved(AGAIN_MS);
  assert.ok(asked.length > looks, "the next look comes after the first pause, and not after a minute");
});

test("nothing waits to look again once the words of a command are put away", async () => {
  const { commands, daemon, moved, clock, send, listeners } = page(TAKEN);
  daemon.view = { state: "running", since: "t0" };
  await send("stop");
  await moved(0);
  for (const listener of listeners) listener(all());
  assert.equal(clock.waiting, 2, "a look by itself and one for the event");
  commands.putAway(SESSION);
  assert.equal(clock.waiting, 0);
});

test("the question looks at its session as soon as the shell loads, and follows no slower pace", async () => {
  const { question, daemon, moved, listeners, asked } = page();
  daemon.view = { state: "running", since: "t0" };
  question.ask("stop", { ...ROW, node: "w2" }, "needs");
  await moved(0);
  const looks = asked.length;
  for (const listener of listeners) listener(all());
  await moved(RELOAD_GAP_MS);
  assert.equal(asked.length, looks + 1);
});

test("nothing waits to look again once the question closes", async () => {
  const { question, daemon, moved, clock, listeners } = page();
  daemon.view = new Unreached("the daemon did not answer");
  question.ask("stop", { ...ROW, node: "w2" }, "needs");
  await moved(0);
  assert.equal(clock.waiting, 1, "the look that failed is tried again");
  for (const listener of listeners) listener(all());
  assert.equal(clock.waiting, 2, "and an event asks for one as well");
  question.keep();
  assert.equal(clock.waiting, 0);
});

test("a command that hung until the page gave it up is sent no second time, whatever the person did meanwhile", async () => {
  const item = "01b8eef3-1bc0-70d5-85e9-000000000001";
  const pairs: { first: Order; next: Order; paths: [string, string] }[] = [
    { first: { action: "stop", on: SESSION }, next: { action: "pause", on: SESSION }, paths: [`/v1/sessions/${SESSION}/stop`, `/v1/sessions/${SESSION}/interrupt`] },
    {
      first: { action: "answer", on: item, body: { choice: 0, text: null, seen: null } },
      next: { action: "answer", on: item, body: { choice: 1, text: null, seen: null } },
      paths: [`/v1/inbox/${item}/answer`, `/v1/inbox/${item}/answer`],
    },
  ];
  for (const { first, next, paths } of pairs) {
    for (const meanwhile of ["nothing", "put away", "another command"] as const) {
      const sent: string[] = [];
      let breaks: () => void = () => undefined;
      const clock = new HandClock();
      const api = new Api((target, init) => {
        if (init.method !== "POST") return Promise.reject(new TypeError("network"));
        sent.push(target);
        if (sent.length > 1) return Promise.resolve(new Response(JSON.stringify(TAKEN), { status: 202 }));
        return new Promise((_, fail) => (breaks = () => fail(new TypeError("network"))));
      }, { token: () => "t1" });
      const commands = new Commands({ api, live: { subscribe: () => () => undefined }, clock });
      const send = (order: Order): Promise<boolean> => commands.send(press(), order, { who: WHO, panel: "needs" });
      const sending = send(first);
      clock.move(SEND_MS);
      assert.equal(commands.held.value.get(first.on)?.stand.at, "unknown");
      if (meanwhile === "put away") commands.putAway(first.on);
      if (meanwhile === "another command") await send(next);
      breaks();
      await sending;
      assert.deepEqual(sent, paths.slice(0, meanwhile === "another command" ? 2 : 1), `${first.action}, ${meanwhile}`);
    }
  }
  // While the page still waits, it goes once more.
  let sends = 0;
  const api = new Api(() => ((sends += 1) === 1 ? Promise.reject(new TypeError("network")) : Promise.resolve(new Response(JSON.stringify(TAKEN), { status: 202 }))), { token: () => "t1" });
  const commands = new Commands({ api, live: { subscribe: () => () => undefined }, clock: new HandClock() });
  await commands.send(press(), { action: "stop", on: SESSION }, { who: WHO, panel: "needs" });
  assert.deepEqual([sends, commands.held.value.get(SESSION)?.stand.at], [2, "taken"]);
});

test("a command that brings no answer in time reads as not known and can be put away, and a late answer is still said", async () => {
  for (const late of [TAKEN, new Refused(422, null)]) {
    let answer: (accepted: Accepted) => void = () => undefined;
    let refuse: (error: Error) => void = () => undefined;
    const { send, stand, moved } = page(new Promise<Accepted>((done, fail) => ([answer, refuse] = [done, fail])));
    const stopping = send("stop");
    await moved(SEND_MS - 1);
    assert.deepEqual(stand(), { at: "sending" });
    await moved(1);
    assert.equal(stand()?.at, "unknown");
    assert.match(saidOf("stop", stand()!), /may be stopped all the same/);
    if (late instanceof Error) refuse(late);
    else answer(late);
    await stopping;
    assert.equal(stand()?.at, late instanceof Error ? "refused" : "taken");
  }
  const { send, stand, moved, commands } = page(new Promise<Accepted>(() => undefined), TAKEN);
  void send("stop");
  await moved(SEND_MS);
  commands.putAway(SESSION);
  assert.equal(stand(), undefined);
});

test("a late answer says nothing of the command that came after it", async () => {
  let answer: (accepted: Accepted) => void = () => undefined;
  const { send, stand, moved } = page(new Promise<Accepted>((done) => (answer = done)), new Refused(422, null));
  const stopping = send("stop");
  await moved(SEND_MS);
  await send("pause");
  answer(TAKEN);
  await stopping;
  assert.equal(stand()?.at, "refused");
});

test("a refusal is final, so its session is not asked for", async () => {
  const { send, asked, marked, listeners } = page(new Refused(422, null));
  await send("stop");
  await marked();
  assert.deepEqual([asked, listeners.size], [[], 0]);
});

test("the words of a pause go once the session runs again, and not while the turn that it interrupts still runs", async () => {
  for (const between of [{ state: "idle", since: "t1" }, null]) {
    const { send, stand, daemon, marked } = page(TAKEN);
    await send("pause");
    await marked();
    await marked();
    assert.deepEqual(stand(), { at: "taken" }, "the same turn still runs");
    if (between !== null) {
      daemon.view = between;
      await marked();
      assert.deepEqual(stand(), { at: "taken" }, "it is paused");
    }
    daemon.view = { state: "running", since: "t2" };
    await marked();
    assert.equal(stand(), undefined);
  }
});

test("a look that began before the next command says nothing of it", async () => {
  const { send, stand, daemon, marked, commands } = page(TAKEN, TAKEN);
  await send("pause");
  daemon.view = { state: "ended", since: "t1" };
  const looking = marked();
  commands.putAway(SESSION);
  await looking;
  assert.equal(stand(), undefined);
});

test("a question names the agent, the run, the end of the session's id and the node, each on a line of its own", () => {
  const [one, other] = ["019af232-b200-7301-8000-0000aa000001", "019af232-b200-7301-8000-0000aa000002"];
  const row = { id: one, name: "reviewer", run: "shop/export-214", node: null };
  assert.equal(whoSaid(row, "one"), '"reviewer", "shop/export-214", session aa000001');
  assert.equal(whoSaid({ ...row, id: other, number: 3, node: "w2" }, "one"), '#3 "reviewer", "shop/export-214", session aa000002, node "w2"');
  assert.equal(whoSaid({ ...row, run: "" }, "lost"), '"reviewer", session aa000001, on a node that this page does not know');
  assert.deepEqual(namesOf({ ...row, number: 3, node: "w2" }, "one"), [["agent", "#3 reviewer"], ["run", "shop/export-214"], ["session", "aa000001"], ["node", "w2"]]);
  assert.deepEqual(namesOf(row, "one").at(-1), ["node", "the only one"], "its line stands, so that the answer keeps its place");
  assert.deepEqual(namesOf(row, "asking").at(-1), ["node", "asking for it"]);
  assert.deepEqual(namesOf(row, "lost").at(-1), ["node", "not known to this page"]);
  assert.match(questionOf("stop"), /A stop cannot be undone\.$/);
});

test("a name of an agent or a run reads as no words of Hive's", () => {
  const forged = { id: SESSION, name: 'x", session 12345678\u202e', run: "shop/a\nsession 87654321", node: null };
  assert.equal(whoSaid(forged, "one"), `"x', session 12345678\\u{202e}", "shop/a\nsession 87654321", session 00000000`);
  assert.deepEqual(namesOf(forged, "one").map(([label]) => label), ["agent", "run", "session", "node"]);
  // A quote of another form closes nothing by eye either.
  for (const quote of ['"', "\u201c", "\u201d", "\u201e", "\u2019", "\u00ab", "\u00bb", "\u275e", "\u301e", "\uff02"]) {
    assert.equal(whoSaid({ ...ROW, name: `x${quote}, session 1` }, "one"), '"x\', session 1", "shop/export-214", session 00000000', quote);
  }
});

test("a question waits until the page knows whether there is more than one node, and says what it does not know", async () => {
  for (const [nodes, where] of [[1, "one"], [2, "lost"], [new Unreached("the daemon did not answer"), "lost"]] as const) {
    const { commands, question, daemon, sent, asked, moved } = page(TAKEN);
    daemon.nodes = nodes;
    question.ask("stop", ROW, "needs");
    assert.equal(question.where.value, "asking");
    assert.match(question.waits() ?? "", /waits until the page knows the node/);
    question.confirm(press());
    assert.deepEqual([sent, question.asked.value?.action], [[], "stop"], "the answer waits");
    await moved(0);
    assert.deepEqual(asked, ["nodes.list", `sessions.get ${SESSION}`]);
    assert.deepEqual([question.where.value, question.waits()], [where, null]);
    question.confirm(press());
    assert.equal(sent.length, 1);
    const held = commands.held.value.get(SESSION);
    assert.deepEqual([held?.who, held?.panel, held?.action], [whoSaid(ROW, where), "needs", "stop"]);
    assert.equal(question.asked.value, null);
  }
  // The nodes that bring no answer are not known in the end, and a row that names its node asks for none.
  const { question, daemon, moved, asked } = page();
  daemon.nodes = new Promise<never>(() => undefined);
  question.ask("stop", ROW, "needs");
  await moved(READ_MS);
  assert.equal(question.where.value, "lost");
  question.ask("stop", { ...ROW, node: "w2" }, "needs");
  assert.deepEqual([question.where.value, question.waits(), asked.filter((one) => one === "nodes.list").length], ["one", null, 1]);
});

test("no question is asked while a command on its session is on its way from any panel", () => {
  const { question, send } = page(new Promise<Accepted>(() => undefined));
  void send("pause", SESSION, "runs");
  question.ask("stop", ROW, "needs");
  assert.equal(question.asked.value, null);
  question.ask("stop", { ...ROW, id: SESSION.replace(/0$/, "1") }, "needs");
  assert.notEqual(question.asked.value, null);
});

test("a question about a session that ended, or that the daemon no longer knows, says so and takes no answer", async () => {
  for (const [view, want] of [
    [{ state: "ended", since: "t1" }, "The session ended, so there is nothing to stop."],
    [new Refused(404, null), "The daemon no longer knows the session."],
  ] as const) {
    const { question, daemon, sent, moved, marked, listeners, clock } = page();
    question.ask("stop", ROW, "needs");
    await moved(0);
    assert.equal(question.waits(), null);
    daemon.view = view;
    await marked();
    assert.equal(question.waits(), want);
    question.confirm(press());
    assert.deepEqual([sent, question.asked.value?.row], [[], ROW], "it stays open and says why");
    assert.deepEqual([listeners.size, clock.waiting], [0, 0]);
    question.ask("stop", ROW, "needs");
    assert.equal(question.over.value, null, "the next question is judged anew");
  }
});

test("a look at the session of a question that fails changes nothing, and is tried again until the question closes", async () => {
  const { question, daemon, moved, asked, listeners, clock } = page();
  daemon.view = new Unreached("the daemon did not answer");
  question.ask("stop", ROW, "needs");
  await moved(0);
  assert.equal(question.waits(), null);
  const looks = asked.length;
  daemon.view = { state: "ended", since: "t1" };
  await moved(AGAIN_MS);
  assert.equal(asked.length, looks + 1);
  assert.match(question.waits() ?? "", /^The session ended/);
  question.ask("pause", ROW, "needs");
  await moved(0);
  question.keep();
  assert.deepEqual([listeners.size, clock.waiting, question.asked.value], [0, 0, null]);
});

test("what is read for a question says nothing of the one that came after it", async () => {
  const { question, daemon, moved } = page();
  daemon.view = { state: "ended", since: "t1" };
  question.ask("stop", ROW, "needs");
  const looking = moved(0);
  daemon.view = { state: "running", since: "t0" };
  question.ask("stop", { ...ROW, id: SESSION.replace(/0$/, "1") }, "needs");
  await looking;
  assert.equal(question.over.value, null);
});

test("only a refusal of the first send says that nothing was done", () => {
  const problem = (error: string, message: string) => ({ error, message, parameter: null, cursor: null }) as unknown as ConstructorParameters<typeof Refused>[1];
  assert.deepEqual(broke("pause", new Refused(422, problem("command_refused", "The setting steer is off."))), { at: "refused", why: "Not paused. The setting steer is off." });
  assert.deepEqual(broke("stop", new Refused(404, problem("not_found", "No session has this id."))), { at: "refused", why: "Not stopped. No session has this id." });
  // A command is sent again where the first send broke, so a later refusal is not the whole story.
  for (const error of [
    new Unreached("the daemon did not answer"),
    new Refused(404, problem("not_found", "No session has this id."), true),
    new Refused(422, problem("command_refused", "The setting steer is off."), true),
    new Refused(401, null, true),
    new Refused(502, null),
  ]) {
    const stand = broke("stop", error);
    assert.equal(stand.at, "unknown");
    assert.match(saidOf("stop", stand), /may be stopped all the same/);
    assert.doesNotMatch(saidOf("stop", stand), /Not stopped/);
  }
});

test("the actions stand beside each session of Needs you and each agent with a live session, and what became of them at the foot of both panels", async () => {
  const { PARTS } = await renderer.module<typeof import("../../src/tabs/cockpit/parts.ts")>("/src/tabs/cockpit/parts.ts");
  const own = PARTS.filter((part) => part.name.startsWith("actions/"));
  assert.deepEqual(own.map(({ name, panel, place }) => [name, panel, place]), [
    ["actions/needs", "needs", "row"],
    ["actions/needs-became", "needs", "foot"],
    ["actions/rules", "needs", "foot"],
    ["actions/runs", "runs", "agent"],
    ["actions/runs-became", "runs", "foot"],
    ["actions/launch", "runs", "foot"],
    ["actions/budget", "spend", "foot"],
  ]);
});

test("a row of Needs you with no session that lives has no button, and one element for the panel to mark", async () => {
  const html = await drawn(renderer, "/src/tabs/cockpit/actions/Actions.vue", { id: null, item: "019af463-8f9b-7961-8203-040506070809", name: "Hive", run: "", node: null });
  assert.equal(html, "<div hidden></div>");
});

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("the control that sends is told what the person judged: the whole question, and another one where it changes", async () => {
  const { default: Send } = await renderer.module<{ default: Component & { setup(props: { about: string }, context: unknown): unknown } }>("/src/shell/send/Send.vue");
  const setup = Send.setup;
  const abouts: string[] = [];
  Send.setup = (props: { about: string }, context: unknown) => {
    abouts.push(props.about);
    return setup(props, context);
  };
  try {
    for (const action of ["stop", "pause"] as const) {
      for (const [row, where] of [[ROW, "one"], [ROW, "lost"], [{ ...ROW, name: "developer-1" }, "one"]] as const) {
        await drawn(renderer, "/src/tabs/cockpit/actions/Ask.vue", { asked: { action, row, panel: "needs" }, where, waits: null });
        assert.equal(abouts.at(-1), aboutOf(action, namesOf(row, where)));
      }
    }
  } finally {
    Send.setup = setup;
  }
  assert.equal(new Set(abouts).size, 6);
});

/** Every state of the question, by its name. */
const ASKS: [string, Action, Row, "one" | "lost" | "asking", string | null][] = [
  ["a stop asks once more", "stop", { ...ROW, number: 3, node: "w2" }, "one", null],
  ["a pause asks once more", "pause", ROW, "lost", null],
  ["a stop waits for the node", "stop", ROW, "asking", "The answer waits until the page knows the node."],
];

for (const [name, action, row, where, waits] of ASKS) {
  test(`the question: ${name}`, async (t) => {
    t.assert.snapshot(await drawn(renderer, "/src/tabs/cockpit/actions/Ask.vue", { asked: { action, row, panel: "needs" }, where, waits }), { serializers: [(value: unknown) => String(value)] });
  });
}

/** The row of a session of `panel`, and the place at its foot, after this command. */
async function drawnAfter(last: readonly [Action, Stand, Held["panel"]] | null, path: string, props: object): Promise<string> {
  const { commandsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/commands.ts")>("/src/tabs/cockpit/actions/commands.ts");
  const api = {};
  if (last !== null) {
    const [action, stand, panel] = last;
    const commands = commandsOf({ api, live: {}, clock: new HandClock() } as unknown as Parameters<typeof commandsOf>[0]);
    commands.held.value = new Map([[SESSION, { action, stand, panel, who: WHO }]]);
  }
  return drawn(renderer, path, { ...props }, api);
}

/** Every state of the buttons, by its name, after the last command. */
const STANDS: [string, (readonly [Action, Stand])?][] = [
  ["ready"],
  ["a stop on its way", ["stop", { at: "sending" }]],
  ["a pause on its way", ["pause", { at: "sending" }]],
  ["a stop is recorded", ["stop", { at: "taken" }]],
  ["a pause is recorded", ["pause", { at: "taken" }]],
  ["the session ended", ["stop", { at: "ended" }]],
  ["the daemon no longer knows the session", ["stop", { at: "gone" }]],
  ["the session did not end in time", ["stop", { at: "still", why: openOf(10, 10) }]],
  ["refused", ["stop", { at: "refused", why: "Not stopped. The setting steer is off." }]],
  ["not known", ["stop", broke("stop", new Unreached("the daemon did not answer"))]],
];

const STEER = "/src/tabs/cockpit/actions/Steer.vue";
for (const [name, last] of STANDS) {
  test(`the buttons: ${name}`, async (t) => {
    t.assert.snapshot(await drawnAfter(last === undefined ? null : [...last, "needs"], STEER, ROW), { serializers: [(value: unknown) => String(value)] });
  });
}

test("a row says nothing of a command that was asked for in the other panel, and the foot of that panel says it with its session", async () => {
  const last = ["stop", { at: "taken" }, "runs"] as const;
  assert.doesNotMatch(await drawnAfter(last, STEER, ROW), /The stop is recorded/);
  assert.match(await drawnAfter(last, STEER, { ...ROW, number: 3 }), /The stop is recorded/);
  const foot = (panel: string): Promise<string> => drawnAfter(last, "/src/tabs/cockpit/actions/Became.vue", { panel });
  assert.match(await foot("runs"), /Stop of <bdi>&quot;reviewer&quot;, .*The stop is recorded/);
  assert.doesNotMatch(await foot("needs"), /The stop is recorded/);
  // Both buttons are off while one is on its way from any panel, and the row says why in both.
  for (const row of [ROW, { ...ROW, number: 3 }]) {
    const html = await drawnAfter(["stop", { at: "sending" }, "runs"], STEER, row);
    assert.equal(html.match(/aria-disabled="true"/g)?.length, 2);
    assert.match(html, /<p class="became">Sending the stop\.<\/p>/);
  }
});

test("the question is drawn with what the page knows of the node, and where that is lost it says so", async () => {
  const { questionOf: ofPage } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/question.ts")>("/src/tabs/cockpit/actions/question.ts");
  for (const [nodes, says] of [[1, "the only one"], [2, "not known to this page"]] as const) {
    const api = { get: async (id: string) => (id === "nodes.list" ? { items: Array.from({ length: nodes }) } : { item: { state: "running", since: "t0" } }) };
    const clock = new HandClock();
    const question = ofPage({ api, live: { subscribe: () => () => undefined }, clock } as unknown as Parameters<typeof ofPage>[0]);
    question.ask("stop", ROW, "needs");
    await new Promise((done) => setImmediate(done));
    const html = await drawn(renderer, "/src/tabs/cockpit/actions/Became.vue", { panel: "needs" }, api);
    assert.match(html, new RegExp(`<dt>node</dt><dd><bdi>${says}</bdi>`));
    question.keep();
  }
});
