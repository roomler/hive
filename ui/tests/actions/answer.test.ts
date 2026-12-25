// The answer to an item of the inbox and putting it aside, in the Cockpit: what the page reads and sends
// and what it says after it, and the buttons and the dialog drawn in every state. The daemon is a fake
// that the test answers; the clicks of a person are the flows of `ends/`.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { Refused, Unreached } from "../../src/api/client.ts";
import { Press } from "../../src/api/press.ts";
import type { Accepted, InboxItemView, Words } from "../../src/api/generated.ts";
import { aboutOf, answerOf, asideOf, BY_PLACE, type ItemDeed, itemNames, type ItemRow, itemSaid, NO_ITEM, NO_REFUSAL, NOT_KNOWN, NOT_SENT, offerOf, REFUSAL_ALONE, TERMINAL, wordsWait } from "../../src/tabs/cockpit/actions/answer.ts";
import { Answering, type Read } from "../../src/tabs/cockpit/actions/answering.ts";
import { Commands, type Held, type Order, SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { inside, RESTS_MS, Sight } from "../../src/tabs/cockpit/actions/sight.ts";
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

/** The page over a daemon that holds one item, and answers each command as the test says. */
function page(first: InboxItemView = item()) {
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const daemon = { item: first as InboxItemView | Error | Promise<InboxItemView>, command: TAKEN as Accepted | Error | Promise<Accepted>, nodes: 1 };
  const sent: string[] = [];
  let reads = 0;
  const api = {
    get: async (id: string) => {
      if (id === "nodes.list") return { items: Array.from({ length: daemon.nodes }, () => ({})) };
      assert.equal(id, "inbox.get");
      reads += 1;
      if (daemon.item instanceof Error) throw daemon.item;
      return { at: AT, cursor: "m1.ab.8", item: await daemon.item };
    },
    command: async (press: Press, id: string, path: { item: string }, body: object) => {
      press.use();
      sent.push(`${id} ${path.item} ${JSON.stringify(body)}`);
      if (daemon.command instanceof Error) throw daemon.command;
      return daemon.command;
    },
  };
  const live = {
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
  return { answering, commands, daemon, sent, said, open, answer, press, moved, marked, settles, clock, listeners, reads: () => reads };
}

const WHO = 'item 3 of "reviewer", "shop/export-214", session 00000000, node "w2"';
const sent = (body: object): string => `inbox.answer ${ITEM} ${JSON.stringify(body)}`;
const refused = (status: number, message: string, again = false): Refused =>
  new Refused(status, { error: status === 409 ? "command_conflict" : "command_refused", message, parameter: null, cursor: null }, again);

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
  assert.equal(said(), `Answer to ${WHO}: Not answered. Another answer is in force.`);
  daemon.item = item({ answer: { ...IN_FORCE, event: "e2" } });
  await open();
  await answer(0);
  assert.equal(bodies[1], sent({ choice: 0, text: null, seen: "e2" }), "the person answers over the one that was shown");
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
  ["withdrawn", READ(item()), { waits: "This item was withdrawn." }],
  ["the times", READ(item()), { deed: "aside" }],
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

test("neither markup nor a control character in the words of an option is acted on", async () => {
  const evil = words("<img src=x onerror=alert(1)>\u001b[2J\u202eyes");
  const html = await dialog(READ(item({ said: { question: evil, options: [{ text: evil, then: evil }], answer: null } })));
  assert.doesNotMatch(html, /<img/);
  assert.doesNotMatch(html, /[\u0000-\u0008\u000b-\u001f\u202e]/);
  assert.equal(html.match(/&lt;img src=x onerror=alert\(1\)&gt;\\u\{1b\}\[2J\\u\{202e\}yes/g)?.length, 3, "the question, the text and its effect");
});

test("a row draws the answer where it has an item and stop and pause where it has a session, under one element", async () => {
  const { part } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/part.ts")>("/src/tabs/cockpit/actions/part.ts");
  assert.deepEqual((part as { name: string }[]).map((one) => one.name), ["actions/needs", "actions/needs-became", "actions/rules", "actions/runs", "actions/runs-became", "actions/launch"]);
  const row = async (id: string | null, of: string | null, state: string | null = of === null ? null : "open"): Promise<string[]> => {
    const html = await under(renderer, "/src/tabs/cockpit/actions/Needs.vue", { id, item: of, state, name: "reviewer", run: "shop/export-214", node: null });
    assert.match(html, /^<div class="actions"/);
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
});
