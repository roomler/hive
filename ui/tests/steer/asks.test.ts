// What a session asks the person: how a question of the session is told from a permission, what its choices make of
// the one text that answers it, and which items stand in a conversation. The daemon is a fake that the test answers.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { ref } from "vue";

import type { InboxItemView } from "../../src/api/generated.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { answerOf, NOT_KNOWN, offerOf, wordsWait } from "../../src/tabs/cockpit/actions/answer.ts";
import { type Asks, askSaid, asksOf, chosenIn, pressed } from "../../src/tabs/cockpit/actions/asked.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { isOf, overItem, RunAsks } from "../../src/tabs/cockpit/actions/talk/asks.ts";
import { ASKED } from "../../src/tabs/cockpit/actions/talk/words.ts";
import { drawn } from "../actions/within.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";

const SENTENCE = "A session asks the person a question with the tool AskUserQuestion, for this call:";
const BASKET = { question: "Which basket?", header: "Basket", options: [{ label: "Red", description: "The large one" }, { label: "Green", description: "The small one" }], multiSelect: false };
const FRUIT = { question: "Which fruit?", header: "Fruit", options: [{ label: "Apples" }, { label: "Pears" }, { label: "Plums" }], multiSelect: true };
const call = (...questions: object[]): string => `${SENTENCE}\n${JSON.stringify({ questions })}`;
const words = (text: string, cut = false) => ({ text, cut });

/** A permission, or a question of the session, whose first option is of these words. */
function item(first: string, question: string, more: Partial<InboxItemView> = {}): InboxItemView {
  return {
    item: "i1",
    number: 7,
    kind: { kind: "permission", request: "e1" },
    options: [{}, {}],
    raised_at: "2030-01-04T22:14:00Z",
    state: "open",
    blocked: 0,
    unpriced: false,
    way: { kind: "hook" },
    session: "s1",
    agent: "a1",
    answer: null,
    said: { question: words(question), options: [{ text: words(first), then: words("It goes on.") }, { text: words("deny"), then: words("It is told so.") }], answer: null },
    ...more,
  } as unknown as InboxItemView;
}

test("a question of the session is told by the word of its first option, takes words and a refusal, and offers no yes", () => {
  const asked = item("answer", call(BASKET));
  const offer = offerOf(asked);
  assert.deepEqual(offer.options.map((option) => option.text?.words), ["deny"]);
  assert.ok(offer.words && offer.asks !== null && offer.only === null);
  // The words go with the place of the first option, also a number alone.
  for (const text of ["Red", "2"]) {
    assert.equal(wordsWait(asked, text), null);
    assert.deepEqual(answerOf(asked, null, ` ${text}\n`), { action: "answer", on: "i1", body: { choice: 0, text, seen: null } });
  }
  assert.deepEqual(answerOf(asked, 1, "left out"), { action: "answer", on: "i1", body: { choice: 1, text: null, seen: null } });
  assert.equal(answerOf(asked, 0, "x"), null, "a yes answers nothing");
  assert.equal(answerOf(asked, null, " "), null);
  // A permission takes yes or no and no words, whatever its question says.
  const permission = item("allow", call(BASKET));
  assert.deepEqual([offerOf(permission).words, offerOf(permission).asks, offerOf(permission).options.length], [false, null, 2]);
  assert.equal(answerOf(permission, null, "Red"), null);
  assert.equal(offerOf(item("Answer", call(BASKET))).only, NOT_KNOWN);
  assert.equal(offerOf(item("answer", call(BASKET), { kind: { kind: "question" } })).asks, null, "an item of another kind keeps its own options");
});

