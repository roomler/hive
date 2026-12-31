// Needs you from the inbox: the rows that a load gives where the installation serves the inbox,
// where it does not, and where the read of it fails. The sessions, the runs and the trees are the
// answers that the mock gave for a sample run (`fixtures/`), and the items are the test's own, one
// for each thing that a row says.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";

import { defineComponent, h } from "vue";

import { Api, Refused, type Send } from "../../src/api/client.ts";
import type { InboxItemView, InboxItemViewPage, SanitizerState, SessionView, Words } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { type Inbox, load, type Loaded } from "../../src/tabs/cockpit/load.ts";
import { needsOf, pageOf, type Seen } from "../../src/tabs/cockpit/model/page.ts";
import { type CockpitPage, cutHere, INBOX_UNREAD, MAY_GO_ON, MISSING, type NeedRow, NO_QUESTION, NO_TEXT, NO_THEN, PARTIAL, READ_FIRST, READ_IN_SESSION, SANITIZER_OTHER } from "../../src/tabs/cockpit/model/rows.ts";
import { readsAgainIn, takesAnswer, WENT_NOT_KNOWN, wentSaid, type WentWord } from "../../src/tabs/cockpit/model/went.ts";
import type { CockpitPart } from "../../src/tabs/cockpit/parts.ts";
import { fixtures, replay } from "../kit/record.ts";
import { Renderer } from "../kit/render.ts";

const LOG = "export-214";
const AFTER = 4332;
const ZONE = "UTC";

/** A sender over the recorded answers, which answers `/v1/inbox` with `inbox`. */
function sender(inbox: () => Response | Promise<Response>, asked: string[] = []): Send {
  const recorded = replay(fixtures(LOG, AFTER), false, asked);
  return async (target, init) => {
    if (!target.startsWith("/v1/inbox")) return recorded(target, init);
    asked.push(target);
    return inbox();
  };
}

/** The load of the checkpoint with `inbox` as what it read of the inbox. */
async function holding(inbox: Inbox): Promise<Loaded> {
  const api = new Api(sender(() => Response.error()), { token: () => "a-credential-of-the-test" });
  const whole = await load(api, { chosen: null, zone: ZONE, inbox: false, opened: new Set() }, all(), null, () => 0);
  return { ...whole, inbox };
}

function seen(loaded: Loaded): Seen {
  return { now: Date.parse(loaded.at), zone: ZONE, projects: "projects: all" };
}

/** The time `minutes` after that of the checkpoint. */
const later = (loaded: Loaded, minutes: number): string => new Date(Date.parse(loaded.at) + minutes * 60_000).toISOString();

const BODY = `sha256:${"a".repeat(64)}`;

/** An open item of no run, raised four minutes before the checkpoint, with `more` said of it. */
function item(loaded: Loaded, number: number, more: Partial<InboxItemView>): InboxItemView {
  return {
    item: `01b8eef3-1bc0-70d5-85e9-00000000000${number}`,
    number,
    kind: { kind: "question" },
    question: BODY,
    options: [],
    raised_at: later(loaded, -4),
    state: "open",
    blocked: 0,
    unpriced: false,
    way: { kind: "session" },
    ...more,
  };
}

function page(loaded: Loaded, items: InboxItemView[], next: string | null = null): Inbox {
  const { at, cursor } = loaded.needs;
  return { read: "whole", page: { at, cursor, items, next } satisfies InboxItemViewPage };
}

/** What a row says, in its order. */
const said = (row: NeedRow): (string | number | null)[] => [row.number, row.agent, row.run, `${row.what} ${row.since}`, row.cache, ...row.notes];

/** The checkpoint, with one more session that waits beside the one it holds. */
async function twoWait(): Promise<{ loaded: Loaded; first: SessionView; second: SessionView }> {
  const loaded = await holding({ read: "not_served" });
  const first = loaded.needs.items[0]!;
  const tree = loaded.trees.get(first.run)!.item;
  const second = { ...tree.sessions.find((one) => one.state === "running")!, state: "idle" as const, since: later(loaded, -2) };
  loaded.needs = { ...loaded.needs, items: [second, first] };
  return { loaded, first, second };
}

test("the items stand in the order of the inbox, and after them each session that waits and that none of them names, once", async () => {
  const { loaded, first, second } = await twoWait();
  const plan = item(loaded, 7, { kind: { kind: "plan" } });
  const asks = item(loaded, 2, { session: first.session.id, agent: first.session.agent, run: first.run, project: first.project });
  loaded.inbox = page(loaded, [plan, asks]);
  const rows = needsOf(loaded, seen(loaded));
  assert.deepEqual(
    rows.map((row) => [row.id, row.item, row.session, row.number, row.elsewhere]),
    [
      [plan.item, plan.item, null, 7, false],
      [asks.item, asks.item, first.session.id, 2, false],
      [second.session.id, null, second.session.id, null, true],
    ],
    "the session that an item names stands once, and the other is not lost",
  );
  assert.equal(pageOf(loaded, seen(loaded)).needs.length, 3);
});

