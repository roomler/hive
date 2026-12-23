// The browser flow of the standing rules in the Cockpit, run by `just ui-ends <engine>` against the server of
// the flows (`../../kit/ends/servers.ts`): the person reads the rules that their files declare to the end
// and confirms them as a whole. The mock takes the confirmation and writes no event, so the rules wait again
// after it. What the page says of every other answer is held by `../rules.test.ts`.

import assert from "node:assert/strict";
import { test } from "node:test";

import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening, server } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

const BAR = ".cockpit .panel.needs .standing";
const OPENS = `${BAR} > button`;
const OPEN = `${BAR} > dialog.rules`;
const ASKS = `${OPEN} .foot > button:nth-of-type(2)`;
const YES = `${OPEN} .send > button`;

const confirmed = (tab: Tab): Sent[] => tab.requests().filter((sent) => sent.method === "POST" && sent.target.endsWith("/v1/inbox/rules/confirm"));

/** Reads the rules as the foot says, until it says no more: it leaves in sight what has to rest there, and
 * scrolls to what it has not seen, in steps that leave no line out. It sets no place by itself, since the
 * engine may still be moving the rules after a key. */
async function reads(tab: Tab): Promise<void> {
  await tab.run(`(async () => {
    const body = document.querySelector(${JSON.stringify(`${OPEN} > .body`)});
    const why = document.querySelector(${JSON.stringify(`${OPEN} .foot > p`)});
    const drawn = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const step = Math.max(12, body.clientHeight - 80);
    for (let more = 1000; more > 0 && why.textContent !== ""; more -= 1) {
      if (why.textContent.includes("Scroll up")) body.scrollTop -= step;
      if (why.textContent.includes("Scroll down")) body.scrollTop += step;
      await drawn();
    }
    return null;
  })()`);
}

/** Presses the control that sends until it takes the press: it takes none in its first half second. */
async function meant(tab: Tab): Promise<void> {
  do {
    await tab.click(YES);
    await tab.wait(`${BAR}:not(:has(.send)), ${OPEN} .send > [role=alert]`);
  } while ((await tab.texts(YES)).length > 0);
}