test("the questions of a call are read from its last line, and a call of another form is shown as its text", () => {
  const read = asksOf(call(BASKET, FRUIT))!;
  assert.deepEqual(read.questions.map((one) => [one.header?.words, one.question.words, one.several, one.choices.map((choice) => [choice.label.words, choice.description?.words ?? null])]), [
    ["Basket", "Which basket?", false, [["Red", "The large one"], ["Green", "The small one"]]],
    ["Fruit", "Which fruit?", true, [["Apples", null], ["Pears", null], ["Plums", null]]],
  ]);
  assert.equal(read.more, false);
  assert.equal(asksOf(call({ question: "How many?" }))!.questions[0]!.choices.length, 0, "a question with no choice");
  for (const more of [{ ...BASKET, note: "x" }, { ...BASKET, options: [{ label: "Red", preview: "x" }] }]) assert.equal(asksOf(call(more))!.more, true, "what is not drawn is not left out in silence");
  assert.equal(asksOf(`${SENTENCE}\n${JSON.stringify({ questions: [BASKET], metadata: {} })}`)!.more, true);
  for (const other of [SENTENCE, `${SENTENCE}\n{"questions":[{"question":"cut he`, call(), call({ header: "x" }), call({ question: 3 }), call({ question: "x", options: "y" }), call({ question: "x", options: [{}] }), call({ question: "x", options: ["Red"] }), `${SENTENCE}\n[]`, `${SENTENCE}\nnull`]) {
    assert.equal(asksOf(other), null, other);
  }
  // Where it does not read, or was cut, the person answers in words all the same.
  for (const one of [item("answer", SENTENCE), item("answer", call(BASKET), { said: { question: words(call(BASKET), true), options: [{ text: words("answer") }, { text: words("deny") }] } as never })]) {
    assert.deepEqual([offerOf(one).asks, offerOf(one).words], [{ read: null }, true]);
  }
  const hidden = asksOf(call({ question: "a\u{202e}b\u{1b}[31m", options: [{ label: "\u{200b}x" }] }))!;
  assert.deepEqual([hidden.questions[0]!.question.words, pressed(hidden, "", 0, 0)], ["a\\u{202e}b\\u{1b}[31m", "\\u{200b}x"], "the person sends what they see");
});

/** What the field holds after each press on a choice. */
function presses(asks: Asks, draft: string, ...each: [number, number][]): string[] {
  return each.map(([question, choice]) => (draft = pressed(asks, draft, question, choice)));
}

test("the choices make one text, and take no word of the person's own away", () => {
  const one = asksOf(call(BASKET))!;
  const two = asksOf(call(BASKET, FRUIT))!;
  assert.deepEqual([askSaid(one), askSaid(two), askSaid(null)], ["The session asks you.", "The session asks you. It asks 2 questions in one call, and one text answers all of them.", "The session asks you."]);
  assert.deepEqual(presses(one, "", [0, 0], [0, 1], [0, 1]), ["Red", "Green", ""], "one choice takes the place of the other, and a second press takes it back");
  assert.deepEqual(presses(two, "", [1, 2], [1, 0], [0, 1], [1, 2], [1, 0]), ["Fruit: Plums", "Fruit: Apples, Plums", "Basket: Green\nFruit: Apples, Plums", "Basket: Green\nFruit: Apples", "Basket: Green"]);
  assert.deepEqual(presses(one, "Any, but not the last", [0, 0], [0, 0]), ["Any, but not the last\nRed", "Any, but not the last"]);
  assert.deepEqual(presses(one, "Red\nok", [0, 1], [0, 1]), ["Green\nok", "ok"], "a line that the person wrote after it stays, and the choice does not");
  assert.deepEqual(presses(one, "Red\nGreen", [0, 1], [0, 1]), ["Red", "Green"], "a line of each goes by itself");
  assert.deepEqual(presses(one, "Red\nok\nRed", [0, 1]), ["Green\nok"]);
  assert.deepEqual(presses(one, "ok\n", [0, 0]), ["ok\nRed"]);
  assert.deepEqual(presses(two, "ok", [0, 0], [1, 1]), ["ok\nBasket: Red", "ok\nBasket: Red\nFruit: Pears"], "each choice says of which question it is");
  assert.deepEqual(presses(two, "Fruit: Pears\nFruit: Plums", [1, 0], [1, 2]), ["Fruit: Apples, Pears\nFruit: Plums", "Fruit: Apples, Pears"]);
  assert.deepEqual(presses(asksOf(call({ question: "x", options: [{ label: "y" }] }, FRUIT))!, "", [0, 0]), ["Question 1: y"]);
  assert.deepEqual(presses(asksOf(call(FRUIT, FRUIT))!, "", [1, 0]), ["Question 2: Apples"], "two questions of one name go by their numbers");
});

