// The prompt from the conversation of a session: who takes one, what a key does, what became of one, and when the
// conversation holds it. The daemon is a fake that the test answers, and the clock is moved by hand.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { ref } from "vue";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { Accepted, EventPage, SessionView, Shown, TranscriptItem } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import { SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { isPrompt, sameWords } from "../../src/tabs/cockpit/actions/talk/held.ts";
import { doesOf } from "../../src/tabs/cockpit/actions/talk/keys.ts";
import { type Items, Prompts } from "../../src/tabs/cockpit/actions/talk/prompts.ts";
import { BY_HAND, closedOf, ENDED, LOST, NOT_KNOWN, startedBy, WORKER } from "../../src/tabs/cockpit/actions/talk/takes.ts";
import { BUSY, EMPTY, saidOfPrompt, STILL_RUNS, TOO_LONG, waitsOf } from "../../src/tabs/cockpit/actions/talk/words.ts";
import { standOf, TEXT_MOST } from "../../src/tabs/cockpit/actions/words.ts";
import type { Known } from "../../src/transcript/now/follow.ts";
import { drawn } from "../actions/within.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";

const TAKEN: Accepted = { command: "c", event: "e", cursor: "m1.ab.9" };
const OFF = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";
const refusal = (status: number, error: string, message: string, again = false): Refused => new Refused(status, { error, message } as never, again);
const press = (): Press => new Press("a control of a test");
const turn = (): Promise<void> => new Promise((done) => setImmediate(done));

const shown = (text: string, more: Partial<Shown> = {}): Shown => ({ text, bytes: new TextEncoder().encode(text).length, cut: false, masked: 0, ...more });
const said = (id: string, text: string | Shown, more: Partial<TranscriptItem> = {}): TranscriptItem => ({ id, by: "person", at: null, request: null, content: { kind: "words", text: typeof text === "string" ? shown(text) : text }, ...more });
const items = (...all: TranscriptItem[]): Items => ({ first: 0, end: all.length, at: (n) => all[n]! });
const NONE = items();
/** The daemon's time at which each prompt is sent. */
const SENT = Date.parse("2030-01-04T22:14:00.000Z");

/** The prompts of a page over a daemon that answers each command as `answers` gives, in turn. */
function page(...answers: (Accepted | Error | Promise<Accepted>)[]) {
  const sent: { route: string; values: object; body: unknown }[] = [];
  const clock = new HandClock();
  const api = {
    async command(by: Press, route: string, values: object, body: unknown): Promise<Accepted> {
      by.use();
      sent.push({ route, values, body });
      const answer = answers[sent.length - 1];
      if (answer === undefined) throw new Error("a command that the test does not answer");
      if (answer instanceof Error) throw answer;
      return answer;
    },
  };
  const prompts = new Prompts({ api, clock } as never);
  const stands = (session = "s1") => prompts.sent(session).map((one) => `${one.text}: ${one.stand.at}`);
  const says = async (text: string, held: Items = NONE): Promise<void> => {
    prompts.writes("s1", text);
    await prompts.send(press(), "s1", held, SENT);
  };
  return { prompts, sent, clock, stands, says };
}

test("Enter sends, and with another key held, in a word that is composed or on a keyboard of the screen it is the browser's", () => {
  const key = (more: object = {}) => ({ key: "Enter", keyCode: 13, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, isComposing: false, ...more });
  assert.equal(doesOf(key(), false), "send");
  for (const held of ["altKey", "ctrlKey", "metaKey", "shiftKey", "isComposing"]) assert.equal(doesOf(key({ [held]: true }), false), null, held);
  assert.equal(doesOf(key({ keyCode: 229 }), false), null, "the Enter that ends a word in Safari");
  assert.equal(doesOf(key(), true), null);
  for (const other of ["a", "Escape", "Tab", "ArrowUp", "/"]) assert.equal(doesOf(key({ key: other }), false), null, other);
});

const view = (state: string, more: object = {}): SessionView => ({ session: { id: "s1", end: null, placement: { kind: "chosen" } }, state, ...more }) as unknown as SessionView;
const known = (session: SessionView): Known => ({ session, agent: { agent: { name: "lead" } }, worker: null, tree: { run: { project_path: "shop", run: { name: "export" } } } }) as unknown as Known;
const S1 = { session: "s1", agent: null };

