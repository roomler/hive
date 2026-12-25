// The browser flows of a prompt, an interrupt and a stop from the conversation of a session, run by
// `just ui-ends <engine>` against the mock (`../../kit/ends/servers.ts`). No server of this build turns the setting
// steer on, so the mock refuses each command of a session at the door: the flows hold what the person does, what the
// page sends for it, and that the words of the refusal are what it shows. What the page does with a prompt that the
// daemon took is held here with an answer that the page is given in the place of the refusal, and by
// `../talk.test.ts`.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { TranscriptPage } from "../../../src/api/generated.ts";
import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log, its session, which Hive launched, and the events up to a point at which a turn of it runs. */
const LOG = "permission";
const SESSION = "01b8fb63-5000-7f9b-adae-6f4c57a82ac2";
const RELEASED = 21;
/** The sentence with which the daemon refuses a command of a session while steer is off. */
const OFF = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";
/** How many lines of the mock hold one prompt. */
const ROUND = 17;

const FIELD = ".conversation .talk textarea";
const LINE = ".conversation .talk .why";
const SEND = ".conversation .talk button[type=submit]";
const ON_THE_WAY = ".conversation .on-the-way article";
const DIALOG = ".over-talk dialog";

/** A mock whose conversations hold `lines` lines, and the conversation of the session open in a tab. */
async function within(lines: number, body: (running: Server, tab: Tab) => Promise<void>): Promise<void> {
  const running = await mock(LOG, undefined, ["--transcripts", String(lines)]);
  try {
    await running.release?.(RELEASED);
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 800);
      await tab.goto(opening(`transcript/${SESSION}`, await running.code()));
      await tab.wait(".conversation .talk");
      await body(running, tab);
      assert.deepEqual(tab.refused(), [], "the page asked another origin");
      assert.deepEqual(tab.violations(), [], "the page broke its policy");
      assert.deepEqual(browser.leaks(), [], "a request reached the network past the loopback");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

/** The commands that the page sent. */
const commands = (tab: Tab): string[] => tab.requests().filter((sent: Sent) => sent.method === "POST" && !sent.target.endsWith("/v1/open")).map((sent) => new URL(sent.target).pathname);

/** Writes a text into the field, as a paste does. */
async function writes(tab: Tab, text: string): Promise<void> {
  await tab.click(FIELD);
  await tab.run(`{ const field = document.querySelector(${JSON.stringify(FIELD)}); field.value = ${JSON.stringify(text)}; field.dispatchEvent(new Event("input", { bubbles: true })); null }`);
  await tab.wait(`${SEND}:not([aria-disabled])`);
}
const written = (tab: Tab): Promise<string> => tab.run(`document.querySelector(${JSON.stringify(FIELD)}).value`);
const says = (tab: Tab, selector: string, words: string): Promise<void> => tab.waitFor(([selector, words]) => [...document.querySelectorAll(selector!)].some((one) => one.textContent?.trim() === words), [selector, words]);

/** Presses a control until its command is answered: it takes no press in the first half second, and says so. */
async function meant(tab: Tab, path: string, press: () => Promise<void>): Promise<void> {
  const answered = (): Promise<number> => tab.run(`performance.getEntriesByType("resource").filter((one) => one.name.endsWith(${JSON.stringify(path)})).length`);
  const before = await answered();
  do {
    await press();
    await tab.waitFor(([path, before]) => document.querySelector(".send > [role]") !== null || performance.getEntriesByType("resource").filter((one) => one.name.endsWith(String(path))).length > Number(before), [path, before]);
  } while ((await answered()) === before);
}

test("Enter sends a prompt of several lines once, a refusal gives the words back with its reason, and the keys of the field are its own", async () => {
  await within(60, async (_running, tab) => {
    await tab.wait(FIELD);
    await tab.click(FIELD);
    for (const key of ["a", "Shift+Enter", "b"]) await tab.press(key);
    assert.equal(await written(tab), "a\nb", "Shift and Enter begin a line");
    assert.deepEqual(commands(tab), []);
    const scrolled = await tab.run<number>("scrollY");
    await tab.press("Home");
    assert.equal(await tab.run<number>("scrollY"), scrolled, "Home moves in the field, and not the page");
    await tab.wait(`${SEND}:not([aria-disabled])`);
    // Enter that is held is one press.
    await meant(tab, "/prompt", async () => {
      await tab.key("down", "Enter");
      await tab.key("down", "Enter");
      await tab.key("up", "Enter");
    });
    await says(tab, LINE, `Not sent. ${OFF}`);
    assert.equal(await written(tab), "a\nb");
    assert.deepEqual(commands(tab), [`/v1/sessions/${SESSION}/prompt`]);
    assert.equal((await tab.focused()).name, "Prompt", "the field keeps the focus");
    assert.deepEqual(await tab.texts(ON_THE_WAY), []);
    // By the button as well.
    await meant(tab, "/prompt", () => tab.click(SEND));
    await says(tab, LINE, `Not sent. ${OFF}`);
    assert.equal(commands(tab).length, 2);
  });
});

test("a prompt that was sent stands after the last line until the conversation holds it, and then once", async () => {
  const rounds = 5;
  await within(ROUND * rounds, async (running, tab) => {
    const page = (await running.ask(`/v1/transcripts/${SESSION}?limit=50`)) as TranscriptPage;
    const next = "Count the invoices once more.\nThen say which one is late.";
    // The daemon takes the prompt.
    await tab.run(`{
      const ok = Object.getOwnPropertyDescriptor(Response.prototype, "ok").get, json = Response.prototype.json, parse = JSON.parse;
      const prompt = (answer) => answer.url.endsWith("/prompt");
      Object.defineProperty(Response.prototype, "ok", { get() { return prompt(this) || ok.call(this); } });
      Response.prototype.json = async function () { const body = await json.call(this); return prompt(this) ? { command: "c", event: "e", cursor: "m1.ab.9" } : body; };
      // The lines of the mock are older than its log, so those that come are moved up to the time of its daemon. The
      // words of the next round are those of the prompt.
      JSON.parse = (text, ...rest) => {
        const value = parse(text, ...rest);
        for (const item of value?.items ?? []) {
          if (item.at) item.at = new Date(Date.parse(item.at) + ${Date.parse(page.at) - Date.parse(page.items.filter((item) => item.at != null).at(-1)!.at!)}).toISOString();
          if (item.by === "person" && item.content.text?.text.startsWith("Round ${rounds + 1}:")) item.content.text = { text: ${JSON.stringify(next)}, bytes: ${next.length}, cut: false, masked: 0 };
        }
        return value;
      };
      null
    }`);
    await writes(tab, next);
    await meant(tab, "/prompt", () => tab.press("Enter"));
    await tab.wait(`${ON_THE_WAY}[data-sent=sent]`);
    assert.equal(await written(tab), "");
    const [row] = await tab.texts(ON_THE_WAY);
    assert.ok(row!.includes(next) && row!.includes("Sent.") && row!.includes("It stands here until the conversation holds it."), row);
    await running.tell!("append 1");
    await tab.waitFor((selector) => document.querySelector(selector) === null, ON_THE_WAY);
    const holds = await tab.run<number>(`[...document.querySelectorAll(".conversation .text > p")].filter((one) => one.textContent === ${JSON.stringify(next)}).length`);
    assert.equal(holds, 1);
  });
});

test("a stop asks first, an interrupt does not, and the refusal of each is said over the field", async () => {
  await within(20, async (_running, tab) => {
    const [interrupt, stop] = [".conversation .steers .send > button", ".conversation .steers > button"];
    const became = ".conversation .talk .became > span";
    await tab.click(stop);
    await tab.wait(`${DIALOG}[open]`);
    assert.deepEqual(await tab.texts(`${DIALOG} > p:first-of-type`), ["Stop this session, with the processes that it started? A stop cannot be undone."]);
    await tab.press("Escape");
    await tab.waitFor((selector) => document.querySelector(selector) === null, DIALOG);
    assert.match((await tab.focused()).name, /^Stop /, "the focus goes back to the button");
    assert.deepEqual(commands(tab), []);
    await tab.click(stop);
    const yes = `${DIALOG} .send > button`;
    await tab.wait(`${yes}:not([aria-disabled])`);
    await meant(tab, "/stop", () => tab.click(yes));
    await says(tab, became, `Not stopped. ${OFF}`);
    await meant(tab, "/interrupt", () => tab.click(interrupt));
    await says(tab, became, `Not interrupted. ${OFF}`);
    assert.deepEqual(commands(tab), [`/v1/sessions/${SESSION}/stop`, `/v1/sessions/${SESSION}/interrupt`]);
  });
});

test("the field and what stands over it hold their contrast and stay in the window of a phone, and a reader finds each by its name", async () => {
  await within(60, async (_running, tab) => {
    await writes(tab, "A prompt of one word that is longer than the window: " + "x".repeat(200));
    await meant(tab, "/prompt", () => tab.press("Enter"));
    await says(tab, LINE, `Not sent. ${OFF}`);
    for (const width of [1280, 360, 320]) {
      await tab.size(width, 700);
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `${width} pixels, ${scheme}`);
      }
      assert.deepEqual(await tab.overflow(".conversation .foot", ".talk .send button"), [], `${width} pixels`);
      const inSight = await tab.run<boolean>(`[${JSON.stringify(FIELD)}, ${JSON.stringify(SEND)}].every((one) => { const box = document.querySelector(one).getBoundingClientRect(); return box.top >= 0 && box.bottom <= innerHeight && box.left >= 0 && box.right <= innerWidth; })`);
      assert.ok(inSight, `the field and its button at ${width} pixels`);
      const pictures = process.env.HIVE_PICTURES;
      if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/talk-${width}.png`);
    }
    const tree = await tab.aria(".conversation .talk");
    for (const name of ['textbox "Prompt"', 'button "Send"', 'button "Interrupt ', 'button "Stop ']) assert.ok(tree.includes(name), tree);
  });
});
