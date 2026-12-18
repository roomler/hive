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
import { type Expected, graph, heard, type Heard, READER, runs } from "./oracle.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The root of the checkout. */
const ROOT = fileURLToPath(new URL("../../../..", import.meta.url));

/** The sample runs: their golden log and the id of their run. */
const EP7 = { log: "ep-7", run: "01b8fbd1-2d00-77cb-84a1-33c2d0f653fc" };
const FORTY = { log: "forty", run: "01b905e6-f680-751e-a78c-d0d1c4aaa9a0" };
const SAMPLES = [EP7, FORTY];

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

/** Waits until the page draws what the oracle gives, and a reader hears each card as it says, and
 * gives that. */
async function shows(tab: Tab, running: Server, run: string, folded: ReadonlySet<string> | null = null, open: string | null = null): Promise<Expected> {
  const expected = await graph(running, run, folded);
  await tab.until(expected.shown);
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

test("every card of the sample runs at every checkpoint says what the API gives", async () => {
  for (const sample of SAMPLES) {
    await within(sample.log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      let opened = false;
      for (const after of checkpoints(sample.log)) {
        await release(running, after);
        if (opened) await tab.reload();
        else await open(running, tab, sample.run);
        opened = true;
        const expected = await shows(tab, running, sample.run);
        if (PICTURES !== null && expected.most !== null) {
          await tab.click(`.canvas [data-card="${expected.most}"] .top .name`);
          await tab.waitAddress(address(sample.run, expected.most));
          await pictures(tab, `${sample.log}-${after}`);
          await tab.goto(address(sample.run));
        }
      }
    });
  }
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
  const left = await tab.overflow(".canvas", ".canvas .card .top .name");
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
    await tab.click(`.canvas [data-card="${card}"] .top .name`);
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

test("no text of the graph is under its contrast in either scheme", async () => {
  for (const sample of SAMPLES) {
    await within(sample.log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      await release(running, checkpoints(sample.log).at(-1)!);
      await open(running, tab, sample.run);
      const expected = await shows(tab, running, sample.run);
      await tab.click(`.canvas [data-card="${expected.most}"] .top .name`);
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

test("the recorded answers of the graph are what the mock answers now", async () => {
  assert.deepEqual(await differing(false, server), [], "node tests/graph/record.ts writes them again");
});
