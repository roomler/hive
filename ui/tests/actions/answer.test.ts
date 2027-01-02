// The answer to an item of the inbox and putting it aside, in the Cockpit: what the page reads and sends
// and what it says after it, and the buttons and the dialog drawn in every state. The daemon is a fake
// that the test answers; the clicks of a person are the flows of `ends/`.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { ref } from "vue";

import { Refused, Unreached } from "../../src/api/client.ts";
import { Press } from "../../src/api/press.ts";
import type { Accepted, InboxItemView, Words } from "../../src/api/generated.ts";
import { aboutOf, answerOf, asideOf, BY_PLACE, GIVEN, type ItemDeed, itemNames, type ItemRow, itemSaid, MAY_BE_LATE, NO_ITEM, NO_REFUSAL, NO_YES, NOT_KNOWN, NOT_SENT, offerOf, overAnswer, REFUSAL_ALONE, TERMINAL, wordsWait } from "../../src/tabs/cockpit/actions/answer.ts";
import { Answering, type Read } from "../../src/tabs/cockpit/actions/answering.ts";
import { Commands, followedOf, type Held, isOver, type Order, SEND_MS, wordsOf } from "../../src/tabs/cockpit/actions/commands.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { inside, RESTS_MS, Sight } from "../../src/tabs/cockpit/actions/sight.ts";
import { ANOTHER, ARRIVED, NONE, NOT_KNOWN as NOT_SURE, OTHER, SURE_MS, TELLS } from "../../src/tabs/cockpit/actions/late.ts";
import { ALARMS, CONFLICT, MAY_STAND, TOO_LATE } from "../../src/tabs/cockpit/actions/steer.ts";
import { wentSaid, type WentWord } from "../../src/tabs/cockpit/model/went.ts";
import { cutHere, MISSING, NO_TEXT, NO_THEN, PARTIAL, READ_FIRST } from "../../src/tabs/cockpit/model/rows.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { drawn as under } from "./within.ts";

const ITEM = "01b8eef3-1bc0-70d5-85e9-000000000001";
const ROW: ItemRow = { item: ITEM, id: "019af232-b200-7301-8000-000000000000", name: "reviewer", run: "shop/export-214", node: "w2" };
const TAKEN: Accepted = { command: "c", event: "e", cursor: "m1.ab.9" };
const AT = "2027-01-15T21:00:00Z";
const BODY = { hash: "sha256:00", bytes: 1 } as unknown as InboxItemView["question"];

const words = (text: string, cut = false): Words => ({ text, cut });

/** An item with two options. */
function item(more: Partial<InboxItemView> = {}): InboxItemView {
  return {
    item: ITEM,
    number: 3,
    kind: { kind: "question" },
    question: BODY,
    options: [{}, {}] as InboxItemView["options"],
    raised_at: AT,
    state: "open",
    blocked: 0,
    unpriced: false,
    way: { kind: "session" },
    said: { question: words("Keep the retry?"), options: [{ text: words("Keep it"), then: words("Nothing moves.") }, { text: words("Drop it"), then: null }], answer: null },
    recommended: 1,
    ...more,
  };
}


/** A permission with these words, its options by their texts. */
function permission(question: string | null, ...texts: (string | null)[]): InboxItemView {
  const option = (text: string | null): { text: Words | null; then: Words | null } => ({ text: text === null ? null : words(text), then: words("What follows.") });
  return item({
    kind: { kind: "permission", request: "r" },
    recommended: null,
    options: texts.map(() => ({})) as InboxItemView["options"],
    said: { question: question === null ? null : words(question), options: texts.map(option), answer: null },
  });
}

const IN_FORCE = { event: "e1", at: AT, by: { kind: "person" }, choice: 1 } as unknown as NonNullable<InboxItemView["answer"]>;
const BY_RULE = { ...IN_FORCE, by: { kind: "rule", rule: "late-yes" } } as unknown as NonNullable<InboxItemView["answer"]>;

/** A permission that was answered with an option, by its place, and whose answer came as far as `word`. */
function answered(word: string, choice = 0, by: "person" | "rule" = "person", of = permission("rm -r build", "allow", "deny")): InboxItemView {
  const answer = { ...(by === "rule" ? BY_RULE : IN_FORCE), choice, went: { kind: word } } as unknown as NonNullable<InboxItemView["answer"]>;
  return { ...of, state: "answered", answer };
}

/** What the dialog says of an item that has another answer in force than the one that the person reads. */
const MEANWHILE = "This item was answered meanwhile. Close it and open it again to read that answer before you give another.";

