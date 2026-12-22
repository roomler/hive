// The browser flows of stop and pause in the Cockpit, run by `just ui-ends <engine>` against the
// server of the flows (`../../kit/ends/servers.ts`), on a sample run with sessions that need the
// person. No server of this build turns the setting steer on, so each command is refused at the door,
// and the page says the sentence of the refusal: the flow holds what the person does, what the page
// sends for it, and that the refusal of the API is what the page shows.
//
// The commands of a session that a server takes are held by `../actions.test.ts` until one does.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening, server } from "../../kit/ends/servers.ts";

/** The golden log of a run whose sessions need the person at a checkpoint. */
const LOG = "export-214";

/** The golden log of a run in which a session needs the person at one checkpoint and no more at a later
 * one. */
const GOES = "ep-7";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The sentence with which the daemon refuses a command of a session while steer is off. */
const OFF = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";

/** The checkpoints of a log, by the events before each. */
function checkpoints(log: string): number[] {
  const root = fileURLToPath(new URL("../../../..", import.meta.url));
  const views = JSON.parse(readFileSync(join(root, "crates", "hive-testkit", "logs", log, "views.json"), "utf8")) as { checkpoints: { after: number }[] };
  return views.checkpoints.map((checkpoint) => checkpoint.after);
}

/** The commands that the page sent. */
function commands(tab: Tab): Sent[] {
  return tab.requests().filter((sent) => sent.method === "POST" && !sent.target.endsWith("/v1/open"));
}

/** The page while no question is open. */
const CLOSED = ".cockpit:not(:has(dialog))";

/** The question of the page, at the foot of a panel. */
const asks = (panel: "needs" | "runs"): string => `.cockpit .panel.${panel} > .became-of > dialog.asks`;

/** Presses the control that answers a question, once it takes an answer, until it takes the press. It
 * takes none in the first half second of the question, and says so, and the question closes on the press
 * that it takes. */
async function meant(tab: Tab, ask: string): Promise<void> {
  const control = `${ask} > .send > button`;
  await tab.wait(`${control}:not([aria-disabled])`);
  do {
    await tab.click(control);
    await tab.wait(`.cockpit:not(:has(dialog)), ${ask} > .send > [role=alert]`);
  } while ((await tab.texts(control)).length > 0);
}

/** Whether the question stands over the page as it did, with the focus in it. */
function stands(tab: Tab, ask: string): Promise<boolean> {
  return tab.run(`(() => { const dialog = document.querySelector(${JSON.stringify(ask)}); return dialog !== null && dialog.matches(":modal") && dialog.contains(document.activeElement); })()`);
}

/** The box of an element, in whole pixels, or nothing where the page has none. */
function boxOf(tab: Tab, selector: string): Promise<number[] | null> {
  return tab.run(`(() => { const box = document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect(); return box === undefined ? null : [box.left, box.top, box.width, box.height].map(Math.round); })()`);
}

