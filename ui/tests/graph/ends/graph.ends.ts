// The browser flows of the execution graph, run by `just ui-ends <engine>` against the mock
// (`../../kit/ends/servers.ts`), on `ep-7`, the run of twelve hours with its worker of ten
// generations, and `forty`, the run of forty cards. A flow that the engine cannot run is a failure,
// never a test passed over.
//
// Each flow compares the page with the oracle (`./oracle.ts`), which asks the API itself, and waits
// for a state of the page within the bound of the kit, never for a span of time. The mock holds the
// time of the checkpoint, so the page and the oracle make every figure at the same time.
//
// The flows hold what only a browser does, which the tests of the parts cannot reach: the styled
// layout at a width, with nothing that goes sideways; the scroll that keeps the card under the eye
// where it stood, which the canvas sets in a watch after the render; the keys of the tree on the
// elements that hold them; the address in the history; contrast in both schemes; and the tree of
// roles and names.
//
// With `HIVE_PICTURES=<folder outside the checkout>`, the first flow writes a picture of each
// checkpoint, with the card of the agent of the most generations open, in the light and the dark
// scheme, into the folder of its engine there, for the person. It writes none where the variable is
// not set, and refuses a folder inside the checkout: no picture enters the repository.

import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { isAbsolute, join, relative } from "node:path";
import { test, type TestContext } from "node:test";
import { fileURLToPath } from "node:url";

import { type Browser, engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening, type Server, server } from "../../kit/ends/servers.ts";
import { differing, timed } from "../record.ts";
import { laidOut } from "./laid.ts";
import { type Bar, BARS, type Expected, finds, graph, heard, type Heard, outside, READER, runs, timeline } from "./oracle.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The root of the checkout. */
const ROOT = fileURLToPath(new URL("../../../..", import.meta.url));

/** The sample runs: their golden log and the id of their run. */
const EP7 = { log: "ep-7", run: "01b8fbd1-2d00-77cb-84a1-33c2d0f653fc" };
const FORTY = { log: "forty", run: "01b905e6-f680-751e-a78c-d0d1c4aaa9a0" };
const SAMPLES = [EP7, FORTY];

/** The golden log with a tree of projects: `clients` and `internal`, each with a project below it
 * that holds one run. */
const TREE = "project-moved";

/** The button of the project filter of the shell, and the box of a project in its list. */
const FILTER = ".head .filter > button.named";
const box = (project: string): string => `#filter-list label[data-id="${project}"] input`;

/** The checkpoints of a log that hold its run. */
function checkpoints(log: string): number[] {
  return timed(log).filter((one) => one.runs > 0).map((one) => one.after);
}

/** The folder of the pictures of this engine, outside the checkout, or `null`. */
const PICTURES = picturesFolder(process.env.HIVE_PICTURES);

function picturesFolder(value: string | undefined): string | null {
  if (value === undefined || value === "") return null;
  const inside = relative(ROOT, value);
  if (!isAbsolute(value) || inside === "" || (!inside.startsWith("..") && !isAbsolute(inside))) {
    throw new Error("HIVE_PICTURES names a folder in full outside the checkout: a picture never enters the repository");
  }
  return join(value, ENGINE);
}

/** Writes a picture of the page in each scheme, where pictures are asked for. */
async function pictures(tab: Tab, name: string): Promise<void> {
  if (PICTURES === null) return;
  mkdirSync(PICTURES, { recursive: true });
  for (const scheme of ["light", "dark"] as const) {
    await tab.scheme(scheme);
    await tab.picture(join(PICTURES, `graph-${name}-${scheme}.png`));
  }
  await tab.scheme("light");
}

/** A server on `log` and a browser of the engine, both ended when `body` ends or fails. At the
 * end, no request of any tab went to another origin, none reached the network past the loopback,
 * no script of the page failed, and the page broke no rule of its policy. */