test("the person reads the standing rules to their end and confirms them, and nothing shorter does", async () => {
  const running = await server("export-214");
  try {
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 500);
      await tab.goto(opening("cockpit", await running.code()));
      await tab.wait(OPENS);
      assert.deepEqual(await tab.texts(`${BAR} > p:first-child`), ["2 standing rules wait for your yes, and answer nothing until then."]);

      // The focus goes to words on which no key does anything, and the way to a yes waits.
      await tab.click(OPENS);
      await tab.wait(`${ASKS}[aria-disabled=true]`);
      assert.equal((await tab.focused()).role, "paragraph");
      for (const key of ["Enter", "y", "Space"]) await tab.press(key);
      await tab.focus(ASKS);
      await tab.press("Enter");
      assert.deepEqual(await tab.texts(YES), [], "no question before the rules were seen");
      // What only flew past was not read.
      await tab.run(`{ const body = document.querySelector(${JSON.stringify(`${OPEN} > .body`)}); body.scrollTop = body.scrollHeight; null }`);
      await tab.waitFor((foot) => document.querySelector(foot)?.textContent?.includes("Scroll up") ?? false, `${OPEN} .foot`);
      assert.equal(await tab.attribute(ASKS, "aria-disabled"), "true");

      await reads(tab);
      assert.deepEqual([await tab.texts(`${OPEN} .foot > p`), await tab.attribute(ASKS, "aria-disabled")], [[""], "false"], "every line rested in sight");
      assert.deepEqual(await tab.contrast(), []);
      // Enter that is held asks, and answers nothing.
      await tab.focus(ASKS);
      for (let repeat = 0; repeat < 12; repeat += 1) await tab.key("down", "Enter");
      await tab.key("up", "Enter");
      await tab.wait(YES);
      assert.equal((await tab.focused()).role, "paragraph");
      assert.deepEqual(confirmed(tab), []);
      // Another size takes the question back, also where no text breaks at another place, and the person goes
      // on at the first words.
      await tab.size(1280, 440);
      await tab.wait(`${ASKS}[aria-disabled=true]`);
      assert.deepEqual(await tab.texts(YES), []);
      assert.equal(await tab.run("document.activeElement.className"), "of");
      await reads(tab);
      // A question that does not fit whole takes no yes, since what is cut off may be what it counts.
      const pads = (by: string) => tab.run(`{ document.querySelector(${JSON.stringify(`${OPEN} > .foot`)}).style.paddingBottom = ${JSON.stringify(by)}; null }`);
      await pads("200vh");
      await tab.focus(ASKS);
      await tab.press("Enter");
      await tab.waitFor((foot) => document.querySelector(foot)?.textContent?.includes("The question does not fit in this window.") ?? false, `${OPEN} .foot`);
      assert.deepEqual([await tab.texts(YES), await tab.attribute(ASKS, "aria-disabled")], [[], "true"]);
      await pads("");
      await tab.size(1280, 460);
      await reads(tab);
      await tab.click(`${ASKS}[aria-disabled=false]`);
      await tab.wait(YES);
      await meant(tab);
      await tab.waitFor((bar) => document.querySelector(bar)?.textContent?.includes("The standing rules are confirmed.") ?? false, BAR);
      assert.equal(confirmed(tab).length, 1);

      // Something changed since: the page opens the rules as they stand now, and sends nothing by itself.
      await tab.run(`{
        const conflicts = (name, other) => { const { get } = Object.getOwnPropertyDescriptor(Response.prototype, name); Object.defineProperty(Response.prototype, name, { get() { return this.url.endsWith("/rules/confirm") ? other : get.call(this); } }); };
        conflicts("status", 409);
        conflicts("ok", false);
        // The first look after the conflict gives them. The next ones fail, until the test lets them give a later
        // confirmation. One that the yes before asked for may still come, and does not count.
        const json = Response.prototype.json;
        let looks = null;
        Response.prototype.json = async function () {
          const body = await json.call(this);
          if (this.url.endsWith("/rules/confirm")) looks = 0;
          if (!this.url.endsWith("/rules/declared") || looks === null || (looks += 1) === 1) return body;
          if (!globalThis.later) throw new Error("no answer yet");
          body.item.confirmed = { event: "019af463-8f9b-7fff-8203-04050607080a", at: "2030-01-07T08:00:00.000Z", rules: "sha256:" + "0".repeat(64) };
          return body;
        };
        null
      }`);
      await tab.click(OPENS);
      await tab.wait(ASKS);
      await reads(tab);
      await tab.click(`${ASKS}[aria-disabled=false]`);
      await tab.wait(YES);
      await meant(tab);
      await tab.waitFor((over) => document.querySelector(over)?.textContent?.startsWith("Nothing was confirmed") ?? false, `${OPEN} .body > [role=alert]`);
      assert.equal(await tab.attribute(ASKS, "aria-disabled"), "true", "what stands now is read anew");
      assert.equal(confirmed(tab).length, 2);

      // That a question did not fit is said of its own rules alone: those that are opened after them are read and asked about.
      await reads(tab);
      await pads("200vh");
      await tab.focus(ASKS);
      await tab.press("Enter");
      await tab.waitFor((foot) => document.querySelector(foot)?.textContent?.includes("The question does not fit in this window.") ?? false, `${OPEN} .foot`);
      await pads("");
      await tab.run("globalThis.later = true; null");
      await tab.waitFor((asks) => document.querySelector(asks)?.textContent === "Read them as they are now", ASKS);
      await tab.click(ASKS);
      await tab.waitFor((asks) => document.querySelector(asks)?.textContent === "Confirm…", ASKS);
      await reads(tab);
      assert.deepEqual([await tab.texts(`${OPEN} .foot > p`), await tab.attribute(ASKS, "aria-disabled")], [[""], "false"], "the new rules take a yes");

      await tab.size(320, 800);
      assert.deepEqual(await tab.overflow(OPEN, `${OPEN} button`), []);
      // A row that goes on with a text stands further in than the first, so it is not read as the next text.
      const rows = `[...document.querySelectorAll(${JSON.stringify(`${OPEN} > .body > .text`)})].map((text) => { const all = document.createRange(); all.selectNodeContents(text); return [...new Set([...all.getClientRects()].map((row) => Math.round(row.left)))]; }).filter((lefts) => lefts.length > 1)`;
      const lefts = (await tab.run(rows)) as number[][];
      assert.ok(lefts.length > 0 && lefts.every(([first, ...more]) => more.every((left) => left > first!)), JSON.stringify(lefts));
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], scheme);
      }
      await tab.press("Escape");
      await tab.wait(`${BAR}:not(:has(dialog))`);
      assert.equal(confirmed(tab).length, 2);
      assert.deepEqual(tab.errors(), []);
      assert.deepEqual(tab.violations(), []);
      assert.deepEqual(browser.leaks(), []);
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
});