test("the person stops and pauses a session that needs them, from the keyboard and the mouse, and the page says what the daemon said", async () => {
  const running = await server(LOG);
  try {
    // The first checkpoint at which a session needs the person.
    let session: string | undefined;
    for (const after of checkpoints(LOG)) {
      await running.release?.(after);
      const needs = (await running.ask("/v1/sessions?needs_you=true")) as { items: { session: { id: string } }[] };
      session = needs.items[0]?.session.id;
      if (session !== undefined) break;
    }
    assert.ok(session !== undefined, `${LOG} holds a session that needs the person`);
    // The row is that of the item that names the session, or of the session where none does.
    const inbox = (await running.ask("/v1/inbox")) as { items: { item: string; session: string | null }[] };
    const place = inbox.items.find((item) => item.session === session)?.item ?? session;

    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("cockpit", await running.code()));
      const row = `.cockpit .needs li[data-id="${place}"] .steer:not(.answer)`;
      const button = (n: number): string => `${row} > button:nth-of-type(${n})`;
      const said = `${row} > .became`;
      const ask = asks("needs");
      const told = ".cockpit .panel.needs .became-of > [role=status]";
      await tab.wait(row);

      // The question takes the focus to its words, on which no key does anything, and Esc closes it.
      await tab.click(button(1));
      await tab.wait(ask);
      const asked = await tab.focused();
      assert.equal(asked.role, "paragraph", "the words of the question");
      assert.deepEqual(await tab.texts(`${ask} > p:first-of-type`), ["Stop this session, with the processes that it started? A stop cannot be undone."]);
      const agent = (await tab.texts(`.cockpit .needs li[data-id="${place}"] > .who`))[0]!;
      const run = (await tab.texts(`.cockpit .needs li[data-id="${place}"] > .name`))[0]!;
      // Its answer waits until the page knows the nodes.
      await tab.wait(`${ask} > .send > button:not([aria-disabled])`);
      assert.deepEqual(await tab.texts(`${ask} dl > div`), [`agent${agent}`, `run${run}`, `session${session.slice(-8)}`, "nodethe only one"], "the question names the agent, the run, the session and the node, each on a line of its own");
      assert.deepEqual(await tab.texts(`${row} > .id`), [`session ${session.slice(-8)}`], "the row shows the same end of the id");
      const who = `"${agent}", "${run}", session ${session.slice(-8)}`;
      assert.match(await tab.aria(ask), /A stop cannot be undone/);
      assert.deepEqual(await tab.contrast(), [], "the question holds its contrast");
      await tab.press("Escape");
      await tab.wait(CLOSED);
      const back = await tab.focused();
      assert.equal(`${back.role} ${back.name}`, `button Stop ${who}`, "the focus goes back to the button that asked");
      assert.deepEqual(commands(tab), [], "a session that is kept is sent nothing");

      // The rows may change their order while a question is open, which leaves it where it was.
      await tab.click(button(1));
      await tab.wait(`${ask} > .send > button:not([aria-disabled])`);
      const at = await boxOf(tab, ask);
      await tab.run(`(() => { const row = document.querySelector('.cockpit .needs li[data-id="${place}"]'); const list = row.parentElement; const next = row.nextSibling; row.remove(); list.insertBefore(row, next); return null; })()`);
      assert.equal(await stands(tab, ask), true, "a row that moves takes nothing from the question");
      assert.deepEqual(await boxOf(tab, ask), at);
      await tab.press("Escape");
      await tab.wait(CLOSED);
      const moved = await tab.focused();
      assert.equal(`${moved.role} ${moved.name}`, `button Stop ${who}`);

      // Enter that is held opens the question once, and answers nothing.
      for (let repeat = 0; repeat < 12; repeat += 1) await tab.key("down", "Enter");
      await tab.wait(ask);
      const still = await tab.focused();
      assert.equal(still.role, "paragraph", "a key that is held leaves the question open");
      await tab.key("up", "Enter");
      await tab.wait(ask);
      assert.deepEqual(commands(tab), []);

      // The second word stops.
      await meant(tab, ask);
      await tab.wait(`${said}.alarm`);
      assert.deepEqual(await tab.texts(said), [`Not stopped. ${OFF}`]);
      assert.deepEqual(await tab.texts(told), [`Stop of ${who}: Not stopped. ${OFF}`], "a reader of the screen is told, with whom it was for");
      assert.deepEqual(commands(tab).map((sent) => new URL(sent.target).pathname), [`/v1/sessions/${session}/stop`]);

      // The words of it are put away with the mouse, and the focus stays in the row.
      await tab.click(`${row} > .became + button`);
      await tab.wait(`${row}:not(:has(.became))`);
      const put = await tab.focused();
      assert.equal(`${put.role} ${put.name}`, `button Stop ${who}`);

      // An engine that closes the dialog by itself, as on a second Esc, closes the question.
      await tab.click(button(1));
      await tab.wait(ask);
      await tab.run(`document.querySelector(${JSON.stringify(ask)}).close()`);
      await tab.wait(CLOSED);

      // The person who leaves the page with a question open finds none when they come back.
      await tab.click(button(1));
      await tab.wait(ask);
      const address = await tab.run<string>("location.pathname + location.search");
      await tab.run('history.pushState(null, "", "/ui/graph"); window.dispatchEvent(new PopStateEvent("popstate"))');
      await tab.wait("body:not(:has(.cockpit))");
      await tab.run(`history.pushState(null, "", ${JSON.stringify(address)}); window.dispatchEvent(new PopStateEvent("popstate"))`);
      await tab.wait(row);
      assert.deepEqual(await tab.texts(`${ask} > p`), [], "nothing is asked behind the page");

      // A pause asks in the same way, and Esc gives the focus back to its button.
      await tab.click(button(2));
      await tab.wait(ask);
      const words = await tab.focused();
      assert.equal(words.role, "paragraph");
      await tab.press("Escape");
      await tab.wait(CLOSED);
      const paused = await tab.focused();
      assert.equal(`${paused.role} ${paused.name}`, `button Pause ${who}`, "the focus goes back to the button that asked");
      assert.equal(commands(tab).length, 1, "a press on Pause sends nothing by itself");
      await tab.press("Enter");
      await tab.wait(ask);
      await meant(tab, ask);
      await tab.wait(`${said}.alarm`);
      await tab.waitFor((text) => [...document.querySelectorAll(".cockpit .needs .steer:not(.answer) > .became.alarm")].some((one) => one.textContent === text), `Not paused. ${OFF}`);
      assert.deepEqual(
        commands(tab).map((sent) => new URL(sent.target).pathname),
        [`/v1/sessions/${session}/stop`, `/v1/sessions/${session}/interrupt`],
      );

      // At 320 pixels the question and the refusal stay within their panel.
      await tab.size(320, 800);
      await tab.click(button(1));
      await tab.wait(ask);
      assert.deepEqual(await tab.overflow(ask, ".cockpit .needs button"), []);
      const answer = `${ask} > .send > button`;
      await tab.wait(`${answer}:not([aria-disabled])`);
      const placed = await boxOf(tab, answer);
      await tab.click(answer);
      await tab.wait(`${ask} > .send > [role=alert], .cockpit:not(:has(dialog))`);
      const after = await boxOf(tab, answer);
      if (after !== null) assert.deepEqual(after, placed, "what the control says of a press leaves it where it is");
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `every text holds its contrast in the ${scheme} scheme`);
      }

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
});