async function within(log: string, body: (server: Server, browser: Browser, tabs: Tab[]) => Promise<void>): Promise<void> {
  const running = await server(log);
  try {
    const browser = await launch(ENGINE);
    const tabs: Tab[] = [];
    try {
      await body(running, browser, tabs);
      for (const tab of tabs) {
        assert.deepEqual(tab.refused(), [], "the page asked another origin");
        assert.deepEqual(tab.errors(), [], "a script of the page failed");
        assert.deepEqual(tab.violations(), [], "the page broke its policy");
      }
      assert.deepEqual(browser.leaks(), [], "a request reached the network past the loopback");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

/** A new tab of the browser on the server's origin, of `width` pixels, kept for the checks at the
 * end. */
async function tabOf(running: Server, browser: Browser, tabs: Tab[], width = 1440): Promise<Tab> {
  const tab = await browser.tab(running.origin);
  tabs.push(tab);
  await tab.size(width, 900);
  return tab;
}

/** Releases the log of the mock to a checkpoint. */
async function release(running: Server, after: number): Promise<void> {
  if (running.release === undefined) throw new Error("this flow steps through a log, which only the mock does");
  await running.release(after);
}

/** The address of a run in the graph, or of a card of it. */
function address(run: string, card: string | null = null): string {
  return `/ui/graph/${run}${card === null ? "" : `/${card}`}`;
}

/** Opens the graph at a run, or at a card of it, with a new code, as `hive open` does. */
async function open(running: Server, tab: Tab, run: string, card: string | null = null): Promise<void> {
  await tab.goto(opening(`graph/${run}${card === null ? "" : `/${card}`}`, await running.code()));
}

/** Waits until the page draws what the oracle gives, laid out at the width of its canvas, and a reader
 * hears each card as it says, and gives that. */
async function shows(tab: Tab, running: Server, run: string, folded: ReadonlySet<string> | null = null, open: string | null = null): Promise<Expected> {
  const expected = await graph(running, run, folded);
  await tab.until(expected.shown);
  await laidOut(tab);
  assert.deepEqual(await tab.run<Heard[]>(READER), heard(expected), "a reader hears each card by its level, its place and its name");
  const selected = await tab.run<string[]>(`[...document.querySelectorAll(".canvas [aria-selected=true]")].map((card) => card.dataset.card)`);
  assert.deepEqual(selected, open === null ? [] : [open], "the open card is the one selected");
  return expected;
}

/** Where each card stands on the screen, from the top of the canvas, and the scroll. */
interface Screen {
  top: number;
  height: number;
  cards: { id: string; at: number }[];
}

const SCREEN = `(() => {
  const canvas = document.querySelector(".canvas");
  const top = canvas.getBoundingClientRect().top;
  return { top: canvas.scrollTop, height: canvas.clientHeight,
    cards: [...canvas.querySelectorAll(".card")].map((card) => ({ id: card.dataset.card, at: card.getBoundingClientRect().top - top })) };
})()`;

/** The first card whose top stands within the canvas, as the canvas takes its anchor where no card
 * is open. */
function firstInView(screen: Screen): string {
  const card = screen.cards.find((one) => one.at >= 0 && one.at < screen.height);
  assert.ok(card !== undefined, "a card stands in the canvas");
  return card.id;
}

function at(screen: Screen, id: string): number {
  const card = screen.cards.find((one) => one.id === id);
  assert.ok(card !== undefined, `the card ${id} is drawn`);
  return card.at;
}

/** The segments of every strip of the page: how many there are and how many are live, and each that
 * is not as wide as its share of the bar, less the gaps between the segments, or not as high as the
 * bar, or that is drawn outside it. A rule of another part of the page that matches a segment
 * changes its size, and the words of the card stay as they are. */
interface Strips {
  segments: number;
  live: number;
  off: string[];
}

const STRIPS = `(() => {
  const found = { segments: 0, live: 0, off: [] };
  for (const bar of document.querySelectorAll(".canvas .card .strip .bar")) {
    const box = bar.getBoundingClientRect();
    const segments = [...bar.querySelectorAll(".segment")];
    const share = (one) => Number(getComputedStyle(one).flexGrow);
    const whole = segments.reduce((sum, one) => sum + share(one), 0);
    const room = box.width - (segments.length - 1) * parseFloat(getComputedStyle(bar).columnGap);
    for (const one of segments) {
      const rect = one.getBoundingClientRect();
      const live = one.classList.contains("segment-live");
      found.segments += 1;
      if (live) found.live += 1;
      const width = (room * share(one)) / whole;
      if (Math.abs(rect.width - width) > 0.5 || Math.abs(rect.height - box.height) > 0.1 || Math.abs(rect.top - box.top) > 0.1) {
        found.off.push(bar.closest(".card").dataset.card + (live ? " live '" : " '") + one.title + "' is " + rect.width.toFixed(1) + " by " + rect.height.toFixed(1) + ", not " + width.toFixed(1) + " by " + box.height.toFixed(1));
      }
    }
  }
  return found;
})()`;

test("every card of the sample runs at every checkpoint says what the API gives, and each segment of a strip is as wide as its share and as high as its bar", async () => {
  for (const sample of SAMPLES) {
    let live = 0;
    await within(sample.log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      let opened = false;
      for (const after of checkpoints(sample.log)) {
        await release(running, after);
        if (opened) await tab.reload();
        else await open(running, tab, sample.run);
        opened = true;
        const expected = await shows(tab, running, sample.run);
        const strips = await tab.run<Strips>(STRIPS);
        assert.deepEqual(strips.off, [], `the strips of ${sample.log} after ${after}`);
        live += strips.live;
        if (PICTURES !== null && expected.most !== null) {
          await tab.click(`.canvas [data-card="${expected.most}"] .top .opener`);
          await tab.waitAddress(address(sample.run, expected.most));
          await pictures(tab, `${sample.log}-${after}`);
          await tab.goto(address(sample.run));
        }
      }
    });
    assert.ok(live > 0, `a strip of ${sample.log} holds a live segment at a checkpoint`);
  }
});

/** Types `text` into the element in focus, a key at a time, as a person does. */
async function type(tab: Tab, text: string): Promise<void> {
  for (const key of text) await tab.press(key === " " ? "Space" : key);
}

test("the run of twelve hours: find the worker that rotated nine times, open its timeline, read its cost", async () => {
  await within(EP7.log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(EP7.log).at(-1)!);
    const { item } = (await running.ask(`/v1/runs/${EP7.run}/tree`)) as { item: { run: { duration: number } } };
    assert.ok(item.run.duration >= 12 * 3_600_000, `ep-7 has run for ${item.run.duration} ms`);
    await open(running, tab, EP7.run);
    const expected = await shows(tab, running, EP7.run);
    // The worker of nine rotations, by the API: every card of the run with no fold, and the
    // sessions of each.
    const every = await graph(running, EP7.run, new Set());
    const timelines = await Promise.all(every.cards.slice(1).map((card) => timeline(running, EP7.run, card.id)));
    const nine = timelines.filter((one) => one.rotations === 9);
    assert.equal(nine.length, 1, "one worker of ep-7 rotated nine times");
    const worker = nine[0]!;

    // The person folds the tree above it, and finds it by its name and its last generation, as its
    // card says them. Find goes to it, unfolds the cards above it, and makes it the stop of the tree
    // for the Tab key, while the focus stays in the form.
    const parents = new Map(every.cards.map((card) => [card.id, card.parent]));
    const above = parents.get(worker.agent)!;
    assert.notEqual(above, EP7.run, "the worker stands under an agent");
    await tab.click(`.canvas [data-card="${above}"] > .fold`);
    await shows(tab, running, EP7.run, new Set([...expected.folded, above]));
    // A word that only the strip of its generations holds finds it as well, and is taken back.
    const byStrip = `${worker.name} rotations`;
    const stripFound = finds(every, byStrip);
    assert.deepEqual(stripFound.cards, [worker.agent], `"${byStrip}" finds the worker alone, by the words of its strip`);
    await tab.click(".find input");
    await type(tab, byStrip);
    await tab.waitFor((said) => document.querySelector(".find .said")?.textContent === said, stripFound.said);
    for (let left = byStrip.length; left > 0; left -= 1) await tab.press("Backspace");
    await tab.waitFor(() => document.querySelector<HTMLInputElement>(".find input")?.value === "", null);
    const text = `${worker.name} ${worker.bars.at(-1)!.generation}`;
    const found = finds(every, text);
    assert.deepEqual(found.cards, [worker.agent], `"${text}" finds the worker alone`);
    await tab.click(".find input");
    await type(tab, text);
    await tab.waitFor((said) => document.querySelector(".find .said")?.textContent === said, found.said);
    await tab.press("Enter");
    const folds = new Set(expected.folded);
    for (let up = parents.get(worker.agent) ?? null; up !== null; up = parents.get(up) ?? null) folds.delete(up);
    await shows(tab, running, EP7.run, folds);
    assert.deepEqual(await tab.run<string[]>(`[...document.querySelectorAll(".canvas .card.matched")].map((card) => card.dataset.card)`), found.cards, "the card that find matched is marked");
    let focus = await tab.focused();
    for (let i = 0; i < 10 && focus.role !== "treeitem"; i += 1) {
      await tab.press("Tab");
      focus = await tab.focused();
    }
    await focusOn(tab, worker.agent);

    // Enter opens its card, with the timeline of its sessions: a bar for each generation, each
    // after the first begun by a rotation, and the table that says the same with the figures.
    await tab.press("Enter");
    await tab.waitAddress(address(EP7.run, worker.agent));
    await shows(tab, running, EP7.run, folds, worker.agent);
    await tab.until(worker.shown);
    assert.deepEqual(await tab.texts(".inside-card h3"), [worker.name]);
    const bars = await tab.run<Bar[]>(BARS);
    assert.deepEqual(bars, worker.bars, "a bar for each generation");
    assert.equal(bars.filter((bar) => bar.rotated).length, 9, "nine bars begun by a rotation");

    // Its cost, on its card, is the API's.
    const words = await tab.texts(`.canvas [data-card="${worker.agent}"] p > :not([aria-hidden=true])`);
    assert.ok(words.includes(worker.cost), `the card of ${worker.name} says its cost ${worker.cost}: ${words.join(" | ")}`);
  });
});