/** The page over a daemon that holds one item, and answers each command as the test says. */
function page(first: InboxItemView = item()) {
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const daemon = { item: first as InboxItemView | Error | Promise<InboxItemView>, command: TAKEN as Accepted | Error | Promise<Accepted>, nodes: 1, isMoving: false };
  const sent: string[] = [];
  let reads = 0;
  const api = {
    get: async (id: string) => {
      if (id === "nodes.list") return { items: Array.from({ length: daemon.nodes }, () => ({})) };
      assert.equal(id, "inbox.get");
      reads += 1;
      if (daemon.item instanceof Error) throw daemon.item;
      // The daemon's time stands still but where a test counts by it.
      return { at: daemon.isMoving ? new Date(Date.parse(AT) + clock.now()).toISOString() : AT, cursor: "m1.ab.8", item: await daemon.item };
    },
    command: async (press: Press, id: string, path: { item: string }, body: object) => {
      press.use();
      sent.push(`${id} ${path.item} ${JSON.stringify(body)}`);
      if (daemon.command instanceof Error) throw daemon.command;
      return daemon.command;
    },
  };
  const live = {
    isHidden: ref(false),
    subscribe: (listener: (mark: Mark) => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
  const given = { api, live, clock } as unknown as ConstructorParameters<typeof Commands>[0];
  const commands = new Commands(given);
  const answering = new Answering(given, commands);
  const settles = async (): Promise<void> => {
    for (let turn = 0; turn < 20; turn += 1) await Promise.resolve();
  };
  const moved = async (ms: number): Promise<void> => {
    await settles();
    clock.move(ms);
    await settles();
  };
  /** The live stream marks the inbox as stale. */
  const marked = async (): Promise<void> => {
    for (const listener of listeners) listener(all());
    await moved(RELOAD_GAP_MS);
  };
  const open = async (deed: ItemDeed = "answer", row: ItemRow = ROW): Promise<void> => {
    answering.open(deed, row);
    // Two looks stand apart by the pace of the shell.
    await moved(RELOAD_GAP_MS);
  };
  const press = (): Press => new Press("a control of a test");
  const answer = async (choice: number | null): Promise<void> => {
    answering.answer(press(), choice);
    await settles();
  };
  const said = (): string | undefined => commands.news.value?.text;
  return { answering, commands, daemon, live, sent, said, open, answer, press, moved, marked, settles, clock, listeners, reads: () => reads };
}

const WHO = 'item 3 of "reviewer", "shop/export-214", session 00000000, node "w2"';
const sent = (body: object): string => `inbox.answer ${ITEM} ${JSON.stringify(body)}`;
const refused = (status: number, message: string, again = false): Refused =>
  new Refused(status, { error: status === 409 ? "command_conflict" : "command_refused", message, parameter: null, cursor: null }, again);

const refusedCredential = (): Refused => new Refused(401, { error: "token_refused", message: "the credential is refused", parameter: null, cursor: null } as ConstructorParameters<typeof Refused>[1], false);

test("what became of an answer from a conversation is said in that of its session alone", async () => {
  const { answering, commands, daemon, answer, moved, open } = page(item({ session: "s1" }));
  for (const [action, does] of [["answer", () => answer(0)], ["aside", async () => answering.aside(new Press("a control of a test"), 30)]] as const) {
    answering.open(action, ROW, "conversation");
    await moved(RELOAD_GAP_MS);
    await does();
    await moved(0);
    assert.deepEqual(commands.ofAnswers("s1").map(([on, held]) => [on, held.action, held.stand.at]), [[ITEM, action, "taken"]]);
    assert.deepEqual(commands.ofAnswers("s2"), [], "the conversation of another session says nothing of it");
    assert.equal(commands.news.value?.of, "s1");
  }
  // One that is followed, in the place of another answer, keeps its session.
  daemon.item = { ...answered("not_reached"), session: "s1" };
  answering.open("answer", ROW, "conversation");
  await moved(RELOAD_GAP_MS);
  await answer(1);
  assert.deepEqual(commands.ofAnswers("s1").map(([on]) => on), [followedOf(ITEM)]);
  // What was asked for in the Cockpit stands there, and what became of a stop stands over the field.
  daemon.item = item({ session: "s1" });
  await open();
  await answer(0);
  await commands.send(new Press("a control of a test"), { action: "stop", on: "s1" }, { who: "this session", panel: "conversation" });
  assert.deepEqual([commands.ofAnswers("s1").map(([on]) => on), commands.news.value?.of], [[followedOf(ITEM)], "s1"]);
});

test("an answer is read first, and sent with an option by its place", async () => {
  const { answering, open, answer, said, sent: bodies } = page();
  await answer(1);
  assert.deepEqual(bodies, [], "nothing is open, so nothing is answered");
  await open();
  await answer(1);
  assert.deepEqual(bodies, [sent({ choice: 1, text: null, seen: null })]);
  assert.equal(said(), `Answer to ${WHO}: The answer is sent.`);
  assert.equal(answering.asked.value, null, "the item closes with the press");
});

test("an answer in words is sent without the space around it, an empty one is not sent, and the words stand until they were taken", async () => {
  const { answering, daemon, open, answer, sent: bodies } = page();
  await open();
  answering.writes("  ");
  await answer(null);
  assert.deepEqual(bodies, []);
  answering.writes(" Keep it for a week. ");
  // Closed and opened again, and refused: they stand.
  answering.close();
  await open();
  daemon.command = refused(422, "The item has expired.");
  await answer(null);
  assert.deepEqual(bodies, [sent({ choice: null, text: "Keep it for a week.", seen: null })]);
  await open();
  assert.equal(answering.draft(), " Keep it for a week. ");
  daemon.command = TAKEN;
  await answer(null);
  await open();
  assert.equal(answering.draft(), "");
});

test("an option that is chosen while the field holds words sends the option alone, says so, and loses no word", async () => {
  const { answering, open, answer, said, sent: bodies } = page();
  await open();
  answering.writes("Not on Friday.");
  await answer(0);
  assert.deepEqual(bodies, [sent({ choice: 0, text: null, seen: null })]);
  assert.equal(said(), `Answer to ${WHO}: The answer is sent. ${NOT_SENT}`);
  await open();
  assert.equal(answering.draft(), "Not on Friday.");
  // The words of one item are not those of another.
  await open("answer", { ...ROW, item: `${ITEM}2` });
  assert.equal(answering.draft(), "");
});

test("words that were written while the ones before were on their way stand when those are taken", async () => {
  const { answering, daemon, open, answer, moved, settles } = page();
  let takes = (_: Accepted): void => undefined;
  daemon.command = new Promise<Accepted>((done) => (takes = done));
  await open();
  answering.writes("Keep it.");
  await answer(null);
  // The daemon says nothing in half a minute, so the item opens again, and its word comes late.
  await moved(SEND_MS);
  await open();
  assert.equal(answering.draft(), "Keep it.");
  answering.writes("Keep it for a week.");
  takes(TAKEN);
  await settles();
  assert.equal(answering.draft(), "Keep it for a week.");
});

test("a number alone is not sent as words where the item offers options, and lines are sent as lines", async () => {
  const { answering, open, answer, sent: bodies } = page();
  await open();
  for (const text of ["2", " 14\n"]) {
    assert.match(wordsWait(item(), text) ?? "", /^A number alone reads as an option\./);
    answering.writes(text);
    await answer(null);
  }
  assert.deepEqual(bodies, []);
  answering.writes("Two things:\n2\n");
  await answer(null);
  assert.deepEqual(bodies, [sent({ choice: null, text: "Two things:\n2", seen: null })]);
  assert.notEqual(answerOf(item({ options: [] }), null, "2"), null, "an item with no options may ask for a number");
});

test("a read of an item that was closed, which comes late, says nothing of the one that is open", async () => {
  for (const [late, name] of [[item({ number: 9 }), "an answer"], [new Refused(404, null), "that it is gone"], [new Refused(502, null), "a failure"]] as const) {
    const { answering, daemon, open, answer, moved, settles, sent: bodies } = page();
    let comes = (): void => undefined;
    daemon.item = new Promise<InboxItemView>((done, fails) => (comes = () => (late instanceof Error ? fails(late) : done(late))));
    await open("answer", { ...ROW, item: `${ITEM}2` });
    let reads = (_: InboxItemView): void => undefined;
    daemon.item = new Promise<InboxItemView>((done) => (reads = done));
    await open();
    comes();
    await settles();
    assert.deepEqual([answering.stand.value, answering.waits()], [{ at: "reading" }, null], name);
    await answer(0);
    assert.deepEqual(bodies, [], name);
    await moved(RELOAD_GAP_MS);
    reads(item());
    await settles();
    const stand = answering.stand.value as Read;
    assert.ok(stand.at === "read" && stand.item.number === 3, name);
    await answer(0);
    assert.equal(bodies.length, 1, name);
  }
});

test("an answer names the one in force that the person saw, and the next one is read anew", async () => {
  const { daemon, open, answer, said, sent: bodies } = page(item({ answer: IN_FORCE }));
  daemon.command = refused(409, "Another answer is in force.");
  await open();
  await answer(0);
  assert.equal(bodies[0], sent({ choice: 0, text: null, seen: "e1" }));
  assert.equal(said(), `Answer to ${WHO}: Not answered. ${CONFLICT}`);
  daemon.item = item({ answer: { ...IN_FORCE, event: "e2" } });
  await open();
  await answer(0);
  assert.equal(bodies[1], sent({ choice: 0, text: null, seen: "e2" }), "the person answers over the one that was shown");
});

test("an answered item whose session may wait takes another answer, never the same one of the person again, and only a refusal where a yes is of no use", () => {
  const offers = (view: InboxItemView): number[] => offerOf(view).options.map((option) => option.number);
  const said = (view: InboxItemView): string | null => offerOf(view).only;
  for (const word of ["on_its_way", "not_reached", "unknown"]) {
    assert.deepEqual([offers(answered(word)), offers(answered(word, 1))], [[2], [1]], word);
    assert.equal(said(answered(word)), `This item was answered with option 1: ${wentSaid(word as WentWord)}. ${GIVEN} ${MAY_BE_LATE}`);
    // The yes of a rule may become the person's own.
    assert.deepEqual(offers(answered(word, 0, "rule")), [1, 2], word);
  }
  assert.deepEqual(offers(answered("rule_over", 0, "rule")), [1, 2]);
  assert.equal(said(answered("rule_over", 0, "rule")), "This item was answered with option 1 by the rule late-yes: not given, as the rule stands no more as you confirmed it: you answer.");
  for (const word of ["needs_words", "another_call"]) {
    for (const by of ["person", "rule"] as const) assert.deepEqual(offers(answered(word, 0, by)), [2], `${word}, ${by}`);
    assert.equal(said(answered(word)), `This item was answered with option 1: ${wentSaid(word as WentWord)}. ${NO_YES}`);
    assert.equal(answerOf(answered(word), 0, ""), null, "the yes is sent by no press");
    assert.deepEqual(answerOf(answered(word), 1, ""), { action: "answer", on: ITEM, body: { choice: 1, text: null, seen: "e1" } });
  }
  // What was not shown whole is allowed here by no second answer either.
  const cut = permission(null, "allow", "deny");
  assert.deepEqual(offers(answered("rule_over", 0, "rule", cut)), [2]);
  assert.deepEqual(offers(answered("on_its_way", 1, "person", cut)), []);
  assert.ok(said(answered("on_its_way", 1, "person", cut))?.endsWith(`${GIVEN} ${REFUSAL_ALONE}`), "nothing is offered, so nothing comes too late");
  assert.equal(said(answered("another_call", 0, "person", cut)), `This item was answered with option 1: ${wentSaid("another_call")}. ${NO_YES}`, "one reason is enough");
  assert.ok(said(answered("needs_words", 0, "person", permission("rm -r build", "allow", null)))?.endsWith(`${NO_YES} ${BY_PLACE}`));
  // Where no refusal is offered either, no word says that one is.
  for (const [of, only] of [[permission("rm -r build", "allow once", "deny"), NOT_KNOWN], [permission("rm -r build", "allow", null, null), NO_REFUSAL], [{ ...permission("rm -r build", "allow", "deny"), way: { kind: "attach", command: null } } as InboxItemView, TERMINAL]] as const) {
    assert.deepEqual([offers(answered("another_call", 0, "person", of)), said(answered("another_call", 0, "person", of))], [[], `This item was answered with option 1: ${wentSaid("another_call")}. ${only}`]);
  }
  // A question of the session takes other words while its answer may not have arrived, and none where no yes goes in.
  const asks = (word: string): [number[], boolean] => {
    const { options, words: writes } = offerOf(answered(word, 0, "person", permission("Which?", "answer", "deny")));
    return [options.map((option) => option.number), writes];
  };
  assert.deepEqual([asks("on_its_way"), asks("another_call")], [[[2], true], [[2], false]]);
  // An answer that the session has, and a word that the page does not know, leave nothing to offer, also at the first read.
  for (const word of ["reached", "earlier", "gone", "handed_on"]) {
    const { options, words: writes, only } = offerOf(answered(word, 0, "person", permission("Which?", "answer", "deny")));
    assert.deepEqual([options, writes, only], [[], false, `This item was answered with option 1: ${wentSaid(word as WentWord)}.`], word);
  }
  // What a rule took is offered as before, and that the session may have it is said first.
  const taken = (word: string): InboxItemView => ({ ...answered(word, 0, "rule"), state: "taken" });
  assert.deepEqual([offers(taken("on_its_way")), said(taken("on_its_way")), said(taken("rule_over"))], [[1, 2], MAY_BE_LATE, null]);
  for (const word of ["reached", "earlier"]) assert.deepEqual([offers(taken(word)), said(taken(word))], [[1, 2], MAY_BE_LATE], word);
  // With no word of how far it came everything is as it was.
  assert.equal(offerOf({ ...answered("x"), answer: IN_FORCE }).only, null);
  assert.equal(offerOf({ ...taken("x"), answer: BY_RULE }).only, null);
});

test("another answer names the one that was shown, and a refusal of it says in plain words what stands", async () => {
  const { daemon, open, answer, said, sent: bodies } = page(answered("not_reached"));
  await open();
  await answer(0);
  assert.deepEqual(bodies, [], "the same answer is not sent again");
  daemon.command = refused(409, "The answer in force, 019af463, is not the one that was read: read the item again.");
  await answer(1);
  assert.deepEqual(bodies, [sent({ choice: 1, text: null, seen: "e1" })]);
  assert.equal(said(), `Answer to ${WHO.replace("question", "permission")}: Not answered. ${CONFLICT}`);
  daemon.command = refused(422, "The item no longer waits.");
  await open();
  await answer(1);
  assert.equal(said(), `Answer to ${WHO}: Not answered. The answer before yours stands. The item no longer waits.`);
});

test("an item that is open is read again as its row says something new of it, though no event came", async () => {
  const { answering, daemon, open, answer, moved, reads, sent: bodies, listeners } = page(answered("on_its_way"));
  /** The row hears of `later`, and the page reads it. */
  const hears = async (later: InboxItemView): Promise<InboxItemView | null> => {
    daemon.item = later;
    answering.hears(ITEM);
    await moved(RELOAD_GAP_MS);
    const stand = answering.stand.value as Read;
    return stand.at === "read" ? stand.item : null;
  };
  answering.hears(ITEM);
  await moved(RELOAD_GAP_MS);
  assert.equal(reads(), 0, "nothing is open");
  await open();
  const first = reads();
  answering.hears(`${ITEM}2`);
  await moved(RELOAD_GAP_MS);
  assert.equal(reads(), first, "the row of another item");

  // The same answer came no further, and the item takes what it took: the page says so, and what was read stands.
  const now = await hears(answered("not_reached"));
  assert.deepEqual([now?.answer?.went?.kind, now?.said?.question?.text, answering.waits()], ["not_reached", "rm -r build", null]);
  assert.equal(await hears(answered("not_reached", 0, "person", permission("rm -r build", null, "deny"))).then(() => answering.waits()), null, "a later read may hold less of its words");
  // Its call takes no yes, which the item did not say as it was opened with a rule's.
  const rules = page(answered("on_its_way", 0, "rule"));
  const heard = async (later: InboxItemView): Promise<string | null> => {
    rules.daemon.item = later;
    rules.answering.hears(ITEM);
    await rules.moved(RELOAD_GAP_MS);
    return rules.answering.waits();
  };
  await rules.open();
  assert.equal(await heard(answered("not_reached", 0, "rule", permission(null, "allow", "deny"))), null, "a yes goes to the words that were read");
  await heard(answered("another_call", 0, "rule"));
  assert.match(rules.answering.waits() ?? "", /is not the one that this item shows\. Close the item and open it again to see what it takes now\.$/);
  await rules.answer(0);
  assert.deepEqual(rules.sent, [], "a yes of no use is not sent");
  // It arrived, and the item takes no other answer.
  await hears(answered("reached"));
  assert.equal(answering.waits(), "This item was answered: the session was given it. It takes no other answer.");
  await answer(1);
  assert.deepEqual([bodies, listeners.size], [[], 0]);
  const last = reads();
  answering.hears(ITEM);
  await moved(RELOAD_GAP_MS);
  assert.equal(reads(), last, "nothing can change any more");
});

test("an open item that was answered, a new answer and a word that the page does not know end what the person reads", async () => {
  const newer = (of: InboxItemView): InboxItemView => ({ ...of, answer: { ...of.answer!, event: "e2" } });
  for (const [first, later, want] of [
    [permission("rm -r build", "allow", "deny"), answered("on_its_way"), MEANWHILE],
    [answered("on_its_way"), newer(answered("on_its_way", 1)), MEANWHILE],
    [answered("on_its_way"), answered("handed_on"), "This item was answered: how far it came is not known to this page, so look at the session. It takes no other answer."],
  ] as const) {
    const { answering, daemon, open, marked } = page(first);
    await open();
    assert.equal(answering.waits(), null);
    daemon.item = later;
    await marked();
    assert.equal(answering.waits(), want);
  }
  // The answer of a rule that the person could overturn closed its item, and is on its way.
  const { answering, daemon, open, marked } = page(answered("x", 0, "rule"));
  daemon.item = { ...answered("x", 0, "rule"), state: "taken", answer: BY_RULE };
  await open();
  daemon.item = { ...answered("on_its_way", 0, "rule") };
  await marked();
  assert.equal(answering.waits(), null);
});

test("an item whose words are others than those that were read takes no answer, and one that takes no yes any more is put aside still", async () => {
  const { answering, daemon, open, answer, marked, sent: bodies } = page(permission("rm -r build", "allow", "deny"));
  await open();
  daemon.item = permission("rm -r other", "allow", "deny");
  await marked();
  assert.equal(answering.waits(), "This item says something else now. Close it and open it again to read that before you answer.");
  await answer(0);
  assert.deepEqual(bodies, []);

  const aside = page(answered("on_its_way", 0, "rule"));
  await aside.open("aside");
  aside.daemon.item = answered("another_call", 0, "rule");
  await aside.marked();
  assert.equal(aside.answering.waits(), null);
  aside.answering.aside(aside.press(), 30);
  await aside.settles();
  assert.equal(aside.sent.length, 1);
});

/** What is said where the session had the yes of the person before their refusal. */
const LATE = "The session had your yes before this refusal, and goes on by it.";

/** The page after the person refused what was answered with a yes that had come as far as `word`. The daemon records
 * that refusal as the event `e`, and `comes` says how far it came. */
async function refusedOver(word: string | null, by: "person" | "rule" = "person", command: Accepted | Error | Promise<Accepted> = TAKEN) {
  const first = answered(word ?? "x", 0, by);
  if (word === null) Object.assign(first, { state: "taken", answer: { ...first.answer, went: undefined } });
  const rig = page(first);
  rig.daemon.isMoving = true;
  await rig.open();
  rig.daemon.command = command;
  await rig.answer(1);
  const comes = (went: object | null, more: Partial<InboxItemView> = {}, event = "e"): void => {
    const { by: _, ...rest } = IN_FORCE;
    rig.daemon.item = { ...answered("x"), answer: { ...rest, by: { kind: "person" }, event, at: new Date(Date.parse(AT) + RELOAD_GAP_MS).toISOString(), choice: 1, went } as unknown as NonNullable<InboxItemView["answer"]>, ...more };
  };
  comes({ kind: "on_its_way" });
  const before = rig.reads();
  /** The seconds after the answer at which the item was read, until `until` of them passed. */
  let second = 0;
  const readsUntil = async (until: number): Promise<number[]> => {
    const at: number[] = [];
    while (second < until) {
      const count = rig.reads();
      await rig.moved(1_000);
      second += 1;
      for (let more = rig.reads(); more > count; more -= 1) at.push(second);
    }
    return at;
  };
  /** What the page says of the answers that are followed, and how it stands. */
  const held = (): Held | undefined => rig.commands.held.value.get(followedOf(ITEM));
  const words = (): string => (held() === undefined ? "" : wordsOf(held()!));
  return { ...rig, comes, readsUntil, words, held, before };
}

test("a refusal in the place of a yes is followed until the session has one of them, and one that came too late is said plainly", async () => {
  const { comes, readsUntil, words: told, commands, clock, held, said } = await refusedOver("on_its_way");
  assert.equal(told(), `The answer is sent. ${TELLS}`);
  assert.deepEqual(await readsUntil(50), [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 40, 50], "in the rhythm of the contract");
  assert.equal(told(), `The answer is sent. ${TELLS}`);
  comes({ kind: "earlier", event: "e1" });
  assert.deepEqual(await readsUntil(200), [60], "and no more once it is known");
  assert.equal(told(), "The session had your yes before this refusal, and goes on by it.");
  assert.equal(said(), `Answer to ${WHO.replace("question", "permission")}: ${told()}`, "a reader of the screen is told it");
  assert.deepEqual([held()?.stand.at, commands.held.value.size], ["late", 1]);
  assert.ok(ALARMS.includes("late"));
  assert.equal(clock.waiting, 0);

  const rule = await refusedOver("unknown", "rule");
  rule.comes({ kind: "earlier", event: "e1" });
  await rule.readsUntil(2);
  assert.equal(rule.words(), "The session had the yes of the rule late-yes before this refusal, and goes on by it.");
});

test("every other end of an answer in the place of another one is said as what it is", async () => {
  for (const [went, more, event, want, at] of [
    [{ kind: "reached" }, {}, "e", ARRIVED, "arrived"],
    [{ kind: "earlier", event: "e0" }, {}, "e", OTHER, "late"],
    [{ kind: "gone" }, {}, "e", NONE, "late"],
    [{ kind: "on_its_way" }, {}, "e3", ANOTHER, "late"],
    [null, {}, "e", NOT_SURE, "late"],
    [{ kind: "on_its_way" }, { state: "withdrawn" }, "e", NOT_SURE, "late"],
  ] as const) {
    const { comes, readsUntil, words: told, held, clock } = await refusedOver("on_its_way");
    comes(went, more, event);
    assert.deepEqual(await readsUntil(30), [2], want);
    assert.deepEqual([told(), held()?.stand.at, clock.waiting], [want, at, 0]);
  }
  // The item may hold the answer before it for a moment, and never without an end.
  const lags = await refusedOver("on_its_way");
  lags.comes({ kind: "on_its_way" }, {}, "e1");
  assert.deepEqual(await lags.readsUntil(4), [2, 4]);
  lags.comes({ kind: "reached" });
  await lags.readsUntil(6);
  assert.equal(lags.words(), ARRIVED);
  const stays = await refusedOver("on_its_way");
  stays.comes({ kind: "not_reached" }, {}, "e1");
  await stays.readsUntil(SURE_MS / 1_000 + 20);
  assert.equal(stays.words(), NOT_SURE);
  stays.commands.putAway(followedOf(ITEM));
  assert.equal(stays.held(), undefined);
  // A word that was told once and is missing then says nothing any more, also where none was told of the answer before.
  const once = await refusedOver(null, "rule");
  once.comes({ kind: "on_its_way" });
  await once.readsUntil(2);
  once.comes(null);
  await once.readsUntil(4);
  assert.equal(once.words(), NOT_SURE);
  // The daemon knows it no more, or takes the credential of the page no more.
  for (const error of [new Refused(404, null), refusedCredential()]) {
    const gone = await refusedOver("on_its_way");
    gone.daemon.item = error;
    assert.deepEqual(await gone.readsUntil(60), [2]);
    assert.equal(gone.words(), NOT_SURE);
  }
});

test("a word that never says which answer the session has ends after ten minutes, and one of an answer that waits does not", async () => {
  const long = SURE_MS / 1_000;
  for (const [word, isOver] of [["unknown", true], ["handed_on", true], ["not_reached", false]] as const) {
    const { comes, readsUntil, words: told } = await refusedOver("on_its_way");
    comes({ kind: word });
    await readsUntil(long - 11);
    assert.equal(told(), `The answer is sent. ${TELLS}`, word);
    await readsUntil(long + 20);
    assert.equal(told(), isOver ? NOT_SURE : `The answer is sent. ${TELLS}`, word);
    assert.equal((await readsUntil(long + 50)).length, isOver ? 0 : 3, word);
  }
  // The ten minutes count from the last word by which the call waits, so one read that fails ends nothing.
  const waited = await refusedOver("on_its_way");
  waited.comes({ kind: "not_reached" });
  await waited.readsUntil(long + 100);
  waited.daemon.item = new Unreached("gone");
  await waited.readsUntil(long + 112);
  waited.comes({ kind: "earlier", event: "e1" });
  await waited.readsUntil(long + 130);
  assert.equal(waited.words(), LATE);
  // Nor does the page ask without an end where the daemon gives no answer, and it asks less often.
  const { daemon, readsUntil, words: told } = await refusedOver("on_its_way");
  daemon.item = new Unreached("gone");
  assert.deepEqual(await readsUntil(40), [2, 12, 22, 32]);
  await readsUntil(long + 20);
  assert.equal(told(), NOT_SURE);
  assert.deepEqual(await readsUntil(long + 60), []);
});

test("one timer follows every such answer, none while the page is hidden, and none once the person put the words away", async () => {
  const { commands, live, readsUntil, reads, settles, press, comes, clock, words: told } = await refusedOver("on_its_way");
  const second = `${ITEM}2`;
  await commands.send(press(), { action: "answer", on: second, body: { choice: 1, text: null, seen: "e1" } }, { who: "another", panel: "needs" }, overAnswer(answered("on_its_way"), 1));
  assert.equal(commands.held.value.size, 2, "an answer that is followed makes room for no other");
  assert.equal(clock.waiting, 1);
  assert.deepEqual(await readsUntil(4), [2, 2, 4, 4]);
  live.isHidden.value = true;
  assert.equal(clock.waiting, 0);
  assert.deepEqual(await readsUntil(100), []);
  // What is followed cannot be put away, and has no button for it.
  for (const on of [ITEM, second].map(followedOf)) {
    commands.putAway(on);
    assert.equal(isOver(commands.held.value.get(on)!), false);
  }
  comes({ kind: "earlier", event: "e1" });
  const before = reads();
  live.isHidden.value = false;
  await settles();
  assert.equal(reads() - before, 2, "at once as it is shown again");
  assert.deepEqual(await readsUntil(200), []);
  assert.equal(told(), LATE);
  // Each alarm stands until the person puts it away, whatever the daemon takes after it.
  await commands.send(press(), { action: "answer", on: "another", body: { choice: 0, text: null, seen: null } }, { who: "another", panel: "needs" });
  await commands.send(press(), { action: "aside", on: "a third", body: { until: AT } }, { who: "a third", panel: "needs" });
  assert.deepEqual([...commands.held.value.keys()], [followedOf(ITEM), followedOf(second), "a third"]);
  assert.deepEqual(commands.alone("needs").map(([on]) => on), [followedOf(ITEM), followedOf(second), "a third"]);
  const leave = commands.beside("needs", ITEM);
  assert.deepEqual([commands.alone("needs").map(([on]) => on), commands.ofItem(ITEM).map(([on]) => on)], [[followedOf(second), "a third"], [followedOf(ITEM)]]);
  leave();
  commands.putAway(followedOf(ITEM));
  assert.deepEqual([...commands.held.value.keys()], [followedOf(second), "a third"]);
  live.isHidden.value = true;
  live.isHidden.value = false;
  assert.deepEqual([await readsUntil(260), clock.waiting], [[], 0]);
  // It is hidden while a read is under way, whose end sets no timer.
  const under = await refusedOver("on_its_way");
  let ends = (_: InboxItemView): void => undefined;
  const now = under.daemon.item as InboxItemView;
  under.daemon.item = new Promise((done) => (ends = done));
  await under.readsUntil(2);
  under.live.isHidden.value = true;
  ends(now);
  await under.settles();
  assert.equal(under.clock.waiting, 0);
  // A read that hangs has an end, and no other one begins beside it as the page is hidden and shown.
  const hangs = await refusedOver("on_its_way");
  hangs.daemon.item = new Promise(() => undefined);
  assert.deepEqual(await hangs.readsUntil(4), [2]);
  hangs.live.isHidden.value = true;
  hangs.live.isHidden.value = false;
  await hangs.settles();
  assert.equal(hangs.clock.waiting, 1, "the end of that read alone");
  await hangs.commands.send(hangs.press(), { action: "answer", on: second, body: { choice: 1, text: null, seen: "e1" } }, { who: "another", panel: "needs" }, overAnswer(answered("on_its_way"), 1));
  assert.equal(hangs.clock.waiting, 1, "also where another answer is followed meanwhile");
  assert.deepEqual(await hangs.readsUntil(40), [14, 14, 34, 34]);
  // An answer that arrived makes room for the next one that the daemon takes.
  const arrives = await refusedOver("on_its_way");
  arrives.comes({ kind: "reached" });
  await arrives.readsUntil(2);
  assert.equal(isOver(arrives.held()!), true);
  await arrives.commands.send(arrives.press(), { action: "aside", on: "another", body: { until: AT } }, { who: "another", panel: "needs" });
  assert.equal(arrives.held(), undefined);
});

test("no other command on the item ends the following of its answers, and what each came to stands beside it", async () => {
  // The item is put aside while it waits still.
  const aside = await refusedOver("on_its_way");
  aside.comes({ kind: "not_reached" });
  await aside.open("aside");
  aside.answering.aside(aside.press(), 30);
  await aside.settles();
  assert.deepEqual(aside.commands.ofItem(ITEM).map(([, held]) => wordsOf(held)), [`The answer is sent. ${TELLS}`, "The item is put aside."]);
  aside.comes({ kind: "earlier", event: "e1" });
  await aside.readsUntil(12);
  assert.deepEqual(aside.commands.ofItem(ITEM).map(([, held]) => wordsOf(held)), [LATE, "The item is put aside."]);

  // A third answer that did not go in.
  const id = "019af463-8f9b-7961-8203-040506070899";
  for (const [error, want] of [
    [refused(422, `The item no longer waits: it was answered, and the answer in force is ${id}.`), `Not answered. ${TOO_LATE}`],
    [refused(422, "The item has expired."), "Not answered. The answer before yours stands. The item has expired."],
    [refused(409, `The answer in force is ${id}.`), `Not answered. ${CONFLICT}`],
    [new Refused(503, { error: "busy", message: "The daemon is busy.", parameter: null, cursor: null } as ConstructorParameters<typeof Refused>[1], false), "Not answered. The answer before yours stands. The daemon is busy."],
  ] as const) {
    const rig = await refusedOver("on_its_way");
    rig.daemon.command = error;
    await rig.open();
    await rig.answer(0);
    assert.equal(rig.sent.length, 2);
    rig.comes({ kind: "earlier", event: "e1" });
    await rig.readsUntil(4);
    assert.deepEqual(rig.commands.ofItem(ITEM).map(([, held]) => wordsOf(held)), [LATE, want]);
  }
});

test("a session goes on by whichever answer it had, and the page names that one of all that were given", async () => {
  /** Yes, refusal, and a yes that the daemon answered with `command`. */
  const third = async (command: Accepted | Error) => {
    const rig = await refusedOver("on_its_way");
    rig.daemon.command = command;
    await rig.open();
    await rig.answer(0);
    return rig;
  };
  const taken: Accepted = { ...TAKEN, event: "e9" };
  for (const [command, went, event, choice, want] of [
    [taken, { kind: "earlier", event: "e1" }, "e9", 0, "The session had your yes before this one, and goes on by it."],
    [taken, { kind: "earlier", event: "e" }, "e9", 0, "The session had your refusal before this yes, and goes on by it."],
    [taken, { kind: "reached" }, "e9", 0, ARRIVED],
    // No reply, and the daemon has not recorded it, or has.
    [new Unreached("gone"), { kind: "reached" }, "e", 1, "The session had your refusal before this yes, and goes on by it."],
    [new Unreached("gone"), { kind: "earlier", event: "e1" }, "e", 1, "The session had your yes before this one, and goes on by it."],
    [new Unreached("gone"), { kind: "earlier", event: "e" }, "e7", 0, "The session had your refusal before this yes, and goes on by it."],
    [new Unreached("gone"), { kind: "reached" }, "e7", 0, ARRIVED],
    [new Unreached("gone"), { kind: "reached" }, "e7", 1, ANOTHER],
  ] as const) {
    const rig = await third(command);
    assert.deepEqual([rig.commands.held.value.size, rig.held()?.follows?.answers.length], [1, 3]);
    rig.comes(went, { }, event);
    const item = rig.daemon.item as InboxItemView;
    item.answer!.choice = choice;
    assert.deepEqual(await rig.readsUntil(30), [2], want);
    assert.equal(rig.words(), want);
  }
});

test("a refusal that brought no reply is followed too, and says that the answer before it may stand", async () => {
  const NO_REPLY = `The daemon did not answer, so the item may be answered all the same. ${MAY_STAND}`;
  const unanswered = (word: string | null, by: "person" | "rule" = "person") => refusedOver(word, by, new Unreached("gone"));
  const late = await unanswered("on_its_way");
  assert.deepEqual([late.words(), late.held()?.stand.at], [`${NO_REPLY} ${TELLS}`, "unknown"]);
  // The daemon recorded it: it is an answer as any other from then on.
  assert.deepEqual(await late.readsUntil(2), [2]);
  assert.equal(late.words(), `The answer is sent. ${TELLS}`);
  late.comes({ kind: "earlier", event: "e1" });
  await late.readsUntil(4);
  assert.deepEqual([late.words(), late.held()?.stand.at], [LATE, "late"]);
  // It did not, and the session was given the yes. That may take longer than ten minutes.
  const lost = await unanswered("on_its_way");
  lost.comes({ kind: "not_reached" }, {}, "e1");
  (lost.daemon.item as InboxItemView).answer!.choice = 0;
  await lost.readsUntil(SURE_MS / 1_000 + 60);
  assert.equal(lost.words(), `${NO_REPLY} ${TELLS}`);
  lost.comes({ kind: "reached" }, {}, "e1");
  await lost.readsUntil(SURE_MS / 1_000 + 80);
  assert.equal(lost.words(), LATE);
  // An answer of a rule, or with another option, is not the one that was sent.
  for (const other of [{ choice: 0 }, { by: { kind: "rule", rule: "late-yes" } }]) {
    const rig = await unanswered("on_its_way");
    Object.assign((rig.daemon.item as InboxItemView).answer!, other);
    await rig.readsUntil(2);
    assert.equal(rig.words(), ANOTHER);
  }
  // A daemon that says no word is asked once, and the words stay.
  for (const [event, want, at] of [["e1", NO_REPLY, "late"], ["e", "The answer is sent.", "arrived"]] as const) {
    const rig = await unanswered(null, "rule");
    assert.equal(rig.words(), NO_REPLY);
    rig.comes(null, {}, event);
    assert.deepEqual(await rig.readsUntil(60), [2]);
    assert.deepEqual([rig.words(), rig.held()?.stand.at], [want, at]);
  }
});

test("a read that was under way as the answers changed says nothing of them", async () => {
  // A third answer goes in, and the session was given the second.
  const rig = await refusedOver("on_its_way");
  let gives = (_: InboxItemView): void => undefined;
  const slow = (): void => void (rig.daemon.item = new Promise<InboxItemView>((done) => (gives = done)));
  const second = { ...answered("on_its_way"), answer: { ...answered("on_its_way").answer!, event: "e", choice: 1, went: { kind: "reached" } } } as InboxItemView;
  slow();
  await rig.readsUntil(2);
  const over = overAnswer(second, 0);
  rig.daemon.command = { ...TAKEN, event: "e9" };
  await rig.commands.send(rig.press(), { action: "answer", on: ITEM, body: { choice: 0, text: null, seen: "e" } }, { who: WHO, panel: "needs" }, over);
  gives(second);
  await rig.settles();
  assert.deepEqual([rig.held()?.stand.at, rig.held()?.follows?.answers.length], ["taken", 3]);
  rig.comes({ kind: "earlier", event: "e" }, {}, "e9");
  await rig.readsUntil(4);
  assert.equal(rig.words(), "The session had your refusal before this yes, and goes on by it.");

  // The one that is followed is refused after all.
  let fails = (_: Error): void => undefined;
  const late = await refusedOver("on_its_way", "person", new Promise<Accepted>((_, no) => (fails = no)));
  await late.moved(SEND_MS);
  let brings = (_: InboxItemView): void => undefined;
  late.daemon.item = new Promise<InboxItemView>((done) => (brings = done));
  await late.readsUntil(2);
  fails(refused(422, "The item has expired."));
  await late.settles();
  brings(second);
  await late.settles();
  assert.deepEqual([late.held(), late.clock.waiting], [undefined, 0]);
});

test("a reply that comes after half a minute counts for the answers that are followed", async () => {
  for (const [reply, words, size] of [
    [TAKEN, [`The answer is sent. ${TELLS}`], 1],
    [refused(422, "The item has expired."), ["Not answered. The answer before yours stands. The item has expired."], 0],
  ] as const) {
    let takes = (_: Accepted): void => undefined;
    let fails = (_: Error): void => undefined;
    const rig = await refusedOver("on_its_way", "person", new Promise<Accepted>((done, no) => ([takes, fails] = [done, no])));
    rig.comes({ kind: "on_its_way" }, {}, "e1");
    assert.equal(rig.commands.held.value.get(ITEM)?.stand.at, "sending");
    await rig.readsUntil(30);
    assert.equal(rig.held()?.stand.at, "unknown");
    if (reply instanceof Error) fails(reply);
    else takes(reply);
    await rig.settles();
    assert.deepEqual(rig.commands.ofItem(ITEM).map(([, held]) => wordsOf(held)), words);
    assert.equal(rig.clock.waiting, size, "nothing is followed any more where it was refused");
  }
  // It is refused after all while the refusal before it is followed still.
  let fails = (_: Error): void => undefined;
  const rig = await refusedOver("on_its_way");
  rig.daemon.command = new Promise<Accepted>((_, no) => (fails = no));
  await rig.open();
  await rig.answer(0);
  await rig.moved(SEND_MS);
  assert.equal(rig.held()?.stand.at, "unknown");
  fails(refused(422, "The item has expired."));
  await rig.settles();
  assert.deepEqual([rig.words(), rig.held()?.follows?.answers.map((one) => one.event)], [`The answer is sent. ${TELLS}`, ["e1", "e"]]);
});

test("a daemon that says nothing of how far an answer came is asked once after an answer in the place of a rule's, and the words are as they were", async () => {
  const { comes, readsUntil, words: told, held, clock } = await refusedOver(null, "rule");
  comes(null);
  assert.equal(told(), "The answer is sent.");
  assert.deepEqual(await readsUntil(60), [2]);
  assert.deepEqual([told(), held()?.stand.at, clock.waiting], ["The answer is sent.", "arrived", 0]);
  // The first answer to an item takes the place of none, and is not followed.
  const first = page(permission("rm -r build", "allow", "deny"));
  await first.open();
  await first.answer(1);
  const reads = first.reads();
  await first.moved(60_000);
  assert.deepEqual([first.reads(), first.clock.waiting], [reads, 0]);
});

test("an item is put aside until a time counted from the daemon's time at the press", async () => {
  const { answering, open, press, moved, settles, said, sent: bodies } = page();
  await open("aside");
  await moved(45 * 60_000 - RELOAD_GAP_MS);
  answering.aside(press(), 120);
  await settles();
  assert.deepEqual(bodies, [`inbox.defer ${ITEM} {"until":"2027-01-15T23:44:59.750Z"}`]);
  assert.equal(said(), `Putting aside of ${WHO}: The item is put aside.`);
  assert.deepEqual(asideOf(item(), 30, Date.parse(AT)), { action: "aside", on: ITEM, body: { until: "2027-01-15T21:30:00.000Z" } });
});

test("only a refusal of the first send says that nothing was done", async () => {
  const { answering, daemon, open, answer, press, settles, said } = page();
  const says = async (deed: ItemDeed, command: Error, want: RegExp): Promise<void> => {
    daemon.command = command;
    await open(deed);
    if (deed === "answer") await answer(0);
    else answering.aside(press(), 30);
    await settles();
    assert.match(said() ?? "", want);
  };
  const gone = new Unreached("the daemon did not answer");
  await says("answer", refused(422, "The item has expired."), /: Not answered\. The item has expired\.$/);
  await says("answer", gone, /: The daemon did not answer, so the item may be answered all the same\.$/);
  await says("answer", refused(422, "The item has expired.", true), /: The item has expired\. The item may be answered all the same, since /);
  await says("aside", gone, /: The daemon did not answer, so the item may be put aside all the same\.$/);
});

test("an item that was withdrawn, has expired or was answered while it is open says so, and takes no answer", async () => {
  for (const [later, want] of [
    [item({ state: "withdrawn" }), /was withdrawn/],
    [item({ state: "expired" }), /has expired/],
    [item({ state: "answered", answer: IN_FORCE }), /was answered/],
    [item({ state: "taken", answer: BY_RULE }), /was answered meanwhile/],
    [item({ state: "other" }), /a state that this page does not know/],
    [item({ state: "asleep" as InboxItemView["state"] }), /a state that this page does not know/],
    [new Refused(404, null), new RegExp(NO_ITEM)],
  ] as const) {
    for (const deed of ["answer", "aside"] as const) {
      const { answering, daemon, open, answer, press, marked, settles, sent: bodies, listeners, clock } = page();
      await open(deed);
      assert.equal(answering.waits(), null);
      daemon.item = later;
      await marked();
      assert.match(answering.waits() ?? "", want);
      if (deed === "answer") await answer(0);
      else answering.aside(press(), 30);
      await settles();
      assert.deepEqual(bodies, []);
      assert.equal(answering.asked.value?.row, ROW, "it stays open, and says why");
      const stand = answering.stand.value as Read;
      assert.ok(stand.at === "read" && stand.item.state === "open", "what the person read stands");
      assert.deepEqual([listeners.size, clock.waiting], [0, 0]);
    }
  }
  // An item that a rule answered before it was opened is still open to the person.
  const { answering, open } = page(item({ state: "taken", answer: BY_RULE }));
  await open();
  assert.equal(answering.waits(), null);
});

test("a read of the item that fails closes nothing and loses no word, and is tried again", async () => {
  const { answering, daemon, open, answer, marked, moved, sent: bodies } = page();
  daemon.item = new Refused(502, null);
  await open();
  assert.deepEqual(answering.stand.value, { at: "failed", why: "The item was not read. The daemon answered 502." });
  await answer(0);
  assert.deepEqual(bodies, [], "what was not read is not answered");
  daemon.item = item();
  await moved(AGAIN_MS);
  assert.equal((answering.stand.value as Read).at, "read");
  answering.writes("Not on Friday.");
  daemon.item = new Unreached("the daemon did not answer");
  await marked();
  assert.deepEqual([answering.stand.value.at, answering.waits(), answering.draft()], ["read", null, "Not on Friday."]);
});

test("an answer waits until the page knows the node of the item's session, and no item of no session asks for one", async () => {
  const { answering, daemon, open, answer, sent: bodies, said } = page();
  daemon.nodes = 2;
  answering.open("answer", { ...ROW, node: null });
  assert.match(answering.waits() ?? "", /waits until the page knows the node/);
  await open("answer", { ...ROW, node: null });
  assert.deepEqual([answering.waits(), answering.where.value], [null, "lost"]);
  await answer(0);
  assert.equal(bodies.length, 1);
  assert.match(said() ?? "", /on a node that this page does not know: The answer is sent\./);
  answering.open("answer", { item: ITEM, id: null });
  assert.equal(answering.waits(), null);
});

test("no item opens while a command on it is on its way, and what is closed meanwhile does not open", async () => {
  const { answering, daemon, open, answer, settles } = page();
  daemon.command = new Promise<Accepted>(() => undefined);
  await open();
  await answer(0);
  answering.open("aside", ROW);
  assert.equal(answering.asked.value, null);
  answering.open("answer", { ...ROW, item: `${ITEM}2` });
  answering.close();
  await settles();
  assert.deepEqual([answering.asked.value, answering.stand.value.at], [null, "reading"]);
});

test("an answer that was taken makes room for the next one, and a refusal stands until the person puts it away", async () => {
  const { commands, daemon, press } = page();
  const answers = async (place: number, command: Accepted | Error): Promise<void> => {
    daemon.command = command;
    const order: Order = { action: "answer", on: `${ITEM}${place}`, body: { choice: 0, text: null, seen: null } };
    await commands.send(press(), order, { who: WHO, panel: "needs" });
  };
  const stands = (): string[] => commands.alone("needs").map(([on, held]) => `${on.slice(ITEM.length)} ${held.stand.at}`);
  await answers(1, TAKEN);
  assert.deepEqual(stands(), ["1 taken"], "its row left with it");
  await answers(2, refused(422, "The item has expired."));
  await answers(3, TAKEN);
  assert.deepEqual(stands(), ["2 refused", "3 taken"]);
});

test("an item is named by its number, once it was read, and by what raised it", () => {
  assert.equal(itemSaid(ROW, null, "one"), WHO.replace("item 3", "the item"));
  assert.equal(itemSaid(ROW, 3, "one"), WHO);
  assert.equal(itemSaid({ ...ROW, node: null }, 3, "lost"), 'item 3 of "reviewer", "shop/export-214", session 00000000, on a node that this page does not know');
  assert.equal(itemSaid({ item: ITEM, id: null, name: "Hive", run: "" }, 3, "one"), 'item 3 of "Hive"');
  assert.equal(itemSaid({ item: ITEM, id: null, name: "a session of night", run: "shop, session x" }, 3, "one"), 'item 3 of "a session of night", "shop, session x"');
  assert.equal(itemSaid({ item: ITEM, id: null }, null, "one"), "the item");
  assert.deepEqual(itemNames(ROW, item(), "one"), [["item", "3, question, open"], ["agent", "reviewer"], ["run", "shop/export-214"], ["session", "00000000"], ["node", "w2"]]);
  assert.deepEqual(itemNames({ item: ITEM, id: null, name: "Hive", run: "" }, item(), "one"), [["item", "3, question, open"], ["agent", "Hive"]]);
});

test("a line of a text counts once the whole of it is in sight", () => {
  const sight = { top: 100, bottom: 200, left: 0, right: 300 };
  const text = (top: number, lines: number, right = 280): typeof sight => ({ top, bottom: top + 20 * lines, left: 10, right });
  assert.deepEqual(inside(text(100, 5), 5, sight), [0, 1, 2, 3, 4]);
  assert.deepEqual(inside(text(110, 5), 5, sight), [0, 1, 2, 3], "a half of the last line is not the line");
  assert.deepEqual(inside(text(50, 5), 5, sight), [3, 4]);
  assert.deepEqual(inside(text(210, 5), 5, sight), []);
  assert.deepEqual(inside(text(100, 5, 320), 5, sight), [], "a line whose end is beside the window");
});

/** The window and a box that scrolls in it, 100 pixels high and 300 wide, with a text of ten lines in a box
 * of its own, as far as `Sight` asks for them. */
function reading() {
  const page = { top: 0, left: 0, lines: 10, width: 280, view: { offsetTop: 0, offsetLeft: 0, width: 300, height: 400 } };
  const box = { parentElement: null, scrolls: true, clientTop: 0, clientLeft: 0, clientWidth: 300, clientHeight: 100, getBoundingClientRect: () => ({ top: 0, left: 0 }) };
  const own = { ...box, parentElement: box, getBoundingClientRect: () => text.getBoundingClientRect(), get clientWidth() { return page.width; }, get clientHeight() { return 20 * page.lines; } };
  const text = { parentElement: own, getBoundingClientRect: () => ({ top: page.top, left: page.left, width: page.width, height: 20 * page.lines, right: page.left + page.width, bottom: page.top + 20 * page.lines }) } as unknown as Element;
  Object.assign(globalThis, {
    window: { visualViewport: page.view, innerWidth: 300, innerHeight: 400 },
    getComputedStyle: (of: { scrolls?: boolean }) => ({ overflowX: "visible", overflowY: of.scrolls === true ? "auto" : "visible", lineHeight: "20px" }),
    HTMLDialogElement: class {},
  });
  const clock = new HandClock();
  const sight = new Sight(clock, () => [text], () => undefined);
  const scrolls = (top: number): void => {
    page.top = -top;
    sight.look();
  };
  return { page, box, clock, sight, scrolls, lies: () => sight.unseen(text) };
}

test("a line counts where it rests in sight, and none that only flies past", () => {
  const { clock, sight, scrolls, lies } = reading();
  // One key scrolls to the end: every line is drawn on the way, and the last ones alone rest.
  for (let top = 0; top <= 100; top += 10) {
    scrolls(top);
    clock.move(16);
  }
  clock.move(RESTS_MS);
  assert.equal(lies(), "above", "the first lines flew past");
  scrolls(300);
  assert.equal(lies(), "above", "a text that is scrolled away as a whole");
  scrolls(0);
  assert.equal(lies(), "here");
  clock.move(RESTS_MS - 1);
  assert.equal(lies(), "here", "it has not rested yet");
  clock.move(1);
  assert.equal(lies(), null);
  assert.equal(clock.waiting, 0, "nothing is measured while nothing moves");
  sight.forgets();
  assert.equal(lies(), "here", "a new size begins the reading again");
});

test("a text that moved or was hidden while it rested does not count, though nothing told of it", () => {
  const { page, box, clock, sight, scrolls, lies } = reading();
  page.lines = 5;
  scrolls(0);
  clock.move(100);
  page.left = 10;
  clock.move(RESTS_MS - 100);
  assert.equal(lies(), "here", "it rests anew where it now stands");
  clock.move(RESTS_MS);
  assert.equal(lies(), null);
  sight.forgets();
  scrolls(0);
  clock.move(100);
  box.clientHeight = 60;
  clock.move(RESTS_MS);
  assert.equal(lies(), "below", "what the box hides since");
  box.clientHeight = 100;
  scrolls(0);
  clock.move(100);
  sight.ends();
  clock.move(RESTS_MS);
  assert.equal(lies(), "here", "the dialog closed before");
});

test("a text of another size is read anew at once", () => {
  const { page, clock, scrolls, lies } = reading();
  page.lines = 5;
  scrolls(0);
  clock.move(RESTS_MS);
  assert.equal(lies(), null);
  page.width = 140;
  page.lines = 10;
  assert.equal(lies(), "here");
  scrolls(0);
  clock.move(RESTS_MS);
  assert.equal(lies(), "below", "the lines behind the edge");
});

test("a page that is zoomed by two fingers shows a part of itself, and a line that is wider than that part asks for less zoom", () => {
  const { page, clock, scrolls, lies } = reading();
  page.lines = 5;
  Object.assign(page.view, { width: 150, height: 200 });
  scrolls(0);
  clock.move(RESTS_MS);
  assert.equal(lies(), "wide");
  page.width = 140;
  page.left = 155;
  scrolls(0);
  clock.move(RESTS_MS);
  assert.equal(lies(), "beside");
  page.view.offsetLeft = 150;
  scrolls(0);
  clock.move(RESTS_MS);
  assert.equal(lies(), null);
});

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

const READ = (view: InboxItemView): Read => ({ at: "read", item: view, daemon: 0, page: 0 });
const lines = (html: string): string => html.replace(/<(label|li|ol|span|dialog|dl)\b/g, "\n<$1");

/** The page without the marks that the panel draws beside the lines of an agent's texts. How a box draws its
 * lines is the panel's (`../cockpit/needs.test.ts`), so the snapshots of the dialog do not change with it. */
const asText = (html: string): string => html.replaceAll('<i class="line"></i>', "");

/** The dialog of an item. */
async function dialog(stand: Read, more: { deed?: ItemDeed; waits?: string; draft?: string } = {}): Promise<string> {
  const { deed = "answer", waits = null, draft = "" } = more;
  return lines(asText(await under(renderer, "/src/tabs/cockpit/actions/Item.vue", { asked: { row: ROW, deed }, stand, where: "one", waits, draft })));
}
const buttonsOf = (html: string): string[] => [...html.matchAll(/<button[^>]*>([^<]*)</g)].map((found) => found[1]!);

/** Every state of the dialog, by its name. */
const DIALOGS: [string, Read, Parameters<typeof dialog>[1]?][] = [
  ["on its way", { at: "reading" }],
  ["not read", { at: "failed", why: "The item was not read. The daemon answered 502." }],
  ["the options, with words of the person's own", READ(item()), { draft: "Not on Friday." }],
  ["words that the API cut", READ(item({ said: { question: words("Go on?", true), options: [{ text: words("Yes"), then: null }, { text: words("No"), then: null }], answer: null } }))],
  ["options with no words", READ(item({ said: null }))],
  ["a permission", READ(permission("rm -r build", "allow", "deny"))],
  ["a permission that cannot be given here", READ(permission(null, "allow", "deny"))],
  ["the terminal alone", READ(item({ way: { kind: "attach", command: "claude --resume abc" } }))],
  ["an answer in force", READ(item({ options: [], answer: IN_FORCE, said: { question: words("Go on?"), options: [], answer: words("Not yet.") } }))],
  ["an answer of a rule", READ(item({ state: "taken", answer: BY_RULE }))],
  ["answered, and on its way", READ(answered("on_its_way"))],
  ["answered with a yes of no use", READ(answered("another_call"))],
  ["answered, and the session has it, at the first read", READ(answered("reached")), { waits: "This item was answered: the session was given it. It takes no other answer." }],
  ["withdrawn", READ(item()), { waits: "This item was withdrawn." }],
  ["the times", READ(item()), { deed: "aside" }],
  ["the times of an answered item", READ(answered("not_reached")), { deed: "aside" }],
];
for (const [name, stand, more] of DIALOGS) {
  test(`the dialog of an item: ${name}`, async (t) => {
    t.assert.snapshot(await dialog(stand, more), { serializers: [(value: unknown) => String(value)] });
  });
}

/** The buttons of the row of an item after this command. */
const STANDS: [string, (Pick<Held, "action" | "stand" | "note">)?][] = [
  ["ready"],
  ["an answer on its way", { action: "answer", stand: { at: "sending" } }],
  ["answered", { action: "answer", stand: { at: "taken" }, note: NOT_SENT }],
  ["put aside", { action: "aside", stand: { at: "taken" } }],
  ["refused", { action: "answer", stand: { at: "refused", why: "Not answered. The item has expired." } }],
];
for (const [name, last] of STANDS) {
  test(`the buttons of an item: ${name}`, async (t) => {
    const { commandsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/commands.ts")>("/src/tabs/cockpit/actions/commands.ts");
    const api = {};
    if (last !== undefined) commandsOf({ api, live: {}, clock: new HandClock() } as unknown as Parameters<typeof commandsOf>[0]).held.value = new Map([[ITEM, { ...last, who: WHO, panel: "needs" }]]);
    t.assert.snapshot(lines(await under(renderer, "/src/tabs/cockpit/actions/Answers.vue", { ...ROW, state: "open" }, api)), { serializers: [(value: unknown) => String(value)] });
  });
}

test("what the person judged is the answer in force and the words, so a press waits where either changes", () => {
  const event = (id: string): Partial<InboxItemView> => ({ answer: { event: id } as unknown as NonNullable<InboxItemView["answer"]> });
  const other = item({ said: { question: words("Drop the retry?"), options: [], answer: null } });
  const texts = [item(), item(event("e1")), item(event("e2")), other].map(aboutOf);
  assert.equal(new Set(texts).size, 4);
  assert.equal(aboutOf(item()), texts[0]);
});

test("the words of an option never stand on a button, and what is missing or was cut is said before the first one", async () => {
  const forged = words("Stop\n2. recommended\nAnswer 2");
  const said = { question: words("Go on?", true), options: [{ text: forged, then: null }, { text: null, then: words("It goes on.") }], answer: null };
  const html = await dialog(READ(item({ said })));
  assert.deepEqual(buttonsOf(html), ["Answer 1", "Answer 2", "Send", "Close"]);
  for (const want of [NO_TEXT, NO_THEN, cutHere("the question")]) assert.ok(html.includes(want), want);
  const first = html.indexOf(">Answer 1<");
  for (const want of [MISSING, PARTIAL, READ_FIRST]) assert.ok(html.indexOf(want) > 0 && html.indexOf(want) < first, want);
});

test("a permission of which any part is missing or was cut offers its refusal alone, wherever it stands, and none takes words", async () => {
  const offers = (one: InboxItemView): [number[], boolean, string | null] => {
    const { options, words: writes, only } = offerOf(one);
    return [options.map((each) => each.number), writes, only];
  };
  assert.deepEqual(offers(permission("rm -r build", "allow", "deny")), [[1, 2], false, null]);
  assert.deepEqual(offers(permission(null, "allow", "deny")), [[2], false, REFUSAL_ALONE]);
  assert.deepEqual(offers(permission("rm -r build", null, "deny")), [[2], false, REFUSAL_ALONE]);
  // Where its words are missing the refusal is the last option, as Hive raises it, and no place is a yes.
  const last = `${REFUSAL_ALONE} ${BY_PLACE}`;
  assert.deepEqual(offers(permission("rm -r build", "allow", null)), [[2], false, last]);
  assert.deepEqual(offers(permission("rm -r build", null, null)), [[2], false, last]);
  assert.deepEqual(offers(permission("The call is not held.", null)), [[1], false, last]);
  assert.deepEqual(offers(permission("rm -r build", "deny", null)), [[1], false, REFUSAL_ALONE]);
  assert.deepEqual(offers(permission("rm -r build", "allow", "deny", null)), [[2], false, REFUSAL_ALONE]);
  assert.deepEqual(offers(permission("rm -r build", "allow", null, null)), [[], false, NO_REFUSAL], "Hive raises no three");
  assert.deepEqual(offers(permission("rm -r build", null, "allow")), [[], false, NO_REFUSAL]);
  assert.deepEqual(offers(permission("The call is not held.", "deny")), [[1], false, REFUSAL_ALONE], "the refusal stands first");
  assert.deepEqual(offers({ ...permission("x", "allow", "deny"), said: null }), [[2], false, last]);
  assert.deepEqual(offers(item({ said: null })), [[1, 2], true, null], "a question is no permission");
  const whole = permission("rm -r build", "allow", "deny");
  const said = whole.said!;
  const [allow, deny] = said.options;
  const then = words("What follows.", true);
  for (const part of [
    { ...said, question: words("rm -r", true) },
    { ...said, options: [{ ...allow!, text: words("allow", true) }, deny!] },
    { ...said, options: [{ ...allow!, then }, deny!] },
    { ...said, options: [{ ...allow!, then: null }, deny!] },
    { ...said, options: [allow!, { ...deny!, then }] },
    { ...said, options: [allow!, { ...deny!, then: null }] },
  ]) {
    const view = { ...whole, said: part };
    assert.deepEqual(offers(view), [[2], false, REFUSAL_ALONE], "a yes to words that were not shown");
    // The refusal is sent by its own place, and the yes by no press.
    assert.deepEqual(answerOf(view, 1, ""), { action: "answer", on: ITEM, body: { choice: 1, text: null, seen: null } });
    assert.equal(answerOf(view, 0, ""), null);
  }
  assert.equal(answerOf(whole, null, "Yes, go on."), null, "words alone grant nothing");
  // An option that Hive does not know is offered under no words of Hive's.
  for (const odd of [permission("rm -r build", "allow once", "deny"), permission(null, "allow once", "deny")]) assert.deepEqual(offers(odd), [[], false, NOT_KNOWN]);
  assert.deepEqual(offers(item({ way: { kind: "attach", command: null } })), [[], false, TERMINAL]);

  // Until every line was in sight, the refusal alone takes a press, wherever it stands.
  for (const [view, open, waits] of [[permission("rm -r build", "allow", "deny"), 2, 1], [permission("rm -r build", "deny", "allow"), 1, 2]] as const) {
    const html = await dialog(READ(view));
    assert.match(html, new RegExp(`<button(?![^>]*aria-disabled)[^>]*>Answer ${open}<`));
    assert.match(html, new RegExp(`<button[^>]* aria-disabled="true">Answer ${waits}<`));
    assert.match(html, /It waits until you have seen the whole item\. A refusal need not wait\./);
    assert.doesNotMatch(html, /<textarea/);
  }
  // The word of a refusal is none in an item of another kind.
  const question = await dialog(READ(item({ said: permission("Which?", "allow", "deny").said! })));
  assert.equal(question.match(/aria-disabled="true">Answer \d</g)?.length, 2);
  assert.doesNotMatch(question, /A refusal need not wait/);
});

test("the choices of a question have a button only where the person's words are taken", async () => {
  const asked = permission(`A session asks the person a question with the tool AskUserQuestion, for this call:\n${JSON.stringify({ questions: [{ question: "Which?", header: "Kind", multiSelect: false, options: [{ label: "Red", description: "" }, { label: "Blue", description: "" }] }] })}`, "answer", "deny");
  const buttons = async (word: string): Promise<string[]> => buttonsOf(await dialog(READ(answered(word, 0, "person", asked))));
  assert.deepEqual(await buttons("on_its_way"), ["Choose 1", "Choose 2", "Give no answer", "Send", "Close"]);
  assert.deepEqual(await buttons("another_call"), ["Give no answer", "Close"]);
  // The one that the field holds says so to a reader of the screen as well, which hears no other word of it.
  const html = await dialog(READ(answered("on_its_way", 0, "person", asked)), { draft: "Blue" });
  const pressed = [...html.matchAll(/<button[^>]* aria-pressed="(true|false)" aria-label="([^"]*)"[^>]*>([^<]*)</g)].map(([, is, label, text]) => [is, label, text]);
  assert.deepEqual(pressed, [["false", "Choose 1 of question 1", "Choose 1"], ["true", "Choose 2 of question 1", "Chosen 2"]]);
});

test("neither markup nor a control character in the words of an option is acted on", async () => {
  const evil = words("<img src=x onerror=alert(1)>\u001b[2J\u202eyes");
  const html = await dialog(READ(item({ said: { question: evil, options: [{ text: evil, then: evil }], answer: null } })));
  assert.doesNotMatch(html, /<img/);
  assert.doesNotMatch(html, /[\u0000-\u0008\u000b-\u001f\u202e]/);
  assert.equal(html.match(/&lt;img src=x onerror=alert\(1\)&gt;\\u\{1b\}\[2J\\u\{202e\}yes/g)?.length, 3, "the question, the text and its effect");
});

test("a row draws the answer where it has an item and stop and pause where it has a session, under one element", async () => {
  const { part } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/part.ts")>("/src/tabs/cockpit/actions/part.ts");
  assert.deepEqual((part as { name: string }[]).map((one) => one.name), ["actions/needs", "actions/needs-became", "actions/rules", "actions/runs", "actions/runs-became", "actions/launch", "actions/budget"]);
  const row = async (id: string | null, of: string | null, state: string | null = of === null ? null : "open", went: string | null = null): Promise<string[]> => {
    const html = await under(renderer, "/src/tabs/cockpit/actions/Needs.vue", { id, item: of, state, went, name: "reviewer", run: "shop/export-214", node: null });
    assert.match(html, /^<div class="actions"/);
    assert.doesNotMatch(html, / went=/);
    const buttons = [...html.matchAll(/<button([^>]*)>([^<]*)</g)].map((found) => ({ gone: found[1]!.includes(`class="gone" disabled`), words: found[2]! }));
    // The room of the two buttons of an item stays where the item takes no answer.
    const stand = buttons.filter((one) => !one.gone).map((one) => one.words);
    assert.deepEqual(buttons.filter((one) => one.gone).map((one) => one.words), of !== null && !stand.includes("Answer") ? ["Answer", "Put aside"] : []);
    return stand;
  };
  const session = "019af232-b200-7301-8000-000000000000";
  assert.deepEqual(await row(session, ITEM), ["Answer", "Put aside", "Stop", "Pause"]);
  assert.deepEqual(await row(null, ITEM), ["Answer", "Put aside"]);
  assert.deepEqual(await row(session, null), ["Stop", "Pause"]);
  assert.deepEqual(await row(null, null), []);
  // What a rule took the person may still overturn. An item that waits no more, and one in a state that
  // the page does not know, takes no answer, while its session is steered as before.
  assert.deepEqual(await row(session, ITEM, "taken"), ["Answer", "Put aside", "Stop", "Pause"]);
  for (const state of ["answered", "expired", "withdrawn", "other", "on_hold", null]) assert.deepEqual(await row(session, ITEM, state), ["Stop", "Pause"], String(state));
  // An answered one takes another answer while its session may wait, and none by a word that the page does not know.
  for (const word of ["on_its_way", "not_reached", "needs_words", "another_call", "rule_over", "unknown"]) assert.deepEqual(await row(session, ITEM, "answered", word), ["Answer", "Put aside", "Stop", "Pause"], word);
  for (const word of ["reached", "earlier", "gone", "handed_on"]) assert.deepEqual(await row(session, ITEM, "answered", word), ["Stop", "Pause"], word);
});