test("a session that ended, that is lost or that the person started takes no prompt, and neither does a worker in it", () => {
  for (const state of ["starting", "running", "waiting", "idle", "compacting", "other"]) assert.equal(closedOf(S1, known(view(state)), "hive"), null, state);
  assert.equal(closedOf(S1, known(view("ended")), "hive"), ENDED);
  assert.equal(closedOf(S1, known(view("idle", { session: { id: "s1", end: { at: "t", cause: { kind: "stopped" } } } })), "hive"), ENDED);
  assert.equal(closedOf(S1, known(view("lost")), "hive"), LOST);
  assert.equal(closedOf(S1, known(view("idle")), "hand"), BY_HAND);
  assert.equal(closedOf(S1, known(view("ended")), "hand"), ENDED, "that it ended is said first");
  assert.equal(closedOf(S1, known(view("idle")), null), null, "where the page does not know who started it, the daemon says it");
  assert.equal(closedOf({ session: "s1", agent: "a2" }, known(view("idle")), "hive"), WORKER);
  assert.equal(closedOf(S1, null, null), NOT_KNOWN);
});

test("who started a session is what its log says: a launch of Hive, or none among its first events", () => {
  const log = (...kinds: (string | null)[]) => ({ items: kinds.map((kind) => (kind === null ? { state: "unread" } : { state: "read", event: { kind } })) }) as unknown as EventPage;
  assert.equal(startedBy(log("session.launched", "session.started")), "hive");
  assert.equal(startedBy(log("session.started", "session.prompt_reached")), "hand");
  assert.equal(startedBy(log("session.started", null)), null, "an event that does not read may be the launch");
});

test("the words of a line are those that were sent, whatever its line ends, its length or the values in it", () => {
  assert.ok(sameWords("one\r\ntwo\n", shown("one\ntwo")));
  assert.ok(!sameWords("one two", shown("one")) && !sameWords("one", shown("one two")) && !sameWords(" one", shown("one")));
  // The start of a long text alone, by its length.
  const long = "é".repeat(50);
  assert.ok(sameWords(long, shown("é".repeat(20), { cut: true, bytes: 100 })));
  assert.ok(!sameWords(long, shown("é".repeat(20), { cut: true, bytes: 101 })), "another text with the same start");
  // A value of the vault stands as its handle.
  const masked = (text: string, cut = false): Shown => shown(text, { masked: 1, cut });
  assert.ok(sameWords("use s3cr3t now", masked("use vault:acme/db now")));
  assert.ok(sameWords("use s3cr3t-old", masked("use [vault:acme/db]-old")));
  assert.ok(sameWords("s3cr3t", masked("vault:acme/db")));
  assert.ok(sameWords("use s3cr3t now and then", masked("use vault:acme/db now", true)));
  for (const other of ["use s3cr3t later", "take s3cr3t now", "use s3cr3t now then"]) assert.ok(!sameWords(other, masked("use vault:acme/db now")), other);
});

test("a prompt is a line of the person, or one that does not say whose it is, and never the agent's", () => {
  for (const [by, is] of [["person", true], ["unstated", true], ["agent", false], ["harness", false], ["tool", false], ["caller", false]] as const) assert.equal(isPrompt(said("1", "go", { by }), "go"), is, by);
  assert.ok(!isPrompt(said("1", "go", { content: { kind: "thinking", text: shown("go") } }), "go"));
});

test("a prompt goes out once with its text as it was typed, leaves the field, and is sent until the conversation holds it", async () => {
  let answer: (taken: Accepted) => void = () => undefined;
  const { prompts, sent, stands } = page(new Promise((done) => (answer = done)));
  prompts.writes("s1", " two\nlines \n");
  const sending = prompts.send(press(), "s1", NONE, SENT);
  assert.deepEqual(stands(), [" two\nlines \n: sending"]);
  assert.equal(prompts.draft("s1"), "");
  // While it is on its way no other goes out, and what the person writes meanwhile stands.
  prompts.writes("s1", "next");
  await prompts.send(press(), "s1", NONE, SENT);
  assert.equal(prompts.draft("s1"), "next");
  assert.deepEqual(sent, [{ route: "sessions.prompt", values: { session: "s1" }, body: { text: " two\nlines \n" } }]);
  answer(TAKEN);
  await sending;
  assert.deepEqual(stands(), [" two\nlines \n: sent"]);
  prompts.saw("s1", items(said("1", "another"), said("2", "two\nlines", { by: "agent" })));
  assert.equal(stands().length, 1, "no line of it yet");
  prompts.saw("s1", items(said("3", " two\nlines")));
  assert.deepEqual(stands(), []);
  assert.deepEqual(stands("s2"), []);
});