test("a choice counts as chosen where a line of the field is made of it, whoever wrote it", () => {
  const one = asksOf(call(BASKET))!;
  for (const draft of ["Red", " Red ", "My own words\nRed", "Red\nand nothing else"]) assert.deepEqual(chosenIn(one, draft), [[0, 0]], draft);
  for (const draft of ["", "Neither", "Reddish", "Not Red", "red", "Red, please", "Red,", "Red; Green"]) assert.deepEqual(chosenIn(one, draft), [], draft);
  const two = asksOf(call({ ...BASKET, options: [{ label: "Apples" }, { label: "Yes" }] }, { ...FRUIT, options: [{ label: "Apples" }, { label: "Yes" }, { label: "Plums" }] }))!;
  assert.deepEqual(chosenIn(two, "Fruit: Apples, Plums"), [[1, 0], [1, 2]], "a line with the name of one question is no answer to the other");
  assert.deepEqual(chosenIn(two, "Fruit: Apples, Yes"), [[1, 0], [1, 1]], "at no place of the line");
  assert.deepEqual(chosenIn(two, "Basket: Apples\nFruit: Plums"), [[0, 0], [1, 2]]);
  assert.deepEqual(chosenIn(two, "Plums"), [[1, 2]], "without a name it is of the only question that has it");
  assert.deepEqual(chosenIn(two, "Yes"), [], "and of none where two have it");
  const longer = asksOf(call({ ...FRUIT, header: "A" }, { ...FRUIT, header: "A: B" }))!;
  assert.deepEqual(chosenIn(longer, pressed(longer, "", 1, 0)), [[1, 0]]);
  const signs = asksOf(call({ question: "x", multiSelect: true, options: [{ label: "a" }, { label: "a, b\nc" }, { label: "" }, { label: "b" }] }))!;
  assert.deepEqual(presses(signs, "", [0, 1], [0, 0], [0, 2]), ["a, b c", "a, a, b c", "a, a, b c"], "whatever signs its words hold");
  assert.deepEqual(chosenIn(signs, "a, a, b c"), [[0, 0], [0, 1]]);
});

test("a conversation shows the items of its session that wait, that of a worker those of the worker, and none that says that a turn is done", () => {
  const session = { session: "s1", agent: null };
  const worker = { session: "s1", agent: "a2" };
  const one = item("allow", "x");
  assert.ok(isOf(one, session) && !isOf(one, worker) && isOf({ ...one, agent: "a2" }, worker) && isOf({ ...one, agent: "a2" }, session));
  assert.ok(isOf({ ...one, state: "taken" }, session), "a rule answered it, and the person may overturn that");
  for (const other of [{ ...one, session: "s2" }, { ...one, state: "answered" as const }, { ...one, state: "answered" as const, answer: { event: "e", at: "2027-01-15T21:00:00Z", by: { kind: "person", person: "p" }, choice: 0, went: { kind: "needs_words" as const } } }, { ...one, state: "withdrawn" as const }, { ...one, kind: { kind: "done" as const } }]) assert.ok(!isOf(other as InboxItemView, session));
  assert.deepEqual([overItem(one), overItem(item("answer", "x")), overItem({ ...one, kind: { kind: "plan" } } as InboxItemView)], ["The session asks for your permission.", "The session asks you.", "The session needs you."]);
});

