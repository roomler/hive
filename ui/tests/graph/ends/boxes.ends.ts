// The browser flows of the execution graph that need answers of a shape that no golden log holds,
// run by `just ui-ends <engine>` against the mock of `ep-7` at its last checkpoint, through the
// front of `./front.ts`, which changes three answers on their way to the page:
//
// - the tree makes the agent of ten generations, `finish`, an agent whose parent is not in the
//   answer, and the parent of three of its siblings, and gives it a role longer than its first line,
//   so that its card holds every line that a card can, the note, the strip of its generations and
//   the line of what stands below it, and a first line that runs to its button to fold;
// - the run is quiet, in the list of runs and in the tree, so that its state says two times of day;
// - the installation is in a zone other than UTC, whose offset is not a whole hour.
//
// The flows hold what only a browser measures: that the lines of every card stay inside its box,
// which hides what leaves it, at the widest and the narrowest page, closed, open and folded; and
// that the list of runs and the run card say their times in the zone of the installation, which
// the page takes from the answer of the installation and passes from `Runs.vue` and `Run.vue`
// down. Each waits for a state of the page within the bound of the kit, never for a span of time.
// A flow that the engine cannot run is a failure, never a test passed over.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import type { RunTreeOne, RunView, RunViewPage } from "../../../src/api/generated.ts";
import { type Browser, engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";
import { type Change, fronted } from "./front.ts";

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
 * right after it, in the order of the API, and the run quiet. */
function shaped(tree: RunTreeOne): RunTreeOne {
  const agents = tree.item.agents;
  const deep = agents.find((view) => view.agent.name === DEEP);
  if (deep === undefined) throw new Error(`${LOG} holds no agent ${DEEP}`);
  const under = agents.filter((view) => UNDER.includes(view.agent.name)).map((view) => ({ ...view, agent: { ...view.agent, parent: deep.agent.id } }));
  if (under.length !== UNDER.length) throw new Error(`${LOG} holds no agents ${UNDER.join(", ")}`);
  const rest = agents.filter((view) => !UNDER.includes(view.agent.name)).map((view) => (view === deep ? { ...view, agent: { ...view.agent, parent: ABSENT, role: { kind: "role" as const, role: LONG_ROLE } } } : view));
  const at = rest.findIndex((view) => view.agent.id === deep.agent.id);
  return { ...tree, item: { ...tree.item, run: quiet(tree.item.run), agents: [...rest.slice(0, at + 1), ...under, ...rest.slice(at + 1)] } };
}

const change: Change = (path) => {
  if (path === `/v1/runs/${RUN}/tree`) return (answer) => shaped(answer as RunTreeOne);
  if (path === "/v1/runs") return (answer) => ({ ...(answer as RunViewPage), items: (answer as RunViewPage).items.map(quiet) });
  if (path === "/v1/installation") return (answer) => ({ ...(answer as object), zone: ZONE });
  return null;
};

/** The mock at the last checkpoint behind the front, and a browser of the engine, both ended when
 * `body` ends or fails. At the end, no request of any tab went to another origin, none reached the
 * network past the loopback, no script of the page failed, and the page broke no rule of its
 * policy. */
async function within(body: (server: Server, tab: Tab) => Promise<void>): Promise<void> {
  const running = await mock(LOG, fronted(change));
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

/** The id of an agent of the run by its name, from the mock's own answer. */
async function agentId(running: Server, name: string): Promise<string> {
  const tree = (await running.ask(`/v1/runs/${RUN}/tree`)) as RunTreeOne;
  const view = tree.item.agents.find((one) => one.agent.name === name);
  if (view === undefined) throw new Error(`${LOG} holds no agent ${name}`);
  return view.agent.id;
}

test("the lines of the run card, and of an agent card with a note, a strip and children, stay inside their boxes and clear of the button to fold, closed, open and folded, at 1440 and at 320 pixels", async () => {
  await within(async (running, tab) => {
    const deep = await agentId(running, DEEP);
    const card = `.canvas .card[data-card="${deep}"]`;
    const leaving: string[] = [];
    for (const width of [1440, 320]) {
      for (const open of [null, deep, RUN]) {
        await tab.size(width, 900);
        await tab.goto(opening(`graph/${RUN}${open === null ? "" : `/${open}`}`, await running.code()));
        // The card holds every line that a card can, and the run card its quiet state.
        for (const line of [".note", ".strip", ".below"]) await tab.wait(`${card} ${line}`);
        await tab.wait(".canvas .card .run");
        if (open !== null) await tab.wait(`.canvas .card[data-card="${open}"].open`);
        assert.deepEqual(await tab.texts(".canvas .card .run .state"), [QUIET_WORDS]);
        assert.deepEqual(await tab.texts(`${card} .note`), ["started by an agent that is not in this answer"]);
        assert.match((await tab.texts(`${card} .below`))[0] ?? "", /^3 agents below/);
        await tab.wait(`${card} > .fold`);
        for (const one of await tab.run<string[]>(LEAVING)) leaving.push(`at ${width} pixels, ${open === null ? "closed" : `${open} open`}: ${one}`);
      }
      // Folded, the card says Unfold on its button, which takes the same room.
      await tab.click(`${card} > .fold`);
      await tab.wait(`${card}[aria-expanded="false"]`);
      assert.deepEqual(await tab.texts(`${card} > .fold`), ["Unfold"]);
      for (const one of await tab.run<string[]>(LEAVING)) leaving.push(`at ${width} pixels, ${deep} folded: ${one}`);
    }
    assert.deepEqual(leaving, [], "a line leaves the box of its card");
  });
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