test("an empty prompt is not sent", async () => {
  const { prompts, sent, says } = page();
  await says(" \n");
  assert.deepEqual([sent, prompts.draft("s1")], [[], " \n"]);
});

test("the same words sent twice are two lines, and a line from before the sending is none of them", async () => {
  const { prompts, stands, says } = page(TAKEN, TAKEN);
  const old = said("1", "go on");
  await says("go on", items(old));
  await says("go on", items(old));
  prompts.saw("s1", items(old));
  assert.equal(stands().length, 2);
  const at = (ms: number): string => new Date(SENT + ms).toISOString();
  // A line that an older page brings.
  prompts.saw("s1", items(said("0", "go on", { at: at(-60_000) }), old));
  assert.equal(stands().length, 2);
  prompts.saw("s1", items(old, said("2", "go on", { at: at(10) })));
  assert.equal(stands().length, 1);
  prompts.saw("s1", items(old, said("2", "go on", { at: at(10) })));
  assert.equal(stands().length, 1, "one line is one prompt");
  prompts.saw("s1", items(old, said("2", "go on", { at: at(10) }), said("3", "go on", { at: at(20) })));
  assert.deepEqual(stands(), []);
});

test("a prompt that is refused goes back into the field with the words of the daemon, until the next one is sent", async () => {
  for (const [error, why] of [
    [refusal(422, "command_refused", OFF), OFF],
    [refusal(404, "not_found", "No session that this daemon launched and holds has the id s1."), "No session that this daemon launched and holds has the id s1."],
    [refusal(409, "command_conflict", "This id came before."), "This id came before."],
    [refusal(501, "not_built", "Not served."), "Not served."],
    [refusal(503, "busy", "The writer of the log has too many jobs waiting."), "The writer of the log has too many jobs waiting."],
    [new Refused(413, null), "The daemon answered 413."],
  ] as const) {
    const { prompts, stands, says, sent } = page(error, TAKEN);
    await says("mend it");
    assert.deepEqual([stands(), prompts.draft("s1"), prompts.refused("s1")], [[], "mend it", why]);
    assert.equal(sent.length, 1, "nothing is sent again by itself");
    prompts.saw("s1", items(said("1", "mend it")));
    assert.equal(prompts.draft("s1"), "mend it");
    await prompts.send(press(), "s1", NONE, SENT);
    assert.equal(prompts.refused("s1"), null);
  }
});

test("where the person wrote others meanwhile, the words of a refused prompt stand beside them until they are taken back", async () => {
  let fail: (error: Error) => void = () => undefined;
  const { prompts, stands } = page(new Promise((_, no) => (fail = no)));
  prompts.writes("s1", "first");
  const sending = prompts.send(press(), "s1", NONE, SENT);
  prompts.writes("s1", "second");
  fail(refusal(422, "command_refused", OFF));
  await sending;
  assert.deepEqual([stands(), prompts.draft("s1"), prompts.refused("s1")], [["first: refused"], "second", null]);
  prompts.saw("s1", items(said("1", "first")));
  assert.equal(stands().length, 1, "it was never sent, so no line is its own");
  prompts.takeBack("s1", prompts.sent("s1")[0]!.nth);
  assert.deepEqual([stands(), prompts.draft("s1")], [[], "first\n\nsecond"]);
});