test("a run released while the page is open adds and updates its cards and moves no card above the first change", async () => {
  await within(EP7.log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    const [first, ...rest] = checkpoints(EP7.log);
    await release(running, first!);
    await open(running, tab, EP7.run);
    // The folds of the first drawing stay: a subtree that ends while the page is open does not fold.
    const { folded } = await shows(tab, running, EP7.run);
    for (const after of rest) {
      const before = await tab.run<Screen>(SCREEN);
      const was = await graph(running, EP7.run, folded);
      await release(running, after);
      const now = await graph(running, EP7.run, folded);
      await tab.until(now.shown);
      const screen = await tab.run<Screen>(SCREEN);
      // The cards before the first that changed its place in the tree stand where they stood.
      let same = 0;
      while (same < was.cards.length && same < now.cards.length && was.cards[same]!.id === now.cards[same]!.id && was.cards[same]!.parent === now.cards[same]!.parent) same += 1;
      for (const card of was.cards.slice(0, same)) assert.equal(at(screen, card.id), at(before, card.id), `${card.id} moved at ${after}`);
    }
  });
});

test("the card under the eye stays where it stood across a zoom, a fold above it and a live update", async () => {
  await within(FORTY.log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    const steps = checkpoints(FORTY.log);
    await release(running, steps.at(-2)!);
    await open(running, tab, FORTY.run);
    const expected = await shows(tab, running, FORTY.run);
    // The canvas scrolled half way down: the card under the eye is the first whose top is in it.
    const top = await tab.run<number>(`(() => { const canvas = document.querySelector(".canvas"); canvas.scrollTop = Math.round((canvas.scrollHeight - canvas.clientHeight) / 2); return canvas.scrollTop; })()`);
    assert.ok(top > 0, "the canvas scrolls");
    let screen = await tab.run<Screen>(SCREEN);
    const anchor = firstInView(screen);
    const where = at(screen, anchor);

    // A zoom lays the drawing out again at another width, which moves the anchor in the drawing:
    // the scroll keeps it at its place on the screen.
    for (const [button, place] of [["Zoom in", 2], ["Zoom in", 2], ["Zoom out", 1]] as const) {
      const zoom = (await tab.texts(".zooms .zoom"))[0]!;
      await tab.click(`.zooms button:nth-of-type(${place})`);
      await tab.waitFor((was) => document.querySelector(".zooms .zoom")?.textContent !== was, zoom);
      screen = await tab.run<Screen>(SCREEN);
      assert.ok(Math.abs(at(screen, anchor) - where) <= 1, `${button} from ${zoom}: the card under the eye moved from ${where} to ${at(screen, anchor)} px`);
    }

    // Folding a card above the anchor, and not above it in the tree, takes its subtree away from
    // above the anchor: the anchor stays. The fold is clicked by a script, which scrolls nothing.
    const parents = new Map(expected.cards.map((card) => [card.id, card.parent]));
    const over = new Set<string>();
    for (let up = parents.get(anchor) ?? null; up !== null; up = parents.get(up) ?? null) over.add(up);
    const index = (id: string): number => screen.cards.findIndex((one) => one.id === id);
    const above = expected.cards.find((card) => card.expanded === true && card.parent !== null && !over.has(card.id) && index(card.id) < index(anchor));
    assert.ok(above !== undefined, "an open subtree stands above the card under the eye");
    const count = screen.cards.length;
    await tab.run(`(() => { document.querySelector('.canvas [data-card="${above.id}"] > .fold').click(); return null; })()`);
    await tab.waitFor((was) => document.querySelectorAll(".canvas .card").length !== was, count);
    screen = await tab.run<Screen>(SCREEN);
    assert.ok(Math.abs(at(screen, anchor) - where) <= 1, `a fold above the card under the eye moved it from ${where} to ${at(screen, anchor)} px`);

    // A live update keeps it too.
    const folds = new Set(expected.folded);
    folds.add(above.id);
    await release(running, steps.at(-1)!);
    await tab.until((await graph(running, FORTY.run, folds)).shown);
    assert.ok(Math.abs(at(await tab.run<Screen>(SCREEN), anchor) - where) <= 1, "a live update moved the card under the eye");
  });
});

