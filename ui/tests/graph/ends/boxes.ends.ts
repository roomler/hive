// The browser flows of the execution graph that need answers of a shape that no golden log holds,
// run by `just ui-ends <engine>` against the mock of `ep-7` at its last checkpoint, through the
// front of `./front.ts`, which changes four answers on their way to the page:
//
// - the tree makes the agent of ten generations, `finish`, an agent whose parent is not in the
//   answer, and the parent of three of its siblings, and gives it a role longer than its first line,
//   so that its card holds every line that a card can, the note, the strip of its generations and
//   the line of what it adds up to with them, and a first line that runs to its button to fold;
// - every session runs in a harness, with a model, on an account and on a node of longer names than
//   those of the log, and the last of the agent of ten generations holds a warm cache for an hour;
// - the run is quiet, in the list of runs and in the tree, so that its state says two times of day;
// - the installation is in a zone other than UTC, whose offset is not a whole hour.
//
// One flow changes the tree further: the agent of ten generations waits for the person and has 39
// agents under it, with sums of its subtree of more figures than those of the log. Another gives that
// agent and the run the widest figures that a card is made to hold, on every line at once.
//
// The flows hold what only a browser measures: that the lines of every card stay inside its box,
// which hides what leaves it, at the widest and the narrowest page, closed, open and folded, and that
// no card cuts a word of where its agent runs there; that the line of what a card and its subtree
// add up to keeps its number, its cost and its state whole down to the least width of a card, and
// cuts its words with the mark; that no figure of any line of a card is cut at that width, where the
// words beside it are; and that the list of runs and the run card say their times in the
// zone of the installation, which the page takes from the answer of the installation and passes from
// `Runs.vue` and `Run.vue` down. Each waits for a state of the page within the bound of the kit, never for a span of time.
// A flow that the engine cannot run is a failure, never a test passed over.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import type { FindingView, FindingViewPage, NodeViewPage, RunTreeOne, RunView, RunViewPage } from "../../../src/api/generated.ts";
import { CARD_WIDTH, CARD_WIDTH_LEAST } from "../../../src/tabs/graph/layout/sizes.ts";
import { type Browser, engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";
import { type Change, fronted } from "./front.ts";
import { laidOut } from "./laid.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log and its run. */
const LOG = "ep-7";
const RUN = "01b8fbd1-2d00-77cb-84a1-33c2d0f653fc";

/** The agent of the most generations, which the front gives a parent that is not in the answer. */
const DEEP = "finish";
/** The siblings that the front moves under it. */
const UNDER = ["thumbnail", "voice", "reshoot"];
/** A role longer than the first line of a card. */
const LONG_ROLE = "goes over every frame of the episode a second time before the cut is final";
/** Where every session runs, by names longer than the log's, each of a length that a person gives. */
const HARNESS = "claude-code";
const MODEL = "claude-sonnet-5-5";
const ACCOUNT = "second-account";
const NODE = "build-server-12";

/** An agent that the answer does not hold. */
const ABSENT = "01b8fbd1-2d00-7000-8000-00000000a8e7";

/** The zone of the installation, 5 hours and 45 minutes ahead of UTC all year, and the quiet run's
 * times in UTC and in it. */
const ZONE = "Asia/Kathmandu";
const QUIET_SINCE = "2030-01-07T22:10:00.000Z";
const CLOSES_AT = "2030-01-07T22:40:00.000Z";
const QUIET_WORDS = "quiet since 03:55, closes 04:25";

/** The last checkpoint of the log. */
function last(): number {
  const views = JSON.parse(readFileSync(join(fileURLToPath(new URL("../../../..", import.meta.url)), "crates", "hive-testkit", "logs", LOG, "views.json"), "utf8")) as {
    checkpoints: { after: number }[];
  };
  return views.checkpoints.at(-1)!.after;
}

/** The run of the log, quiet. */
function quiet(view: RunView): RunView {
  return view.run.id === RUN ? { ...view, quiet_since: QUIET_SINCE, closes_at: CLOSES_AT } : view;
}

/** The tree with `DEEP` under a parent that it does not hold and of a long role, the agents of `UNDER` under `DEEP`
 * right after it, in the order of the API, every session placed under the longer names, and the run quiet. */
function shaped(tree: RunTreeOne): RunTreeOne {
  const agents = tree.item.agents;
  const deep = agents.find((view) => view.agent.name === DEEP);
  if (deep === undefined) throw new Error(`${LOG} holds no agent ${DEEP}`);
  const under = agents.filter((view) => UNDER.includes(view.agent.name)).map((view) => ({ ...view, agent: { ...view.agent, parent: deep.agent.id } }));
  if (under.length !== UNDER.length) throw new Error(`${LOG} holds no agents ${UNDER.join(", ")}`);
  const rest = agents.filter((view) => !UNDER.includes(view.agent.name)).map((view) => (view === deep ? { ...view, agent: { ...view.agent, parent: ABSENT, role: { kind: "role" as const, role: LONG_ROLE } } } : view));
  const at = rest.findIndex((view) => view.agent.id === deep.agent.id);
  const coldAt = new Date(Date.parse(tree.at) + 3_600_000).toISOString();
  const sessions = tree.item.sessions.map((view) => ({
    ...view,
    session: { ...view.session, placement: { ...view.session.placement, harness: HARNESS, model: MODEL, account: { kind: "listed" as const, account: ACCOUNT } } },
    ...(view.session.id === deep.current ? { cache: { warm: true, lifetime: 3_600_000, cold_at: coldAt, cold_start: { money: 4_100_000, unpriced: 0 } } } : {}),
  }));
  return { ...tree, item: { ...tree.item, run: quiet(tree.item.run), agents: [...rest.slice(0, at + 1), ...under, ...rest.slice(at + 1)], sessions } };
}

/** What the subtree of `DEEP` adds up to in a flow: its cost, its requests of unknown cost, and how
 * many of its `LED` agents wait for the person, `DEEP` the first of them. */
interface Sums {
  money: number;
  unpriced: number;
  waits: number;
  /** The line as the card shows it, and its title. */
  line: string[];
  title: string;
}
const LED = 40;
const SUMS: readonly Sums[] = [
  { money: 54_490_000, unpriced: 3, waits: 1, line: ["40", "agents in all", "$54.49+", "1 needs you"], title: "40 agents in all, at least $54.49, 3 requests unpriced, 1 needs you" },
  { money: 1_234_560_000, unpriced: 120, waits: 12, line: ["40", "agents in all", "$1234.56+", "12 need you"], title: "40 agents in all, at least $1234.56, 120 requests unpriced, 12 need you" },
  { money: 228_990_000, unpriced: 0, waits: 12, line: ["40", "agents in all", "$228.99", "12 need you"], title: "40 agents in all, $228.99, 12 need you" },
];

/** The tree of `shaped` where `DEEP` and the agents under it are `LED`, copies of the first of them
 * with a session each, and add up to `sums`, the whole of it the cost of `DEEP`. */
function led(answer: RunTreeOne, sums: Sums): RunTreeOne {
  const tree = shaped(answer);
  const { agents, sessions } = tree.item;
  const at = agents.findIndex((view) => view.agent.name === DEEP);
  const deep = agents[at]!;
  const first = agents[at + 1]!;
  const session = sessions.find((view) => view.session.id === deep.current)!;
  const under = Array.from({ length: LED - 1 }, (_, index) => {
    const id = (kind: string): string => `01b8fbd1-2d00-7000-${kind}-${String(index).padStart(12, "0")}`;
    const waiting = index + 1 < sums.waits;
    return {
      view: { ...first, agent: { ...first.agent, id: id("8001"), name: `worker-${index}`, end: null }, current: id("8002"), cost: { money: 0, unpriced: 0 } },
      session: { ...session, session: { ...session.session, id: id("8002"), agent: id("8001"), end: null }, state: waiting ? ("waiting" as const) : ("running" as const), idle_for: null },
    };
  });
  const lead = { ...deep, agent: { ...deep.agent, end: null }, cost: { money: sums.money, unpriced: sums.unpriced } };
  return {
    ...tree,
    item: {
      ...tree.item,
      agents: [...agents.slice(0, at), lead, ...under.map((one) => one.view), ...agents.slice(at + 1 + UNDER.length)],
      sessions: [
        ...sessions.map((view) => (view === session ? { ...view, session: { ...view.session, end: null }, state: "waiting" as const, idle_for: null } : view)),
        ...under.map((one) => one.session),
      ],
    },
  };
}

/** The widest figures of a card, each beside the words that its line says them with. */
const HOURS = (h: number, m: number): number => (h * 60 + m) * 60_000;
const WIDEST_AGENT = [
  "g1000", "warm 23h59m", "ctx 100%",
  "g1000 of 120, 119 rotations",
  "WAITING 123h45m", "tasks 120/240",
  "1234h56m", "model 1234h56m",
  "tools 1234h56m", "waiting 1234h56m",
  "12345 req", "$1234.56 +120 unpriced", "120 findings",
];
const WIDEST_RUN = [
  "needs you (120)", "schedule",
  "1234h56m", "12345h56m of agent time",
  "123456 req", "1240 agents", "tasks 1200/2400",
  "$12345.67 +1200 unpriced", "120 findings",
];

/** A name of an agent so short that its first line, beside a long role, holds little but its number,
 * and one too long to stand whole there. */
const SHORT = "qa";
const LONG = "cut-renders";

/** The tree of `shaped` where `DEEP`, by the name `SHORT`, and the run say `WIDEST_AGENT` and
 * `WIDEST_RUN`, and the first agent under it has the name `LONG`, each beside a long role. */
function widest(answer: RunTreeOne): RunTreeOne {
  const tree = shaped(answer);
  const deep = tree.item.agents.find((view) => view.agent.name === DEEP)!;
  const long = HOURS(1234, 56);
  const ago = (ms: number): string => new Date(Date.parse(tree.at) - ms).toISOString();
  // The agent has ten sessions, and 110 more between them and its last.
  const rotated = tree.item.sessions.find((view) => view.session.agent === deep.agent.id && view.session.rotation != null && view.session.id !== deep.current)!;
  const more = Array.from({ length: 110 }, (_, index) => ({
    ...rotated, session: { ...rotated.session, id: `01b8fbd1-2d00-7000-8005-${String(index).padStart(12, "0")}`, generation: 800 + index },
  }));
  return {
    ...tree,
    item: {
      ...tree.item,
      run: {
        ...tree.item.run, needs_you: 120, quiet_since: null, closes_at: null, duration: long, agent_time: HOURS(12345, 56), requests: 123_456, agents: 1240,
        tasks: { done: 1200, of: 2400 }, cost: { money: 12_345_670_000, unpriced: 1200 }, run: { ...tree.item.run.run, trigger: "schedule", end: null },
      },
      agents: tree.item.agents.map((view) => view === deep
        ? { ...view, agent: { ...view.agent, name: SHORT, end: null }, generations: 1000, requests: 12_345, tasks: { done: 120, of: 240 }, cost: { money: 1_234_560_000, unpriced: 120 }, time: { total: long, model: long, tools: long, waiting: long } }
        : view.agent.name === UNDER[0] ? { ...view, agent: { ...view.agent, name: LONG, role: { kind: "role" as const, role: LONG_ROLE } } } : view),
      sessions: [...tree.item.sessions, ...more].map((view) => view.session.id === deep.current
        ? {
            ...view, session: { ...view.session, generation: 1000, end: null }, state: "waiting" as const, idle_for: null, since: ago(HOURS(123, 45)),
            context: { share: 1_000_000, tokens: 200_000, window: 200_000 },
            cache: { ...view.cache!, warm: true, cold_at: new Date(Date.parse(tree.at) + HOURS(23, 59)).toISOString() },
          }
        : view),
    },
  };
}

/** The findings of the mock with 120 on the card of `DEEP` and 120 on that of the run. */
function found(page: FindingViewPage, deep: string): FindingViewPage {
  const finding = (index: number, agent: string | null): FindingView => ({
    event: `01b8fbd1-2d00-7000-8003-${String(index).padStart(12, "0")}`, at: page.at, run: RUN, project: "01b8fbd1-2d00-7000-8004-000000000000", detector: "cost.retries", about: "cost",
    agent, session: null, subject: null, numbers: [], rests_on: 0, statement: `finding ${index}`, shown: true,
  });
  return { ...page, next: null, items: Array.from({ length: 240 }, (_, index) => finding(index, index < 120 ? deep : null)) };
}

/** The change of the answers, with the tree that `tree` makes. */
const changing = (tree: (answer: RunTreeOne) => RunTreeOne, findings: ((page: FindingViewPage) => FindingViewPage) | null): Change => (path) => {
  if (path === "/v1/findings" && findings !== null) return (answer) => findings(answer as FindingViewPage);
  if (path === `/v1/runs/${RUN}/tree`) return (answer) => tree(answer as RunTreeOne);
  if (path === "/v1/runs") return (answer) => ({ ...(answer as RunViewPage), items: (answer as RunViewPage).items.map(quiet) });
  if (path === "/v1/nodes") return (answer) => ({ ...(answer as NodeViewPage), items: (answer as NodeViewPage).items.map((view) => ({ ...view, name: NODE })) });
  if (path === "/v1/installation") return (answer) => ({ ...(answer as object), zone: ZONE });
  return null;
};

/** The mock at the last checkpoint behind the front, and a browser of the engine, both ended when
 * `body` ends or fails. At the end, no request of any tab went to another origin, none reached the
 * network past the loopback, no script of the page failed, and the page broke no rule of its
 * policy. */
async function within(body: (server: Server, tab: Tab) => Promise<void>, tree: (answer: RunTreeOne) => RunTreeOne = shaped, findings: ((page: FindingViewPage) => FindingViewPage) | null = null): Promise<void> {
  const running = await mock(LOG, fronted(changing(tree, findings)));
  try {
    await running.release!(last());
    const browser: Browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await body(running, tab);
      assert.deepEqual(tab.refused(), [], "the page asked another origin");
      assert.deepEqual(tab.errors(), [], "a script of the page failed");
      assert.deepEqual(tab.violations(), [], "the page broke its policy");
      assert.deepEqual(browser.leaks(), [], "a request reached the network past the loopback");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

/** Every element of a card of the canvas that leaves the box of the card, inside its border, as the
 * card, the element, and how far it leaves the box on each side that it leaves, in pixels of the
 * page at a zoom of 1; and every text of a card that its button to fold lies over, which stands in
 * a corner of the box. The box hides what leaves it, so only a measure finds it. */
const LEAVING = `(() => {
  const leaving = [];
  for (const card of document.querySelectorAll(".canvas .card")) {
    const box = card.getBoundingClientRect();
    const scale = box.width / card.offsetWidth;
    const inner = {
      left: box.left + card.clientLeft * scale,
      top: box.top + card.clientTop * scale,
      right: box.left + (card.clientLeft + card.clientWidth) * scale,
      bottom: box.top + (card.clientTop + card.clientHeight) * scale,
    };
    for (const element of card.querySelectorAll("*")) {
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) continue;
      const out = {
        left: (inner.left - rect.left) / scale,
        top: (inner.top - rect.top) / scale,
        right: (rect.right - inner.right) / scale,
        bottom: (rect.bottom - inner.bottom) / scale,
      };
      const sides = Object.entries(out).filter(([, by]) => by > 0.5).map(([side, by]) => side + " " + by.toFixed(1));
      if (sides.length > 0) leaving.push(card.dataset.card + " " + element.tagName.toLowerCase() + "." + (element.getAttribute("class") ?? "") + " '" + (element.textContent ?? "").trim().slice(0, 40) + "' " + sides.join(", "));
    }
    const fold = card.querySelector(":scope > .fold");
    if (fold === null) continue;
    const button = fold.getBoundingClientRect();
    const texts = document.createTreeWalker(card, NodeFilter.SHOW_TEXT);
    for (let text = texts.nextNode(); text !== null; text = texts.nextNode()) {
      if (fold.contains(text) || text.textContent.trim() === "") continue;
      // What an element that hides its overflow cuts of a text is not shown, so the text is
      // clipped to each such element around it.
      let clip = { left: -Infinity, top: -Infinity, right: Infinity, bottom: Infinity };
      for (let around = text.parentElement; around !== null && around !== card; around = around.parentElement) {
        if (getComputedStyle(around).overflowX === "visible") continue;
        const edge = around.getBoundingClientRect();
        clip = { left: Math.max(clip.left, edge.left), top: Math.max(clip.top, edge.top), right: Math.min(clip.right, edge.right), bottom: Math.min(clip.bottom, edge.bottom) };
      }
      const range = document.createRange();
      range.selectNodeContents(text);
      for (const whole of range.getClientRects()) {
        const rect = { left: Math.max(whole.left, clip.left), top: Math.max(whole.top, clip.top), right: Math.min(whole.right, clip.right), bottom: Math.min(whole.bottom, clip.bottom) };
        if (rect.right > button.left + 0.5 && rect.left < button.right - 0.5 && rect.bottom > button.top + 0.5 && rect.top < button.bottom - 0.5) {
          leaving.push(card.dataset.card + " '" + text.textContent.trim().slice(0, 40) + "' under the button " + fold.textContent.trim());
        }
      }
    }
  }
  return leaving;
})()`;

/** Every word of a line of a card of the canvas that is cut for room, as the card, the word, and how
 * many pixels of it are cut, at a zoom of 1. The first line and the note, whose words have no length
 * that a card holds, are no such line. */
const CUT = `(() => {
  const cut = [];
  for (const word of document.querySelectorAll(".canvas .card .agent .line .word")) {
    const card = word.closest(".card");
    const scale = card.getBoundingClientRect().width / card.offsetWidth;
    const range = document.createRange();
    range.selectNodeContents(word);
    const by = (range.getBoundingClientRect().width - word.getBoundingClientRect().width) / scale;
    if (by > 0.1) cut.push(card.dataset.card + " '" + word.textContent + "' by " + by.toFixed(1));
  }
  return cut;
})()`;

/** The line of what the card `id` and its subtree add up to, as the page shows it: the width of the
 * card, the title of the line, each of its texts that is shown, and for each how many pixels of it
 * are cut, at a zoom of 1, whether the cut has its mark, and whether it runs into the text after it. */
interface Line {
  width: number;
  title: string;
  texts: string[];
  cut: number[];
  marked: boolean[];
  over: boolean[];
}
const lineOf = (id: string): string => `(() => {
  const card = document.querySelector('.canvas .card[data-card="${id}"]');
  const scale = card.getBoundingClientRect().width / card.offsetWidth;
  const line = card.querySelector(".in-all");
  const shown = [...line.querySelectorAll("*")].filter((one) => one.children.length === 0 && one.className !== "unseen");
  const boxes = shown.map((one) => one.getBoundingClientRect());
  const texts = shown.map((one) => { const range = document.createRange(); range.selectNodeContents(one); return range.getBoundingClientRect(); });
  return {
    width: card.offsetWidth,
    title: line.title,
    texts: shown.map((one) => one.textContent.trim()),
    cut: shown.map((one, at) => Math.max(0, texts[at].width - boxes[at].width) / scale),
    marked: shown.map((one) => getComputedStyle(one).textOverflow === "ellipsis"),
    over: shown.map((one, at) => at + 1 < shown.length && boxes[at].right > boxes[at + 1].left + 0.5),
  };
})()`;

/** The id of an agent of the run by its name, from the mock's own answer. */
async function agentId(running: Server, name: string): Promise<string> {
  const tree = (await running.ask(`/v1/runs/${RUN}/tree`)) as RunTreeOne;
  const view = tree.item.agents.find((one) => one.agent.name === name);
  if (view === undefined) throw new Error(`${LOG} holds no agent ${name}`);
  return view.agent.id;
}

test("the lines of the run card, and of an agent card with a note, a strip and children, stay inside their boxes and clear of the button to fold, with no word of where an agent runs cut, closed, open and folded, at 1440 and at 320 pixels", async () => {
  await within(async (running, tab) => {
    const deep = await agentId(running, DEEP);
    const card = `.canvas .card[data-card="${deep}"]`;
    const leaving: string[] = [];
    const cut: string[] = [];
    for (const width of [1440, 320]) {
      for (const open of [null, deep, RUN]) {
        await tab.size(width, 900);
        await tab.goto(opening(`graph/${RUN}${open === null ? "" : `/${open}`}`, await running.code()));
        // The card holds every line that a card can, and the run card its quiet state.
        for (const line of [".note", ".strip", ".in-all"]) await tab.wait(`${card} ${line}`);
        await tab.wait(".canvas .card .run");
        if (open !== null) await tab.wait(`.canvas .card[data-card="${open}"].open`);
        await laidOut(tab);
        assert.deepEqual(await tab.texts(".canvas .card .run .state"), [QUIET_WORDS]);
        assert.deepEqual(await tab.texts(`${card} .note`), ["started by an agent that is not in this answer"]);
        assert.match((await tab.texts(`${card} .in-all`))[0] ?? "", /^4 agents in all/);
        await tab.wait(`${card} > .fold`);
        assert.deepEqual((await tab.texts(`${card} .line .word`)), [HARNESS, MODEL, ACCOUNT, NODE, "own session"]);
        for (const one of await tab.run<string[]>(CUT)) cut.push(`at ${width} pixels, ${open === null ? "closed" : `${open} open`}: ${one}`);
        for (const one of await tab.run<string[]>(LEAVING)) leaving.push(`at ${width} pixels, ${open === null ? "closed" : `${open} open`}: ${one}`);
      }
      // Folded, the card says Unfold on its button, which takes the same room.
      await tab.click(`${card} > .fold`);
      await tab.wait(`${card}[aria-expanded="false"]`);
      assert.deepEqual(await tab.texts(`${card} > .fold`), ["Unfold"]);
      for (const one of await tab.run<string[]>(LEAVING)) leaving.push(`at ${width} pixels, ${deep} folded: ${one}`);
    }
    assert.deepEqual(leaving, [], "a line leaves the box of its card");
    assert.deepEqual(cut, [], "a card cuts a word of where its agent runs");
  });
});

test("the line of what a card and its subtree add up to keeps its number, its cost and its state whole at every width of a card, and cuts its words with the mark", async () => {
  const leaving: string[] = [];
  const wrong: string[] = [];
  for (const sums of SUMS) {
    await within(
      async (running, tab) => {
        const deep = await agentId(running, DEEP);
        const card = `.canvas .card[data-card="${deep}"]`;
        const widths: number[] = [];
        // The page of 1440 pixels gives a card its width, and that of 288 the least width.
        for (const width of [1440, 320, 288]) {
          for (const open of [false, true]) {
            const where = `${sums.title} at ${width} pixels, ${open ? "open" : "closed"}`;
            await tab.size(width, 900);
            await tab.goto(opening(`graph/${RUN}${open ? `/${deep}` : ""}`, await running.code()));
            await tab.wait(`${card} .in-all`);
            if (open) await tab.wait(`${card}.open`);
            await laidOut(tab);
            for (const one of await tab.run<string[]>(LEAVING)) if (one.startsWith(deep)) leaving.push(`${where}: ${one}`);
            const line = await tab.run<Line>(lineOf(deep));
            widths.push(line.width);
            // The card's own cost has the same requests of unknown cost, and its words give way first.
            const figures = await tab.run<Figures>(figuresOf(deep));
            for (const one of figures.wrong) wrong.push(`${where}: ${one}`);
            if (figures.cut.includes("req")) wrong.push(`${where}: 'req' is cut`);
            if (line.title !== sums.title) wrong.push(`${where}: the title ${line.title}`);
            if (line.texts.join("|") !== sums.line.join("|")) wrong.push(`${where}: the line ${line.texts.join("|")}`);
            line.texts.forEach((text, at) => {
              if (line.over[at]) wrong.push(`${where}: '${text}' runs into the next`);
              if (line.cut[at]! > 0.1 && !(text === "agents in all" && line.marked[at])) wrong.push(`${where}: '${text}' is cut by ${line.cut[at]!.toFixed(1)}`);
            });
          }
        }
        assert.equal(widths[0], CARD_WIDTH);
        assert.equal(widths.at(-1), CARD_WIDTH_LEAST, "the narrowest page has cards of the least width");
      },
      (answer) => led(answer, sums),
    );
  }
  assert.deepEqual(leaving, [], "a line leaves the box of its card");
  assert.deepEqual(wrong, [], "the line says and shows what it adds up to");
});

/** What each line of the card `id` says, but the words of where its agent runs and of its first line,
 * and what is wrong with it: every figure that is cut, everything that runs into what stands after it,
 * and every word that is cut without the mark or whose title does not keep the whole. With them, the
 * words that are cut. */
interface Figures {
  said: string[];
  wrong: string[];
  cut: string[];
}
const figuresOf = (id: string): string => `(() => {
  const card = document.querySelector('.canvas .card[data-card="${id}"]');
  const scale = card.getBoundingClientRect().width / card.offsetWidth;
  const said = [];
  const wrong = [];
  const cut = [];
  for (const line of card.querySelectorAll("p")) {
    for (const one of line.children) if (!one.matches(".word, .opener, .bar") && !line.matches(".in-all, .note")) said.push(one.textContent.trim());
    const shown = [...line.querySelectorAll("*")].filter((one) => one.children.length === 0 && one.className !== "unseen" && !one.matches(".segment:not(:last-child)"));
    shown.forEach((one, at) => {
      const text = one.textContent.trim();
      const box = one.getBoundingClientRect();
      const next = shown[at + 1]?.getBoundingClientRect();
      if (next !== undefined && box.right > next.left + 0.5) wrong.push("'" + text + "' runs into the next");
      const range = document.createRange();
      range.selectNodeContents(one);
      const by = text === "" ? 0 : (range.getBoundingClientRect().width - box.width) / scale;
      if (by <= 0.1) return;
      // The words of a placement may hold a digit, as a model does, and are words.
      if (/[0-9]/.test(text) && !one.matches(".word")) wrong.push("'" + text + "' is cut by " + by.toFixed(1));
      if (getComputedStyle(one).textOverflow !== "ellipsis") wrong.push("'" + text + "' is cut without the mark");
      const titled = one.closest("[title]");
      if (titled === null || (!titled.matches(".in-all") && titled.title !== titled.textContent.trim())) wrong.push("'" + text + "' has no title that keeps the whole");
      cut.push(text);
    });
  }
  return { said, wrong, cut };
})()`;

/** The title of every card of an agent that cuts the number of the agent, or has no room for the mark
 * after it, which the mark of a font takes a whole em for at the most. */
const NUMBERS = `(() => [...document.querySelectorAll(".canvas .card .agent .opener")].filter((opener) => {
  const scale = opener.getBoundingClientRect().width / opener.offsetWidth;
  const style = getComputedStyle(opener);
  const range = document.createRange();
  range.setStart(opener.firstChild, 0);
  range.setEnd(opener.firstChild, opener.textContent.indexOf(" "));
  const whole = opener.scrollWidth <= opener.clientWidth;
  const room = opener.getBoundingClientRect().right / scale - parseFloat(style.paddingRight) - parseFloat(style.borderRightWidth) - (whole ? 0 : parseFloat(style.fontSize));
  return range.getBoundingClientRect().right / scale > room + 0.5;
}).map((opener) => opener.title))()`;

test("no figure of a card is cut or leaves its box at the widest figures and the least width, where the words beside them give way with the mark and keep their whole in the title", async () => {
  let deep = "";
  await within(
    async (running, tab) => {
      deep = await agentId(running, DEEP);
      const leaving: string[] = [];
      const wrong: string[] = [];
      const cut = new Set<string>();
      for (const width of [1440, 320, 288]) {
        for (const open of [null, deep, RUN]) {
          const where = `at ${width} pixels, ${open === null ? "closed" : `${open} open`}`;
          await tab.size(width, 900);
          await tab.goto(opening(`graph/${RUN}${open === null ? "" : `/${open}`}`, await running.code()));
          for (const id of [deep, RUN]) await tab.wait(`.canvas .card[data-card="${id}"] .findings`);
          if (open !== null) await tab.wait(`.canvas .card[data-card="${open}"].open`);
          await laidOut(tab);
          for (const [id, said] of [[deep, WIDEST_AGENT], [RUN, WIDEST_RUN]] as const) {
            const figures = await tab.run<Figures>(figuresOf(id));
            assert.deepEqual(figures.said, said, where);
            for (const one of figures.wrong) wrong.push(`${where}: ${id} ${one}`);
            for (const one of figures.cut) if (id === deep && width === 288) cut.add(one);
          }
          assert.equal((await tab.texts(".canvas .card .agent .opener")).some((one) => one.endsWith(LONG)), true, "the agent of the long name is drawn");
          for (const one of await tab.run<string[]>(NUMBERS)) wrong.push(`${where}: the number of '${one}' is cut`);
          for (const one of await tab.run<string[]>(LEAVING)) if (one.startsWith(deep) || one.startsWith(RUN)) leaving.push(`${where}: ${one}`);
        }
      }
      assert.deepEqual(leaving, [], "a line leaves the box of its card");
      assert.deepEqual(wrong, [], "a figure stands whole, and a word cut for it has the mark and its title");
      for (const word of ["unpriced", "findings", "tasks", "waiting", "own session"]) assert.ok(cut.has(word), `the least width cuts '${word}', so its line is too wide there`);
    },
    widest,
    (page) => found(page, deep),
  );
});

test("the list of runs and the run card say the times of a quiet run in the zone of the installation", async () => {
  await within(async (running, tab) => {
    await tab.size(1440, 900);
    await tab.goto(opening("graph", await running.code()));
    await tab.wait(`.picker li[data-id="${RUN}"] .state`);
    assert.deepEqual(await tab.texts(`.picker li[data-id="${RUN}"] .state`), [QUIET_WORDS]);
    await tab.goto(opening(`graph/${RUN}`, await running.code()));
    await tab.wait(".canvas .card .run .state");
    assert.deepEqual(await tab.texts(".canvas .card .run .state"), [QUIET_WORDS]);
  });
});