test("a prompt with no answer is not known to be sent, and goes once the conversation holds it", async () => {
  for (const error of [new Unreached("no"), refusal(500, "internal", "A fault."), refusal(422, "command_refused", OFF, true), refusal(503, "busy", "Full.", true)]) {
    assert.equal(standOf(error).at, "unknown");
    const { prompts, stands, says, sent } = page(error);
    await says("mend it");
    assert.deepEqual([stands(), prompts.draft("s1"), sent.length], [["mend it: unknown"], "", 1], "its words are not offered as if they were not sent");
    prompts.saw("s1", items(said("1", "mend it")));
    assert.deepEqual(stands(), []);
  }
});

test("an answer that does not come in time is not known, and one that comes late still counts", async () => {
  let answer: (taken: Accepted) => void = () => undefined;
  const { prompts, clock, stands } = page(new Promise((done) => (answer = done)));
  const by = press();
  prompts.writes("s1", "mend it");
  const sending = prompts.send(by, "s1", NONE, SENT);
  clock.move(SEND_MS);
  assert.deepEqual(stands(), ["mend it: unknown"]);
  assert.ok(by.givenUp, "the client sends it no second time");
  answer(TAKEN);
  await sending;
  await turn();
  assert.deepEqual(stands(), ["mend it: sent"]);
  prompts.putAway("s1", prompts.sent("s1")[0]!.nth);
  assert.deepEqual(stands(), []);
});

test("what is said of a prompt says that the session took it up only where the harness said so", () => {
  const all = [
    saidOfPrompt({ at: "sending" }, null),
    ...["running", "waiting", "compacting", "idle", "ended"].map((state) => saidOfPrompt({ at: "sent" }, view(state))),
    ...["running", "idle", "ended"].map((state) => saidOfPrompt({ at: "taken" }, view(state))),
    saidOfPrompt({ at: "refused", why: OFF }, null),
    saidOfPrompt({ at: "unknown", why: "The daemon did not answer." }, null),
  ];
  assert.deepEqual(all, [
    "Sending the prompt.",
    ...Array<string>(3).fill("Sent. The session is in a turn, and takes it up when it gets to it. It stands here until the conversation holds it."),
    "Sent. It stands here until the conversation holds it.",
    "Sent, and the session ended before the conversation showed it.",
    ...Array<string>(2).fill("Taken up by the session. It stands here until the conversation holds it."),
    "Taken up, and the session ended before the conversation showed it.",
    `Not sent. ${OFF}`,
    "It is not known whether the prompt was sent. The daemon did not answer. Look whether the conversation shows it before you send it again.",
  ]);
  assert.ok(all.every((words) => !/received|delivered|arrived|agent|model/.test(words)));
});

test("a prompt waits while it is empty, longer than the API takes, or another command is on its way", () => {
  assert.equal(waitsOf("go", false), null);
  assert.equal(waitsOf(" \n", true), EMPTY);
  assert.equal(waitsOf("go", true), BUSY);
  // Its length is that of its JSON, in bytes.
  assert.equal(waitsOf("x".repeat(TEXT_MOST - 2), false), null);
  assert.equal(waitsOf("x".repeat(TEXT_MOST - 1), false), TOO_LONG);
  assert.equal(waitsOf("\n".repeat(TEXT_MOST / 2) + "x", false), TOO_LONG);
});

let renderer: Renderer;
const window = Object.getOwnPropertyDescriptor(globalThis, "window");
before(async () => {
  renderer = await Renderer.start();
  Object.defineProperty(globalThis, "window", { configurable: true, value: {} });
});
after(async () => {
  if (window === undefined) Reflect.deleteProperty(globalThis, "window");
  else Object.defineProperty(globalThis, "window", window);
  await renderer.close();
});

const talk = { held: NONE, changes: ref(0) };
const FIELD = "/src/tabs/cockpit/actions/talk/Field.vue";
const WAY = "/src/tabs/cockpit/actions/talk/OnTheWay.vue";
const given = (state: string, agent: string | null = null) => ({ whose: { session: "s1", agent }, known: known(view(state)), behind: false, talk });