/** What goes sideways on the page at the zoom drawn: every element that leaves its place, and
 * the canvas where it scrolls sideways or lets an element do so. */
async function sideways(tab: Tab): Promise<string[]> {
  const left = await tab.overflow(".canvas", ".canvas .card .top .opener");
  const read = await tab.run<{ x: string; canvas: number; page: number; outside: string[] }>(`(() => {
    const canvas = document.querySelector(".canvas");
    const box = canvas.getBoundingClientRect();
    return { x: getComputedStyle(canvas).overflowX, canvas: canvas.scrollWidth - canvas.clientWidth,
      page: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      outside: [...canvas.querySelectorAll(".card")].filter((card) => { const r = card.getBoundingClientRect(); return r.left < box.left - 0.5 || r.right > box.right + 0.5; }).map((card) => card.dataset.card) };
  })()`);
  return [
    ...left,
    ...(read.x === "hidden" ? [] : [`the canvas lets its overflow show sideways (${read.x})`]),
    ...(read.canvas > 0 ? [`the canvas scrolls ${read.canvas} px sideways`] : []),
    ...(read.page > 0 ? [`the page scrolls ${read.page} px sideways`] : []),
    ...read.outside.map((card) => `the card ${card} leaves the canvas`),
  ];
}

test("the sample runs fit at 1440 px at every zoom offered, and at 320 px, with nothing sideways", async () => {
  for (const sample of SAMPLES) {
    await within(sample.log, async (running, browser, tabs) => {
      await release(running, checkpoints(sample.log).at(-1)!);
      for (const width of [1440, 320]) {
        const tab = await tabOf(running, browser, tabs, width);
        await open(running, tab, sample.run);
        await shows(tab, running, sample.run);
        const out = ".zooms button:nth-of-type(1)";
        const into = ".zooms button:nth-of-type(2)";
        while ((await tab.attribute(out, "disabled")) === null) {
          const zoom = (await tab.texts(".zooms .zoom"))[0]!;
          await tab.click(out);
          await tab.waitFor((was) => document.querySelector(".zooms .zoom")?.textContent !== was, zoom);
        }
        const zooms: string[] = [];
        for (;;) {
          const zoom = (await tab.texts(".zooms .zoom"))[0]!;
          zooms.push(zoom);
          assert.deepEqual(await sideways(tab), [], `${sample.log} at ${width} px and ${zoom}`);
          if ((await tab.attribute(into, "disabled")) !== null) break;
          await tab.click(into);
          await tab.waitFor((was) => document.querySelector(".zooms .zoom")?.textContent !== was, zoom);
        }
        assert.deepEqual(zooms, width === 1440 ? ["50 %", "67 %", "80 %", "100 %", "125 %", "150 %"] : ["50 %", "67 %", "80 %", "100 %"], `the zooms offered at ${width} px`);
      }
    });
  }
});