test("where the row of a session leaves Needs you, its question stays as it is, and what became of the stop before stands at the foot of the panel", async () => {
  const running = await server(GOES);
  try {
    const waiting = async (): Promise<string[]> => ((await running.ask("/v1/sessions?needs_you=true")) as { items: { session: { id: string } }[] }).items.map((one) => one.session.id);
    const later = checkpoints(GOES);
    let session: string | undefined;
    while (session === undefined) {
      const after = later.shift();
      assert.ok(after !== undefined, `${GOES} holds a session that needs the person`);
      await running.release?.(after);
      [session] = await waiting();
    }
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("cockpit", await running.code()));
      const panel = ".cockpit .panel.needs";
      const row = `${panel} .steer:not(.answer):has(> button[aria-label$="session ${session.slice(-8)}"])`;
      await tab.wait(row);
      const ask = asks("needs");
      await tab.click(`${row} > button:nth-of-type(1)`);
      await tab.wait(ask);
      await meant(tab, ask);
      await tab.wait(`${row} > .became.alarm`);
      await tab.click(`${row} > button:nth-of-type(1)`);
      await tab.wait(`${ask} > .send > button:not([aria-disabled])`);
      const placed = await boxOf(tab, ask);

      do {
        const after = later.shift();
        assert.ok(after !== undefined, "the session needs the person no more at a later checkpoint");
        await running.release?.(after);
      } while ((await waiting()).includes(session));
      const kept = `${panel} .became-of li[data-session="${session}"]`;
      await tab.wait(kept);
      assert.match((await tab.texts(`${kept} > p`))[0]!, new RegExp(`^Stop of .+, .+, session ${session.slice(-8)}: Not stopped\\. `), "the refusal outlives the row, and names the agent, the run and the session");
      assert.equal(await stands(tab, ask), true, "the question is still open, over the page, with the focus in it");
      assert.deepEqual(await boxOf(tab, ask), placed, "in its place");
      await tab.press("Escape");
      await tab.wait(CLOSED);
      const focus = await tab.focused();
      assert.match(`${focus.role} ${focus.name}`, /^heading Needs you /, "the button that asked is gone, so the focus goes to the heading of the panel");
      // With the mouse, which gives a button no focus in every engine.
      await tab.click(`${kept} > button`);
      await tab.wait(`${panel} .became-of:not(:has(li))`);
      const after = await tab.focused();
      assert.match(`${after.role} ${after.name}`, /^heading Needs you /);
      assert.equal(commands(tab).length, 1, "the open question sent nothing");
      assert.deepEqual(await tab.contrast(), []);
      assert.deepEqual(tab.errors(), [], "a script of the page failed");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
});