test("the items of a run are read page by page as the live stream marks something, once for all that draws them, and a read that fails says so", async () => {
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const asked: unknown[] = [];
  let pages: (object | Error)[] = [];
  const api = {
    async get(id: string, ask: { query: object }) {
      asked.push([id, ask.query]);
      const page = pages.shift();
      if (page === undefined || page instanceof Error) throw page ?? new Error("a read that the test does not answer");
      return page;
    },
  };
  const live = { subscribe: (listener: (mark: Mark) => void) => (listeners.add(listener), () => listeners.delete(listener)) };
  const asks = new RunAsks({ api, clock, live } as never, "r1");
  const moved = async (ms: number): Promise<void> => {
    clock.move(ms);
    for (let turn = 0; turn < 5; turn += 1) await new Promise((done) => setImmediate(done));
  };
  pages = [{ items: [item("allow", "a")], next: "p2" }, { items: [item("answer", "b")], next: null }];
  const leave = [asks.uses(), asks.uses()];
  await moved(0);
  assert.deepEqual(asked, [["inbox.list", { run: "r1", limit: 200 }], ["inbox.list", { run: "r1", limit: 200, next: "p2" }]]);
  assert.equal(asks.items.value.length, 2);
  pages = [new Error("no")];
  for (const listener of listeners) listener(all());
  await moved(RELOAD_GAP_MS);
  assert.deepEqual([asks.items.value.length, asks.unread.value], [2, true], "what was read stands");
  pages = [{ items: [], next: null }];
  await moved(AGAIN_MS);
  assert.deepEqual([asks.items.value.length, asks.unread.value], [0, false]);
  leave[0]!();
  assert.equal(listeners.size, 1);
  leave[1]!();
  assert.equal(listeners.size, 0, "nothing asks once nothing draws them");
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

const DIALOG = "/src/tabs/cockpit/actions/Item.vue";
const dialog = (one: InboxItemView, draft = "") =>
  drawn(renderer, DIALOG, { asked: { row: { item: "i1", id: "s1", name: "lead", node: "w2" }, deed: "answer", place: "conversation" }, stand: { at: "read", item: one, daemon: 0, page: 0 }, where: "one", waits: null, draft });

test("the dialog of a question shows each question with its choices as text, and buttons that name them by number alone", async () => {
  const html = await dialog(item("answer", call({ ...BASKET, question: "Which <b>basket</b>?" }, FRUIT)));
  assert.ok(html.includes("one text answers all of them") && html.includes("Which &lt;b&gt;basket&lt;/b&gt;?") && !html.includes("<b>"), html);
  assert.deepEqual([...html.matchAll(/<button[^>]*>([^<]*)<\/button>/g)].map((button) => button[1]), ["Choose 1", "Choose 2", "Choose 1", "Choose 2", "Choose 3", "Give no answer", "Send", "Close"]);
  assert.ok(html.includes("Your answer <textarea") && html.includes("more than one may be chosen") && !html.includes(SENTENCE));
  const raw = await dialog(item("answer", `${SENTENCE}\nnot a call`));
  assert.ok(raw.includes("not a call") && raw.includes("Your answer <textarea") && !raw.includes("Choose"), raw);
  const permission = await dialog(item("allow", "May it run?"));
  assert.ok(!permission.includes("<textarea"), "a permission takes no words");
});

test("a conversation shows what waits over its field, with the way to answer, and the field says that a prompt waits behind it", async () => {
  const { asksOfRun } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/talk/asks.ts")>("/src/tabs/cockpit/actions/talk/asks.ts");
  const known = { session: { session: { id: "s1", end: null, placement: { kind: "chosen" } }, run: "r1", state: "waiting" }, agent: { agent: { name: "lead" } }, worker: null, tree: { run: { project_path: "shop", run: { name: "export" } } } };
  const given = { whose: { session: "s1", agent: null }, known, behind: false, talk: { held: { first: 0, end: 0 }, changes: ref(0) } };
  const api = {};
  const shell = { api, clock: new HandClock(), installation: ref({ serves: ["inbox"] }), live: { subscribe: () => () => undefined } };
  asksOfRun(shell as never, "r1")!.items.value = [item("answer", call(BASKET)), item("allow", "May <i>it</i> run?", { item: "i2" }), item("allow", "Another session", { item: "i3", session: "s2" })];
  const html = await drawn(renderer, "/src/tabs/cockpit/actions/talk/Asks.vue", given, api);
  assert.equal(html.split("data-ask=").length - 1, 2, html);
  assert.ok(html.includes("The session asks you.") && html.includes("Which basket?\n  1. Red\n  2. Green") && html.includes("The session asks for your permission.") && html.includes("May &lt;i&gt;it&lt;/i&gt; run?"), html);
  assert.equal(html.split(">Answer</button>").length - 1, 2);
  assert.ok((await drawn(renderer, "/src/tabs/cockpit/actions/talk/Field.vue", given, api)).includes(ASKED));
  assert.equal(asksOfRun({ ...shell, api: {}, installation: ref({ serves: [] }) } as never, "r1"), null, "a daemon without an inbox is not asked");
});