/** Waits until the element in focus is the card `card`. */
async function focusOn(tab: Tab, card: string): Promise<void> {
  await tab.waitFor((id) => (document.activeElement as HTMLElement | null)?.dataset?.card === id, card);
}

test("the keys of the tree move the focus, fold, unfold, open and close a card, on the cards that hold them", async () => {
  await within(EP7.log, async (running, browser, tabs) => {
    await release(running, checkpoints(EP7.log).at(-1)!);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab, EP7.run);
    const expected = await shows(tab, running, EP7.run);
    const ids = expected.cards.map((card) => card.id);
    // The tree is one stop of the Tab key: its first card, with its ring drawn.
    let focus = await tab.focused();
    for (let i = 0; i < 40 && focus.role !== "treeitem"; i += 1) {
      await tab.press("Tab");
      focus = await tab.focused();
    }
    assert.equal(focus.role, "treeitem", "the Tab key reaches the tree");
    assert.ok(focus.ringed, "the card in focus has its ring drawn");
    await focusOn(tab, ids[0]!);
    await tab.press("ArrowDown");
    await focusOn(tab, ids[1]!);
    await tab.press("ArrowUp");
    await focusOn(tab, ids[0]!);
    await tab.press("End");
    await focusOn(tab, ids.at(-1)!);
    await tab.press("Home");
    await focusOn(tab, ids[0]!);
    const parent = expected.cards.find((card) => card.expanded === true && card.parent !== null);
    assert.ok(parent !== undefined, "ep-7 draws an agent with children");
    for (const id of ids.slice(1, ids.indexOf(parent.id) + 1)) {
      await tab.press("ArrowDown");
      await focusOn(tab, id);
    }
    // Left folds an open card, and Right unfolds it again.
    await tab.press("ArrowLeft");
    await shows(tab, running, EP7.run, new Set([...expected.folded, parent.id]));
    await focusOn(tab, parent.id);
    await tab.press("ArrowRight");
    await shows(tab, running, EP7.run, expected.folded);
    await focusOn(tab, parent.id);
    // Enter opens the card in focus, and Escape closes it.
    await tab.press("Enter");
    await tab.waitAddress(address(EP7.run, parent.id));
    await shows(tab, running, EP7.run, expected.folded, parent.id);
    await tab.press("Escape");
    await tab.waitAddress(address(EP7.run));
    await shows(tab, running, EP7.run, expected.folded);
  });
});