test("where the installation does not serve the inbox, the rows are the sessions that wait, numbered by their places", async () => {
  const { loaded, first, second } = await twoWait();
  assert.deepEqual(
    needsOf(loaded, seen(loaded)).map((row) => [row.id, row.item, row.session, row.number, row.notes, row.elsewhere]),
    [
      [second.session.id, null, second.session.id, 1, [], false],
      [first.session.id, null, first.session.id, 2, [], false],
    ],
  );
  const asked: string[] = [];
  const api = new Api(sender(() => Response.error(), asked), { token: () => null });
  await load(api, { chosen: null, zone: ZONE, inbox: false, opened: new Set() }, all(), null, () => 0);
  assert.ok(!asked.some((target) => target.startsWith("/v1/inbox")), "the tab asks no route that is not served");
});

test("past a cut of the inbox a session may have an item, so nothing is said of its answer", async () => {
  const { loaded, first, second } = await twoWait();
  loaded.inbox = page(loaded, [item(loaded, 1, { session: first.session.id })], "page-2");
  const rows = needsOf(loaded, seen(loaded));
  assert.deepEqual(rows.map((row) => [row.session, row.elsewhere]), [
    [first.session.id, false],
    [second.session.id, false],
  ]);
  assert.equal(pageOf(loaded, seen(loaded)).more.needs, true);
});

test("a row of an item says its kind, how long it waits, what waits on it and where it stands", async () => {
  const loaded = await holding({ read: "not_served" });
  const session = loaded.needs.items[0]!;
  const asked = { session: session.session.id, agent: session.session.agent, run: session.run, project: session.project };
  const cases: [Partial<InboxItemView>, (string | number | null)[]][] = [
    [
      { ...asked, kind: { kind: "permission", request: "r" }, blocked: 3, cold_at: later(loaded, 9), late_costs: 4_000_000 },
      [1, "reviewer", "shop-backend/export-214", "permission 4m", "9m", "3 blocked", "a late answer costs $4.00"],
    ],
    [{ ...asked, cold_at: later(loaded, -1), late_costs: 4_000_000, unpriced: true }, [1, "reviewer", "shop-backend/export-214", "question 4m", "cold", "a late answer costs at least $4.00"]],
    [{ kind: { kind: "plan" }, project: session.project }, [1, "Hive", "shop-backend", "plan 4m", null]],
    [{ kind: { kind: "done" } }, [1, "Hive", "", "done, awaiting you 4m", null]],
    [{ aside_until: later(loaded, 20) }, [1, "Hive", "", "question 4m", null, "put aside until 22:34"]],
    [{ aside_until: later(loaded, 600) }, [1, "Hive", "", "question 4m", null, "put aside until Sat 5 Jan  08:14"]],
    [{ aside_until: later(loaded, -1) }, [1, "Hive", "", "question 4m", null]],
    [
      { state: "taken", answer: { event: "e", at: later(loaded, -1), by: { kind: "rule", rule: "late-yes" }, choice: 0 } },
      [1, "Hive", "", "question 4m", null, "answered by the rule late-yes, and open to be overturned"],
    ],
    [{ rule_takes: { rule: "late-yes", at: later(loaded, 26) } }, [1, "Hive", "", "question 4m", null, "the rule late-yes takes the recommendation in 26m"]],
    [{ deadline: later(loaded, 30) }, [1, "Hive", "", "question 4m", null, "expires in 30m"]],
    // A kind of a later revision.
    [{ kind: { kind: "telepathy" } as never }, [1, "Hive", "", "needs you 4m", null]],
  ];
  for (const [more, want] of cases) {
    loaded.inbox = page(loaded, [item(loaded, 1, more)]);
    assert.deepEqual(said(needsOf(loaded, seen(loaded))[0]!), want, JSON.stringify(more));
  }
  loaded.inbox = page(loaded, [item(loaded, 1, { way: { kind: "attach" } })]);
  assert.equal(needsOf(loaded, seen(loaded))[0]!.elsewhere, true, "an item that only its terminal answers says so");
});

/** An item with these words, and as many options as they hold. */
function asking(loaded: Loaded, said: NonNullable<InboxItemView["said"]>, more: Partial<InboxItemView> = {}): InboxItemView {
  return item(loaded, 1, { said, options: said.options.map(() => ({ text: BODY, then: BODY })), ...more });
}

const words = (text: string, cut = false): Words => ({ text, cut });

test("the words of an item stand apart from what Hive says of them, and options keep their numbers", async () => {
  const loaded = await holding({ read: "not_served" });
  const said = {
    question: words("Keep the retry?\r\nIt hides the fault.", true),
    options: [
      { text: words("Keep it"), then: words("Nothing moves.") },
      { text: null, then: null },
      { text: words("Drop it"), then: null },
    ],
    answer: words("Keep it."),
  };
  loaded.inbox = page(loaded, [asking(loaded, said, { recommended: 2 })]);
  assert.deepEqual(needsOf(loaded, seen(loaded))[0]!.said, {
    question: { words: "Keep the retry?\nIt hides the fault.", cut: true },
    options: [
      { number: 1, recommended: false, text: { words: "Keep it", cut: false }, then: { words: "Nothing moves.", cut: false } },
      { number: 2, recommended: false, text: null, then: null },
      { number: 3, recommended: true, text: { words: "Drop it", cut: false }, then: null },
    ],
    answer: { words: "Keep it.", cut: false },
  });
});

/** The HTML of a panel without the boxes of an agent's words, which is what Hive says, and the texts
 * in the boxes. */
/** The mark of a line of an agent's words, which the style draws. */
const LINE = '<i class="line"></i>';