/** Lets the session of one agent of Runs go: `developer-1` ends its session, and `coordinator` goes on in
 * another. Before it, a stop of that session was refused. The question of the next stop is `open`, or was
 * closed by the person, whose focus is then on the button that asked. */
async function goes(agent: "developer-1" | "coordinator", open: boolean, then: (tab: Tab, part: string, said: { who: string; session: string; now: string | null; id: string }) => Promise<void>): Promise<void> {
  const running = await server(LOG);
  try {
    const [first, ...later] = checkpoints(LOG).filter((after) => after > 0) as [number, ...number[]];
    await running.release?.(first);
    /** The agent in the page's one run, with its session where that lives. */
    const read = async (): Promise<{ id: string; session: string | null; number: number }> => {
      const runs = (await running.ask("/v1/runs?ended=false")) as { items: { run: { id: string } }[] };
      const { item } = (await running.ask(`/v1/runs/${runs.items[0]!.run.id}/tree`)) as {
        item: { agents: { agent: { id: string; name: string }; current: string | null }[]; sessions: { session: { id: string }; state: string }[] };
      };
      const at = item.agents.findIndex((view) => view.agent.name === agent);
      const { agent: found, current } = item.agents[at]!;
      const lives = item.sessions.some((one) => one.session.id === current && one.state !== "ended");
      return { id: found.id, session: lives ? current : null, number: at + 1 };
    };
    const before = await read();
    assert.ok(before.session !== null, `${agent} has a live session at the first checkpoint`);

    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("cockpit", await running.code()));
      const part = `.cockpit .runs tr[data-id="${before.id}"] .steer:not(.answer)`;
      const ask = asks("runs");
      await tab.wait(part);
      const who = `#${before.number} "${agent}", "shop-backend/export-214", session ${before.session.slice(-8)}`;
      assert.equal(await tab.attribute(`${part} > button:nth-of-type(1)`, "aria-label"), `Stop ${who}`);
      assert.equal(await tab.attribute(`${part} > button:nth-of-type(2)`, "aria-label"), `Pause ${who}`);

      await tab.click(`${part} > button:nth-of-type(1)`);
      await tab.wait(ask);
      await meant(tab, ask);
      await tab.wait(`${part} > .became.alarm`);
      assert.deepEqual(await tab.texts(`${part} > .became`), [`Not stopped. ${OFF}`]);
      assert.deepEqual(await tab.texts(".cockpit .runs .became-of li"), [], "the row says it, so the foot of the panel shows it no second time");

      await tab.size(320, 800);
      assert.deepEqual(await tab.overflow(".cockpit .panel, .cockpit td.parts", ".cockpit td.parts button"), [], "what is said of the stop wraps within its cell");
      await tab.size(1280, 800);

      await tab.click(`${part} > button:nth-of-type(1)`);
      await tab.wait(`${ask} > .send > button:not([aria-disabled])`);
      // Its place depends on nothing in the row: a figure that grows moves its answer nowhere.
      const placed = await boxOf(tab, `${ask} > .send > button`);
      await tab.run(`(() => { document.querySelector('.cockpit .runs tr[data-id="${before.id}"] td.state').textContent = "WAITING 100h00m for a long time"; return null; })()`);
      assert.deepEqual(await boxOf(tab, `${ask} > .send > button`), placed);
      await tab.size(320, 800);
      assert.deepEqual(await tab.overflow(ask, `${ask} button`), [], "an open question wraps within its window");
      await tab.size(1280, 800);

      if (!open) {
        await tab.press("Escape");
        await tab.wait(CLOSED);
      }

      let after = before;
      for (const events of later) {
        await running.release?.(events);
        after = await read();
        if (after.session !== before.session) break;
      }
      assert.notEqual(after.session, before.session, "the session is no longer that of the agent");
      await then(tab, part, { who, session: before.session, now: after.session, id: before.id });
      assert.deepEqual(await tab.contrast(), []);
      assert.deepEqual(tab.errors(), [], "a script of the page failed");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

test("where the session of an agent ends, its question says so and takes no answer, and what became of the stop stands at the foot of the panel until the person puts it away", async () => {
  await goes("developer-1", true, async (tab, part, { who, session, now, id }) => {
    assert.equal(now, null);
    await tab.wait(`.cockpit .runs tr[data-id="${id}"]:not(:has(.steer))`);
    const ask = asks("runs");
    await tab.wait(`${ask} > .send > button[aria-disabled=true]`);
    assert.deepEqual(await tab.texts(`${ask} > .why`), ["The session ended, so there is nothing to stop."]);
    assert.equal(await stands(tab, ask), true);
    await tab.press("Escape");
    await tab.wait(CLOSED);
    const focus = await tab.focused();
    assert.match(`${focus.role} ${focus.name}`, /^heading Runs /, "the button that asked is gone, so the focus goes to the heading of the panel");
    const kept = `.cockpit .runs .became-of li[data-session="${session}"]`;
    await tab.wait(kept);
    assert.deepEqual(await tab.texts(`${kept} > p`), [`Stop of ${who}: Not stopped. ${OFF}`], "the refusal outlives the buttons");
    assert.deepEqual(await tab.texts(".cockpit .panel.needs .became-of li"), [], "it stands in the panel of the press alone");
    assert.deepEqual(commands(tab).map((sent) => new URL(sent.target).pathname), [`/v1/sessions/${session}/stop`], "the open question sent nothing");
    await tab.click(`${kept} > button`);
    await tab.wait(".cockpit .runs .became-of:not(:has(li))");
    const after = await tab.focused();
    assert.match(`${after.role} ${after.name}`, /^heading Runs /, "the focus goes to the heading of the panel");
  });
});

test("where an agent goes on in another session, the focus on its buttons stays in its row, and the next question stops the session that the agent holds", async () => {
  await goes("coordinator", false, async (tab, part, { session, now }) => {
    assert.notEqual(now, null);
    await tab.wait(`${part} > button[aria-label$="session ${now!.slice(-8)}"]`);
    const focus = await tab.focused();
    assert.equal(`${focus.role} ${focus.name}`, "rowheader coordinator", "the focus goes to the header of the row, and not to the top of the page");
    assert.deepEqual(await tab.texts(`${part} > .became`), [], "what became of the stop of the last session is not said of this one");
    await tab.wait(`.cockpit .runs .became-of li[data-session="${session}"]`);
    await tab.click(`${part} > button:nth-of-type(1)`);
    await tab.wait(asks("runs"));
    await meant(tab, asks("runs"));
    await tab.wait(`${part} > .became.alarm`);
    assert.deepEqual(commands(tab).map((sent) => new URL(sent.target).pathname), [`/v1/sessions/${session}/stop`, `/v1/sessions/${now}/stop`]);
  });
});