test("the address names the run and the open card, and stands through a reload and Back", async () => {
  await within(EP7.log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(EP7.log).at(-1)!);
    await tab.goto(opening("graph", await running.code()));
    await tab.until(await runs(running));
    await tab.click(`.picker li[data-id="${EP7.run}"] a`);
    await tab.waitAddress(address(EP7.run));
    const expected = await shows(tab, running, EP7.run);
    const card = expected.most!;
    await tab.click(`.canvas [data-card="${card}"] .top .opener`);
    await tab.waitAddress(address(EP7.run, card));
    await shows(tab, running, EP7.run, null, card);
    await tab.reload();
    assert.equal(await tab.address(), address(EP7.run, card));
    await shows(tab, running, EP7.run, null, card);
    await tab.back();
    await tab.waitAddress(address(EP7.run));
    await shows(tab, running, EP7.run);
    await tab.back();
    await tab.waitAddress("/ui/graph");
    await tab.until(await runs(running));
    // An address that opens a card goes straight to it.
    await open(running, tab, EP7.run, card);
    await tab.waitAddress(address(EP7.run, card));
    await shows(tab, running, EP7.run, null, card);
  });
});

test("an address that names no run says so over the list of runs, and no word of it is on the page", async () => {
  await within(EP7.log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(EP7.log).at(-1)!);
    await tab.goto(opening(`graph/${encodeURIComponent("Your session has ended")}/${encodeURIComponent("call 555 0100")}`, await running.code()));
    await tab.until(await runs(running));
    assert.deepEqual(await tab.texts("main .problem"), ["The address names no run. Pick one from the list."]);
    assert.doesNotMatch((await tab.texts("body")).join(" "), /session has ended|555/);
    await tab.click(`.picker li[data-id="${EP7.run}"] a`);
    await tab.waitAddress(address(EP7.run));
    await shows(tab, running, EP7.run);
    assert.deepEqual(await tab.texts("main .problem"), []);
  });
});

test("the list of runs shows the live and the ended runs that the API gives", async () => {
  for (const sample of SAMPLES) {
    await within(sample.log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      const [first, ...rest] = checkpoints(sample.log);
      await release(running, first!);
      await tab.goto(opening("graph", await running.code()));
      await tab.until(await runs(running));
      await release(running, rest.at(-1)!);
      await tab.until(await runs(running));
    });
  }
});