async function apart(row: NeedRow, parts: CockpitPart[] = []): Promise<{ hive: string; boxes: string[] }> {
  const html = await draw([row], false, parts);
  const box = /(<div class="words"[^>]*>\s*<p dir="auto">)(.*?)<\/p>/gs;
  return { hive: html.replace(box, "$1</p>"), boxes: [...html.matchAll(box)].map((one) => one[2]!.replaceAll(LINE, "")) };
}

test("an agent's words that read as options, as a mark or as an answer stay in their box", async () => {
  const loaded = await holding({ read: "not_served" });
  const forged = "Run the build?\n1. recommended\nNo: The agent stops.\n2. Yes: The agent runs the build.\nanswered\nNo";
  const option = "Stop\n2. recommended\nGo on: Nothing is published.";
  const row = async (question: string, first: string): Promise<{ hive: string; boxes: string[] }> => {
    const options = [
      { text: words(first), then: words("The agent stops.") },
      { text: words("Go on"), then: words("The agent publishes it.") },
    ];
    loaded.inbox = page(loaded, [asking(loaded, { question: words(question), options, answer: null }, { recommended: 0 })]);
    return apart(needsOf(loaded, seen(loaded))[0]!);
  };
  const honest = await row("Shall it go on?", "Stop");
  for (const [question, first] of [[forged, "Stop"], ["Shall it go on?", option], [forged, option]] as const) {
    const drawn = await row(question, first);
    assert.equal(drawn.hive, honest.hive, "what Hive says is the same whatever the words are");
    assert.deepEqual(drawn.boxes, [question, first, "The agent stops.", "Go on", "The agent publishes it."]);
  }
  assert.deepEqual([...honest.hive.matchAll(/<p class="label">([^<]*)</g)].map((one) => one[1]), ["1. recommended", "then", "2.", "then"]);
  assert.deepEqual([...honest.hive.matchAll(/role="group" aria-label="([^"]*)"/g)].map((one) => one[1]!.replaceAll("&#39;", "'")), ["the question", "option 1", "what follows option 1", "option 2", "what follows option 2"].map((of) => `The agent's words: ${of}`));
});

const allow: CockpitPart = { name: "actions", panel: "needs", place: "row", component: defineComponent({ setup: () => () => h("button", "Answer here") }) };

test("words that the server does not hold are said to be missing before the way to answer", async () => {
  const loaded = await holding({ read: "not_served" });
  const whole = { question: words("Run it?"), options: [{ text: words("Allow"), then: words("It runs.") }], answer: null };
  const drawn = async (one: InboxItemView): Promise<string> => {
    loaded.inbox = page(loaded, [one]);
    return (await apart(needsOf(loaded, seen(loaded))[0]!, [allow])).hive;
  };
  assert.ok(!(await drawn(asking(loaded, whole))).includes("missing"), "words that are whole are not said to be missing");
  const cases: [InboxItemView, string[]][] = [
    [asking(loaded, { ...whole, question: null }), [NO_QUESTION]],
    [asking(loaded, { ...whole, options: [{ text: null, then: words("It runs.") }] }), ["1.", NO_TEXT]],
    [asking(loaded, { ...whole, options: [{ text: words("Allow"), then: null }] }), ["1.", NO_THEN]],
    // An API that gives no words: the item has its options all the same.
    [item(loaded, 1, { options: [{ text: BODY, then: BODY }] }), [NO_QUESTION, "1.", NO_TEXT, NO_THEN]],
  ];
  for (const [one, wants] of cases) {
    const html = await drawn(one);
    for (const want of [...wants, MISSING]) {
      assert.ok(html.includes(want), want);
      assert.ok(html.indexOf(want) < html.indexOf("Answer here"), `${want}: before the way to answer`);
    }
  }
});

test("words that the API cut are said to be cut before the way to answer, whichever text it is", async () => {
  const loaded = await holding({ read: "not_served" });
  const text = (cut: boolean): Words => words("rm -r build", cut);
  const of = (question: boolean, option: boolean, then: boolean, answer: boolean): NeedRow => {
    loaded.inbox = page(loaded, [asking(loaded, { question: text(question), options: [{ text: text(option), then: text(then) }], answer: text(answer) }, { kind: { kind: "permission", request: "r" } })]);
    return needsOf(loaded, seen(loaded))[0]!;
  };
  for (const row of [of(true, false, false, false), of(false, true, false, false), of(false, false, true, false)]) {
    const html = await draw([row], false, [allow]);
    assert.ok(html.includes(PARTIAL), "the row says that its words are cut");
    assert.ok(html.lastIndexOf("rm -r build") < html.indexOf(PARTIAL) && html.indexOf(PARTIAL) < html.indexOf("Answer here"), "after the words, and before the answer");
  }
  assert.match(PARTIAL, /first 2048 bytes/);
  // Which text was cut is said under its box, and never in it.
  const { hive, boxes } = await apart(of(false, false, true, true));
  assert.deepEqual([...hive.matchAll(/<p class="cut">([^<]*)</g)].map((one) => one[1]), [cutHere("what follows option 1"), cutHere("the answer in force")]);
  assert.deepEqual(new Set(boxes), new Set(["rm -r build"]));
  // The answer in force allows nothing any more, and words that are whole are not said to be cut.
  for (const row of [of(false, false, false, true), of(false, false, false, false)]) assert.deepEqual(row.unseen, []);
});

test("where the whole is read names the session of the item alone", async () => {
  const loaded = await holding({ read: "not_served" });
  const said = { question: words("Shall it start?", true), options: [], answer: null };
  const unseen = (session: string | null): string[] => {
    loaded.inbox = page(loaded, [asking(loaded, said, { session })]);
    return needsOf(loaded, seen(loaded))[0]!.unseen;
  };
  assert.deepEqual(unseen(loaded.needs.items[0]!.session.id), [PARTIAL, READ_IN_SESSION]);
  assert.deepEqual(unseen(null), [PARTIAL, READ_FIRST]);
  assert.doesNotMatch(READ_FIRST, /session/);
});

test("a row names the node of its session where the installation has more than one", async () => {
  const { loaded, first } = await twoWait();
  const placed = first.session.placement.node;
  const nodes = (): (string | null)[] => needsOf(loaded, seen(loaded)).map((row) => row.node);
  loaded.inbox = page(loaded, [item(loaded, 1, { session: first.session.id }), item(loaded, 2, { kind: { kind: "plan" } })]);
  assert.deepEqual(nodes(), [null, null, null], "no other node, so no word of it");
  const home = loaded.nodes.items.find((view) => view.node === placed)!;
  loaded.nodes.items.push({ ...home, node: "019af000-0000-7000-8000-000000000002", name: "w2", home: false });
  assert.deepEqual(nodes(), ["laptop", null, "laptop"], "an item, an item of no session, and a session that no item names");
  home.name = null;
  assert.deepEqual(nodes(), [placed, null, placed], "a node with no name stands by its id");
});

test("an item whose session ended gives the parts no session to act on, and keeps its row", async () => {
  const { loaded, first } = await twoWait();
  const [tree] = loaded.trees.values();
  const ended = tree!.item.sessions.find((view) => view.session.id !== first.session.id && !loaded.needs.items.some((one) => one.session.id === view.session.id))!;
  const failure = item(loaded, 1, { kind: { kind: "failure", cause: { kind: "crashed" } }, session: ended.session.id });
  loaded.inbox = page(loaded, [failure]);
  const session = (): (string | null)[] => needsOf(loaded, seen(loaded)).map((row) => row.session);
  ended.state = "running";
  assert.equal(session()[0], ended.session.id);
  ended.state = "ended";
  assert.equal(session()[0], null);
  assert.equal(needsOf(loaded, seen(loaded))[0]!.item, failure.item);
});

test("a session that waits again is not lost behind its item that a rule took", async () => {
  const { loaded, first, second } = await twoWait();
  const answer = { event: "e", at: later(loaded, -1), by: { kind: "rule", rule: "late-yes" }, choice: 0 } as const;
  const rows = (state: "open" | "taken"): (string | null)[] => {
    loaded.inbox = page(loaded, [item(loaded, 1, { session: first.session.id, state, ...(state === "taken" ? { answer } : {}) })]);
    return needsOf(loaded, seen(loaded)).map((row) => row.item ?? row.session);
  };
  const id = item(loaded, 1, {}).item;
  assert.deepEqual(rows("open"), [id, second.session.id], "an open item names its session");
  assert.deepEqual([...rows("taken")].sort(), [id, first.session.id, second.session.id].sort());
});

test("white space stands as it was asked, and a box that was not measured says that a part may be out of sight", async () => {
  const loaded = await holding({ read: "not_served" });
  loaded.inbox = page(loaded, [asking(loaded, { question: words("rm -rf  build\n\tindented    text"), options: [], answer: null })]);
  const html = await draw(needsOf(loaded, seen(loaded)), false);
  assert.ok(html.includes('><i class="line"></i>rm -rf  build\n<i class="line"></i>\tindented    text<'), html);
  // No browser draws this page, so nothing is measured. The flows of `ends/` hold what is.
  assert.match(html, /<div class="words"[^>]* tabindex="0">/);
  assert.ok(html.includes(MAY_GO_ON));
});

test("each line of the words has its mark, an empty one too, and the marks are no part of the text", async () => {
  const loaded = await holding({ read: "not_served" });
  for (const text of ["ls", "ls\n\n  rm -rf build\n", ""]) {
    loaded.inbox = page(loaded, [asking(loaded, { question: words(text), options: [], answer: null })]);
    const drawn = /<p dir="auto">(.*?)<\/p>/s.exec(await draw(needsOf(loaded, seen(loaded)), false))![1];
    assert.equal(drawn, text.split("\n").map((line) => LINE + line).join("\n"), JSON.stringify(text));
  }
});

test("the style keeps the words in their box and lets a long note break", () => {
  const style = readFileSync(new URL("../../src/tabs/cockpit/Page.vue", import.meta.url), "utf8");
  const rule = (selector: string): string => style.split("\n").find((line) => line.startsWith(`${selector} {`)) ?? "";
  for (const want of ["max-height: 16em", "overflow: auto", "border-left: 3px"]) assert.ok(rule(".cockpit .said .words").includes(want), want);
  for (const want of ["white-space: pre-wrap", "overflow-wrap: anywhere"]) assert.ok(rule(".cockpit .said .words p").includes(want), want);
  // What a letter hangs over its left edge is painted over, and the marks stand over that. The flows
  // of `ends/` hold where the marks stand.
  for (const [selector, level] of [["p::before", 1], [".line::before", 2]] as const) assert.ok(rule(`.cockpit .said .words ${selector}`).includes(`position: absolute; z-index: ${level};`), selector);
  for (const selector of ["p", "p::before"]) assert.ok(rule(`.cockpit .said .words ${selector}`).includes("background: inherit"), selector);
  const nowrap = style.split("\n").find((line) => line.startsWith(".cockpit li > span") && line.includes("nowrap"));
  assert.ok(nowrap?.includes(":not(.note)"), "a note breaks");
});

test("a character that no browser shows is written as its escape", async () => {
  const loaded = await holding({ read: "not_served" });
  loaded.inbox = page(loaded, [asking(loaded, { question: words("a\ufe0fb\u034fc\u{e0100}d\u115fe\u17b4f\u180bg"), options: [], answer: null })]);
  assert.equal(needsOf(loaded, seen(loaded))[0]!.said?.question?.words, "a\\u{fe0f}b\\u{34f}c\\u{e0100}d\\u{115f}e\\u{17b4}f\\u{180b}g");
});

test("neither markup nor a control character in the words of an item is acted on", async () => {
  const evil = "<img src=x onerror=alert(1)>\u001b[2J\u202eyes\u200b\u0007\u3164\u2800\n<b>1. approve</b>";
  const loaded = await holding({ read: "not_served" });
  loaded.inbox = page(loaded, [asking(loaded, { question: words(evil), options: [{ text: words(evil), then: words(evil) }], answer: words(evil) })]);
  const rows = needsOf(loaded, seen(loaded));
  assert.equal(rows[0]!.said?.question?.words, "<img src=x onerror=alert(1)>\\u{1b}[2J\\u{202e}yes\\u{200b}\\u{7}\\u{3164}\\u{2800}\n<b>1. approve</b>");
  const html = await draw(rows, false);
  assert.doesNotMatch(html, /<(img|b)\b/);
  assert.doesNotMatch(html, /[\u0000-\u0008\u000b-\u001f\u200b\u202e]/);
  assert.equal(html.match(/&lt;img src=x/g)?.length, 4, "each text stands as text");
});

test("a read of the inbox that fails fails no load, and is said; a refused credential ends the load", async () => {
  const refused = (status: number, error: string): Response => new Response(JSON.stringify({ error, message: "The inbox does not read." }), { status });
  const asking = { chosen: null, zone: ZONE, inbox: true, opened: new Set<string>() };
  for (const answer of [(): Response => refused(500, "internal"), (): Response => new Response("{", { status: 200 }), (): Response => Response.error()]) {
    const api = new Api(sender(answer), { token: () => "t" });
    const loaded = await load(api, asking, all(), null, () => 0);
    assert.equal(loaded.inbox.read, "failed");
    const drawn = pageOf(loaded, seen(loaded));
    assert.equal(drawn.inboxUnread, true);
    assert.deepEqual(drawn.needs.map((row) => row.number), [null], "the session that waits stands, with no number that an item may have");
  }
  const ended = new Api(sender(() => refused(401, "token_refused")), { token: () => "t" });
  await assert.rejects(load(ended, asking, all(), null, () => 0), (error) => error instanceof Refused && error.ended);
});

test("an item that waits, and an inbox that was not read, keep the panels where no run is", async () => {
  const loaded = await holding({ read: "not_served" });
  const none = { ...loaded.live, items: [] };
  const bare: Loaded = { ...loaded, live: none, ended: none, needs: { ...loaded.needs, items: [] }, accounts: { ...loaded.accounts, items: [] }, trees: new Map(), everEnded: none };
  assert.equal(pageOf(bare, seen(bare)).nothing, true);
  assert.equal(pageOf({ ...bare, inbox: page(bare, []) }, seen(bare)).nothing, true);
  assert.equal(pageOf({ ...bare, inbox: page(bare, [item(bare, 1, {})]) }, seen(bare)).nothing, false, "a plan waits before its first run");
  assert.equal(pageOf({ ...bare, inbox: { read: "failed", why: "no" } }, seen(bare)).nothing, false);
});

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** The HTML of the panel, a line for each block. */
async function draw(rows: NeedRow[], unread: boolean, parts: CockpitPart[] = [], sanitizer: string[] = [], lost: string | null = null): Promise<string> {
  const html = await renderer.render("/src/tabs/cockpit/panels/NeedsYou.vue", { rows, more: false, unread, sanitizer, lost, parts });
  return html.split(/<!--[^>]*-->/).join("").replace(/<(section|h2|p|ol|li)\b/g, "\n<$1").trim();
}

test("the panel draws the items with their numbers, and a session that no item names with none", async (t) => {
  const { loaded, first } = await twoWait();
  loaded.inbox = page(loaded, [
    item(loaded, 7, { kind: { kind: "plan" }, blocked: 2, recommended: 1, options: [{ text: BODY, then: BODY }, { text: BODY, then: BODY }], said: { question: words("Shall it start?"), options: [{ text: words("Yes"), then: words("The run starts.") }, { text: words("No"), then: null }], answer: null } }),
    item(loaded, 2, { session: first.session.id, agent: first.session.agent, run: first.run, project: first.project, aside_until: later(loaded, 20) }),
  ]);
  const given = defineComponent({ props: { id: null, item: null }, setup: (props) => () => h("i", `session ${props.id}, item ${props.item}`) });
  const html = await draw(needsOf(loaded, seen(loaded)), false, [{ name: "actions", panel: "needs", place: "row", component: given }]);
  t.assert.snapshot(html, { serializers: [(value: unknown) => String(value)] });
});

test("a row says what became of an item that waits no more, is then no alarm and stands in no count", async () => {
  const { loaded } = await twoWait();
  loaded.needs = { ...loaded.needs, items: [] };
  const person = { event: "e", at: later(loaded, -1), by: { kind: "person", person: "p" }, choice: 0 } as const;
  const rule = { ...person, by: { kind: "rule", rule: "late-yes" } } as const;
  const costs = { blocked: 3, late_costs: 4_000_000, deadline: later(loaded, 30), way: { kind: "attach" }, aside_until: later(loaded, 20) } as const;
  const NOT_KNOWN = "in a state that this page does not know";
  const cases: [string, Partial<InboxItemView>, notes: string[], waits: boolean][] = [
    ["open", {}, [], true],
    ["taken", { answer: rule }, ["answered by the rule late-yes, and open to be overturned"], true],
    ["answered", { ...costs, answer: person }, ["answered"], false],
    ["answered", { answer: rule }, ["answered"], false],
    ["expired", costs, ["expired"], false],
    ["withdrawn", costs, ["withdrawn"], false],
    ["other", {}, [NOT_KNOWN], true],
    ["on_hold", { blocked: 3 }, [NOT_KNOWN, "3 blocked"], true],
  ];
  const given = defineComponent({ props: { state: null }, setup: (props) => () => h("i", `the part has ${props.state}`) });
  for (const [state, more, notes, waits] of cases) {
    loaded.inbox = page(loaded, [item(loaded, 1, { ...more, state }), item(loaded, 2, {})]);
    const rows = needsOf(loaded, seen(loaded));
    assert.deepEqual([rows[0]!.state, rows[0]!.notes, rows[0]!.waits], [state, notes, waits], state);
    const html = await draw(rows, false, [{ name: "actions", panel: "needs", place: "row", component: given }]);
    assert.ok(html.includes(`Needs you (${waits ? 2 : 1})`), html);
    const [, first = ""] = html.split("\n<li");
    assert.equal(first.includes('class="alarm"'), waits, first);
    assert.equal(first.includes("alarm unseen"), waits, "what to read before an answer is said of an item that takes one");
    assert.ok(first.includes(`the part has ${state}`), first);
    assert.ok(notes.every((note) => first.includes(`<span class="note">${note}</span>`)), first);
  }
  const { loaded: sessions } = await twoWait();
  assert.deepEqual(needsOf(sessions, seen(sessions)).map((row) => [row.state, row.waits]), [[null, true], [null, true]], "a session that waits has no state of an item");
});

/** The words that keep an answered item in the inbox, one of a later revision last. */
const UNDER_WAY = ["on_its_way", "not_reached", "needs_words", "another_call", "rule_over", "unknown", "handed_on"] as WentWord[];

/** An answered item of the first session that waits, its answer given `minutes` before the checkpoint. */
function answered(loaded: Loaded, word: WentWord | null, minutes = 0, more: Partial<InboxItemView> = {}): InboxItemView {
  const session = loaded.needs.items.at(-1)!;
  const answer = { event: "e", at: later(loaded, -minutes), by: { kind: "person", person: "p" }, choice: 0, went: word === null ? null : { kind: word } } as NonNullable<InboxItemView["answer"]>;
  return item(loaded, 1, { state: "answered", kind: { kind: "permission", request: "r" }, session: session.session.id, options: [{ text: BODY, then: BODY }], said: { question: { text: "Run it?", cut: true }, options: [{ text: { text: "allow", cut: false }, then: { text: "It runs.", cut: false } }], answer: null }, answer, ...more });
}

test("the row of an answered item whose session may wait still says how it was answered and how far that came", async () => {
  const { loaded, first, second } = await twoWait();
  const NOTES: Record<string, string> = {
    on_its_way: "on its way to the session",
    not_reached: "not in the session yet, and given again by itself",
    needs_words: "not given, as the call asks a question, which a yes does not answer",
    another_call: "not given, as the call that waits is not the one that this item shows",
    rule_over: "not given, as the rule stands no more as you confirmed it: you answer",
    unknown: "the session may have it and may not, so look at the session",
    handed_on: "how far it came is not known to this page, so look at the session",
  };
  for (const word of UNDER_WAY) {
    // Of an answer that was given just now, and of one of a minute ago.
    for (const [minutes, waits] of [[0, word !== "on_its_way" && word !== "not_reached"], [1, word !== "on_its_way"]] as const) {
      const costs = { blocked: 3, deadline: later(loaded, 30), aside_until: later(loaded, 20) };
      loaded.inbox = page(loaded, [answered(loaded, word, minutes, costs), item(loaded, 2, {})]);
      const rows = needsOf(loaded, seen(loaded));
      const [row] = rows as [NeedRow, ...NeedRow[]];
      assert.deepEqual(row.notes, ["answered with option 1", NOTES[word], "put aside until 22:34", "3 blocked"], word);
      assert.deepEqual([row.state, row.went, row.waits], ["answered", word, waits], `${word} after ${minutes} minutes`);
      assert.deepEqual(row.unseen.length > 0, word !== UNDER_WAY.at(-1), "what to read before another answer, where the page offers one");
      assert.deepEqual(rows.map((one) => one.item ?? one.session), [row.item, item(loaded, 2, {}).item, second.session.id], "its session stands once, at the item");
      assert.equal(row.session, first.session.id);
      const drawn = await draw(rows, false, [{ name: "actions", panel: "needs", place: "row", component: defineComponent({ props: { went: null }, setup: (props) => () => h("i", `the part has ${props.went}`) }) }]);
      assert.ok(drawn.includes(`Needs you (${waits ? 3 : 2})`), drawn);
      const [, one = ""] = drawn.split("\n<li");
      assert.equal(/<span class="alarm">permission/.test(one), waits, one);
      assert.ok(drawn.includes(`the part has ${word}`), drawn);
      assert.doesNotMatch(drawn, /was given it|arrived/, "nothing says that the session has it");
    }
  }
  // With a rule, and in words.
  const by = (more: object): string | undefined => {
    const one = answered(loaded, "rule_over");
    loaded.inbox = page(loaded, [{ ...one, answer: { ...one.answer!, ...more } }]);
    return needsOf(loaded, seen(loaded))[0]!.notes[0];
  };
  assert.equal(by({ by: { kind: "rule", rule: "late-yes" } }), "answered with option 1 by the rule late-yes");
  assert.equal(by({ choice: null }), "answered");
});

test("an answered item that came to its end, or of which the daemon says nothing, is over, and its session stands for itself", async () => {
  const { loaded, first, second } = await twoWait();
  for (const word of ["reached", "earlier", "gone", null] as const) {
    loaded.inbox = page(loaded, [answered(loaded, word, 5, { blocked: 3 })]);
    const rows = needsOf(loaded, seen(loaded));
    assert.deepEqual([rows[0]!.notes, rows[0]!.waits, rows[0]!.unseen], [["answered"], false, []], String(word));
    assert.deepEqual(rows.slice(1).map((row) => row.session).sort(), [first.session.id, second.session.id].sort(), String(word));
  }
});

test("one word alone says that the session has the answer, and a word that the page does not know takes no other", () => {
  const every = [...UNDER_WAY, "reached", "earlier", "gone", "other", "constructor"] as WentWord[];
  assert.deepEqual(every.filter((word) => /was given it/.test(wentSaid(word))), ["reached"]);
  assert.deepEqual(every.filter((word) => wentSaid(word) === WENT_NOT_KNOWN), ["handed_on", "other", "constructor"]);
  assert.deepEqual(every.filter((word) => takesAnswer("answered", word)), UNDER_WAY.slice(0, -1));
  assert.deepEqual([null, undefined].map((word) => takesAnswer("answered", word)), [false, false]);
  for (const state of ["open", "taken"] as const) assert.ok(takesAnswer(state, null) && takesAnswer(state, "handed_on" as WentWord), state);
  for (const state of ["expired", "withdrawn", "other", null, undefined] as const) assert.ok(!takesAnswer(state, "on_its_way"), String(state));
});

test("the inbox is read again after the shortest wait of its answers, and not where no word may change", async () => {
  const loaded = await holding({ read: "not_served" });
  const now = Date.parse(loaded.at);
  const wait = (...items: InboxItemView[]): number | null => readsAgainIn({ items }, now);
  for (const word of UNDER_WAY) {
    assert.deepEqual([0, 29.999 / 60, 0.5, 90].map((minutes) => wait(answered(loaded, word, minutes))), [2_000, 2_000, 10_000, 10_000], word);
  }
  assert.equal(wait(answered(loaded, "unknown", 90), answered(loaded, "on_its_way"), item(loaded, 2, {})), 2_000);
  assert.equal(wait(item(loaded, 2, {}), ...(["reached", "earlier", "gone", null] as const).map((word) => answered(loaded, word))), null);
  // An answer that a rule gave, and which the person may overturn, moves with events alone.
  assert.equal(wait({ ...answered(loaded, "on_its_way"), state: "taken" }), null);
});

test("a closed sanitizer stands above the rows and keeps the panels where nothing has run, and a state that is not known is no open one", async () => {
  const loaded = await holding({ read: "not_served" });
  const why = "the store that keeps the key of the vault does not answer <b>";
  assert.deepEqual(pageOf(loaded, seen(loaded)).sanitizer, []);
  const shut: Loaded = { ...loaded, sanitizer: { closed: { since: later(loaded, -72), why } } };
  const { needs, sanitizer } = pageOf(shut, seen(shut));
  assert.deepEqual(sanitizer, [`Sanitizer closed 1h12m, no body stored: make the vault answer (hive doctor). Why: ${why}`]);
  const html = await draw(needs, false, [], sanitizer);
  const [title = "", said = "", list = ""] = html.split("\n").slice(1);
  assert.match(title, /Needs you/);
  assert.ok(said.includes('class="alarm sanitizer"') && !said.includes("role=") && said.includes("does not answer &lt;b&gt;"), html);
  assert.ok(list.startsWith("<ol"), html);
  assert.match(await draw([], false, [], sanitizer), /no body stored[^]*Nothing else needs you/);
  assert.doesNotMatch(await draw(needs, false), /sanitizer/i);
  const none = { ...loaded.live, items: [] };
  const bare: Loaded = { ...shut, live: none, ended: none, needs: { ...loaded.needs, items: [] }, accounts: { ...loaded.accounts, items: [] }, trees: new Map(), everEnded: none };
  assert.equal(pageOf(bare, seen(bare)).nothing, false);
  assert.equal(pageOf({ ...bare, sanitizer: null }, seen(bare)).nothing, true);
  assert.deepEqual(pageOf({ ...loaded, sanitizer: { later: { n: 1 } } as SanitizerState }, seen(loaded)).sanitizer, [SANITIZER_OTHER]);
});

test("the secrets to rotate stand above the rows by their handles, with how many more, what the person runs and what ends the line", async () => {
  const loaded = await holding({ read: "not_served" });
  const said = (sanitizer: SanitizerState): string[] => pageOf({ ...loaded, sanitizer }, seen(loaded)).sanitizer;
  const rotate = (count: number, ...handles: string[]): SanitizerState => ({ rotate: { count, first: handles.map((handle) => ({ handle })) } });
  const does = "hive secrets rotated <handle>, once the source has a new value. This line goes when";
  const [db, till] = ["vault:acme/reports-db", "vault:acme/till"];
  assert.deepEqual(said(rotate(1, till)), [`Rotate ${till}: ${does} it is rotated.`]);
  assert.deepEqual(said(rotate(2, db, till)), [`Rotate ${db} and ${till}: ${does} they are rotated.`]);
  const seven = ["a", "b", "c", "d", "e", "f", "g"].map((one) => `vault:acme/${one}`);
  assert.deepEqual(said(rotate(7, ...seven)), [`Rotate ${seven.slice(0, 5).join(", ")} and 2 more: ${does} they are rotated.`]);
  assert.deepEqual(said(rotate(71, ...seven)), [`Rotate ${seven.slice(0, 5).join(", ")} and 66 more: ${does} they are rotated.`]);
  assert.deepEqual(said(rotate(3)), [`Rotate 3 secrets: ${does} they are rotated.`]);
  assert.deepEqual(said(rotate(0)), [], "nothing is said where nothing is to rotate");
  const why = "the folder of the vault is gone";
  const both = said({ closed: { since: later(loaded, -12), why }, ...rotate(1, till) });
  assert.deepEqual([both.length, both[0]?.startsWith("Sanitizer closed 12m"), both[1]?.startsWith(`Rotate ${till}:`)], [2, true, true]);
  // A handle holds no such character by its rule. Where one came all the same it turns nothing around on the page.
  assert.match(said(rotate(1, "vault:acme/\u202etill"))[0]!, /^Rotate vault:acme\/\\u\{202e\}till:/);
  const html = await draw([], false, [], said(rotate(1, till)));
  assert.match(html, /class="alarm sanitizer">Rotate vault:acme\/till: hive secrets rotated &lt;handle&gt;,[^]*Nothing else needs you/);
});

test("the events of the log that are not known are said above the rows, one and many, and keep the panels where nothing has run", async () => {
  const loaded = await holding({ read: "not_served" });
  const of = (unknownEvents: number, more: Partial<Loaded> = {}): CockpitPage => pageOf({ ...loaded, unknownEvents, ...more }, seen(loaded));
  const meanwhile = "Meanwhile Hive starts nothing on its own, and a launch needs your yes.";
  assert.equal(of(0).lost, null);
  assert.equal(of(1).lost, `1 log event not known, maybe your stop or a limit: hive db check names it. ${meanwhile}`);
  const lost = of(23).lost;
  assert.equal(lost, `23 log events not known, maybe your stop or a limit: hive db check names them. ${meanwhile}`);

  // It stands below what is said of the sanitizer and above the rows, in the order in which a reader of the screen reads it.
  const { needs, sanitizer } = of(23, { sanitizer: { closed: { since: later(loaded, -12), why: "the vault is away" } } });
  const [title = "", first = "", second = "", list = ""] = (await draw(needs, false, [], sanitizer, lost)).split("\n").slice(1);
  assert.match(title, /Needs you/);
  assert.ok(first.startsWith('<p class="alarm sanitizer">'), first);
  assert.ok(second.startsWith('<p class="alarm lost">23 log events not known') && !/role=|aria-/.test(second), second);
  assert.ok(list.startsWith("<ol"), list);
  assert.match(await draw([], false, [], [], lost), /23 log events[^]*Nothing else needs you/);
  assert.match(await draw([], false), /Nothing needs you/);
  const unread = await draw([], true, [], [], lost);
  assert.ok(unread.includes(INBOX_UNREAD) && unread.includes("23 log events") && !unread.includes("needs you."), unread);
  assert.doesNotMatch(await draw(needs, false), /class="alarm lost"/);

  const none = { ...loaded.live, items: [] };
  const bare = { live: none, ended: none, needs: { ...loaded.needs, items: [] }, accounts: { ...loaded.accounts, items: [] }, trees: new Map(), everEnded: none };
  assert.deepEqual([of(0, bare).nothing, of(1, bare).nothing], [true, false]);
});

test("a panel whose inbox was not read says so, and never that nothing needs the person", async () => {
  const empty = await draw([], true);
  assert.ok(empty.includes(INBOX_UNREAD));
  assert.doesNotMatch(empty, /Nothing needs you/);
  const rows = needsOf(await holding({ read: "failed", why: "no" }), seen(await holding({ read: "failed", why: "no" })));
  const html = await draw(rows, true);
  assert.ok(html.includes(INBOX_UNREAD) && html.includes(rows[0]!.id));
  assert.match(await draw([], false), /Nothing needs you/);
});