test("the field stands where the session takes a prompt, and where it takes none its reason stands there with what was written", async () => {
  const { promptsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/talk/prompts.ts")>("/src/tabs/cockpit/actions/talk/prompts.ts");
  const api = {};
  const open = await drawn(renderer, FIELD, given("idle"), api);
  assert.match(open, /<label for="([^"]+)">Prompt<\/label><textarea id="\1" rows="2"/);
  assert.match(open, /role="status">Enter sends\. Shift and Enter begin a line\.<\/p>/);
  assert.ok((await drawn(renderer, FIELD, given("running"))).includes("begin a line. A turn runs: a prompt goes to the session after the tool that runs now, or after the turn.</p>"));
  assert.match(open, /<button type="submit" aria-disabled="true">Send<\/button>/, "there is nothing to send yet");
  assert.match(open, /aria-label="Interrupt &quot;lead&quot;, &quot;shop\/export&quot;, session s1" type="button" aria-disabled="true">Interrupt</, "no turn runs");
  promptsOf({ api } as never).writes("s1", "</textarea><b>x");
  const written = await drawn(renderer, FIELD, given("idle"), api);
  assert.ok(written.includes("&lt;/textarea&gt;&lt;b&gt;x</textarea>") && /<button type="submit">Send/.test(written), written);
  assert.match(await drawn(renderer, FIELD, given("running"), api), /session s1" type="button">Interrupt<\/button>/);
  const ended = await drawn(renderer, FIELD, given("ended"), api);
  assert.ok(ended.includes(ENDED) && ended.includes("readonly") && ended.includes("&lt;b&gt;x</textarea>") && !ended.includes("<button"), ended);
  const worker = await drawn(renderer, FIELD, given("idle", "a2"), api);
  assert.ok(worker.includes(WORKER) && !worker.includes("<textarea"), worker);
});

test("a prompt on its way is drawn as text, with what the person may do where it goes no further by itself", async () => {
  const { promptsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/talk/prompts.ts")>("/src/tabs/cockpit/actions/talk/prompts.ts");
  const clock = new HandClock();
  for (const [answer, buttons] of [[TAKEN, 0], [new Unreached("no"), 2]] as const) {
    const api = { command: async () => { if (answer instanceof Error) throw answer; return answer; } };
    const prompts = promptsOf({ api, clock } as never);
    prompts.writes("s1", "<b>go</b>\u{1b}[31m\u{202e}");
    await prompts.send(press(), "s1", NONE, SENT);
    const html = await drawn(renderer, WAY, given("idle"), api);
    assert.ok(html.includes("&lt;b&gt;go&lt;/b&gt;\\u{1b}[31m\\u{202e}") && !html.includes("\u{1b}") && !html.includes("\u{202e}"), html);
    assert.equal(html.split("<button").length - 1, buttons, html);
    assert.ok(!(await drawn(renderer, WAY, given("idle", "a2"), api)).includes("<article"), "the conversation of a worker shows none");
    if (answer instanceof Error) continue;
    prompts.tookUp("s1", prompts.sent("s1")[0]!.nth);
    const taken = await drawn(renderer, WAY, given("running"), api);
    assert.ok(taken.includes('data-sent="taken"') && taken.includes("Taken up by the session.") && !taken.includes("<button"), taken);
    assert.ok((await drawn(renderer, WAY, given("ended"), api)).includes("<button"), "where the session ended its words can be taken back");
    prompts.saw("s1", items(said("1", "<b>go</b>\u{1b}[31m\u{202e}")));
    assert.deepEqual(prompts.sent("s1"), [], "the line of the conversation stands alone");
  }
});

test("an interrupt says that a prompt begins after it only where one waits that is not taken up", async () => {
  const { promptsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/talk/prompts.ts")>("/src/tabs/cockpit/actions/talk/prompts.ts");
  const { commandsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/commands.ts")>("/src/tabs/cockpit/actions/commands.ts");
  const clock = new HandClock();
  const api = { command: async () => TAKEN };
  const shell = { api, clock, live: { subscribe: () => () => undefined } } as never;
  const prompts = promptsOf(shell);
  commandsOf(shell).held.value = new Map([["s1", { action: "interrupt", stand: { at: "taken" } }]]) as never;
  const says = async (): Promise<boolean> => (await drawn(renderer, FIELD, given("running"), api)).includes(STILL_RUNS);
  assert.equal(await says(), false);
  prompts.writes("s1", "go on");
  await prompts.send(press(), "s1", NONE, SENT);
  assert.equal(await says(), true);
  prompts.tookUp("s1", prompts.sent("s1")[0]!.nth);
  assert.equal(await says(), false);
});