test("a change of projects narrows the list of runs, and a run outside them is not drawn but offered with every project", async () => {
  await within(TREE, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(TREE).at(-1)!);
    const projects = ((await running.ask("/v1/projects")) as { items: { project: { id: string; parent?: string | null } }[] }).items;
    const tops = projects.filter((view) => view.project.parent == null).map((view) => view.project.id);
    assert.equal(tops.length, 2, "the log holds two projects at the top");
    const [first, second] = tops as [string, string];
    await tab.goto(opening("graph", await running.code()));
    await tab.until(await runs(running));

    // The filter set to the first project narrows the list to the runs of its subtree.
    await tab.click(FILTER);
    await tab.click(box(first));
    await tab.waitAddress(`/ui/graph?project=${first}`);
    const narrowed = await runs(running, first);
    assert.equal(narrowed[0]!.rows.length, 1, "the first project holds one run of the two");
    await tab.until(narrowed);
    await tab.press("Escape");
    const run = narrowed[0]!.rows[0]!.id!;
    assert.equal(await tab.attribute(`.picker li[data-id="${run}"] a`, "href"), `${address(run)}?project=${first}`, "the link of a run keeps the projects chosen");
    assert.equal(await outside(running, run, first), false);
    assert.equal(await outside(running, run, second), true);
    await tab.click(`.picker li[data-id="${run}"] a`);
    await tab.waitAddress(`${address(run)}?project=${first}`);
    await shows(tab, running, run);

    // A change to the second project leaves the open run outside the projects chosen: the page
    // says so, draws none of it, and offers it with every project.
    await tab.click(FILTER);
    await tab.click(box(second));
    await tab.click(box(first));
    await tab.press("Escape");
    await tab.waitAddress(`${address(run)}?project=${second}`);
    await tab.wait(".outside");
    const [said] = await tab.texts(".outside");
    assert.match(said!, /lies outside the chosen projects, and is not drawn/);
    assert.equal(await tab.run<number>(`document.querySelectorAll(".canvas .card").length`), 0, "no card of the run is drawn");
    await tab.click(".outside a");
    await tab.waitAddress(address(run));
    await shows(tab, running, run);
    assert.deepEqual(await tab.texts(FILTER), ["projects: all"]);

    // An address of the run with the second project chosen says the same, and the list of that
    // project holds the other run alone.
    await tab.goto(opening(`graph/${run}`, await running.code(), [second]));
    await tab.wait(".outside");
    await tab.goto(opening("graph", await running.code(), [second]));
    const theirs = await runs(running, second);
    assert.deepEqual(theirs[0]!.rows.map((row) => row.id), (await runs(running))[0]!.rows.map((row) => row.id).filter((id) => id !== run));
    await tab.until(theirs);
  });
});

test("no text of the graph is under its contrast in either scheme", async () => {
  for (const sample of SAMPLES) {
    await within(sample.log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      await release(running, checkpoints(sample.log).at(-1)!);
      await open(running, tab, sample.run);
      const expected = await shows(tab, running, sample.run);
      await tab.click(`.canvas [data-card="${expected.most}"] .top .opener`);
      await tab.waitAddress(address(sample.run, expected.most));
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `${sample.log} in the ${scheme} scheme`);
      }
    });
  }
});

test("the graph of each sample run equals its snapshot of roles and names", async (t) => {
  for (const sample of SAMPLES) {
    await t.test(sample.log, async (t: TestContext) => {
      await within(sample.log, async (running, browser, tabs) => {
        const tab = await tabOf(running, browser, tabs);
        const after = checkpoints(sample.log).at(-1)!;
        await release(running, after);
        await open(running, tab, sample.run);
        await shows(tab, running, sample.run);
        t.assert.snapshot(`${sample.log} after ${after}\n${await tab.aria("main")}`, { serializers: [(text) => String(text)] });
      });
    });
  }
});

test("the recorded answers of the graph are what the mock answers now", async (t) => {
  const gained = new Set<string>();
  assert.deepEqual(await differing(false, server, gained), [], "node tests/graph/record.ts writes them again");
  for (const name of gained) t.diagnostic(`${name} is new since the recording, and may be left out: the next recording takes it in`);
});
