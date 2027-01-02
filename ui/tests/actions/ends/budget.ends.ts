// The browser flows of the budgets at the foot of Spend, run by `just ui-ends <engine>` against the server of the flows
// (`../../kit/ends/servers.ts`). The mock serves neither the list of the caps nor the command that sets one, and the page
// first says so. Then a stand-in in the page answers the two, and the events of the commands that set one: it keeps the caps
// that the page sets and lists them. So the flow holds what the person does, what the page sends for it and what the page shows after it. What it says of each
// refusal is held by `../budget.test.ts`.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { BudgetBody, CapPage } from "../../../src/api/generated.ts";
import { NOT_YET } from "../../../src/tabs/cockpit/actions/budget/budgets.ts";
import { ACCOUNT_HOLDS_NONE, GOES_ON, IN_SHADOW } from "../../../src/tabs/cockpit/actions/budget/says.ts";
import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening, server } from "../../kit/ends/servers.ts";

const LOG = "ep-7";
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The first two checkpoints of the log at which something ran, by the events before each. */
const [RAN, LATER] = (JSON.parse(readFileSync(new URL(`../../../../crates/hive-testkit/logs/${LOG}/views.json`, import.meta.url), "utf8")) as { checkpoints: { after: number }[] }).checkpoints
  .map(({ after }) => after)
  .filter((after) => after > 0) as [number, number];

const PART = ".cockpit .panel.spend .budgets";
const DIALOG = "dialog.budget";
const SEND = `${DIALOG} .send > button`;
const AMOUNT = `${DIALOG} input`;
const PLACE = `${DIALOG} label:nth-of-type(2) + select`;

/** The commands that the page sent. */
const commands = (tab: Tab): string[] =>
  tab
    .requests()
    .filter((sent: Sent) => sent.method === "POST" && !sent.target.endsWith("/v1/open"))
    .map((sent) => new URL(sent.target).pathname);

/** What the stand-in keeps in the page. */
type Stand = Window & { caps: CapPage; bodies: BudgetBody[]; events: unknown[] };
const bodies = (tab: Tab): Promise<BudgetBody[]> => tab.run<BudgetBody[]>("globalThis.bodies");

/** From here on the page reads its caps and has them set by a stand-in for the daemon. */
function stands(tab: Tab): Promise<unknown> {
  return tab.run((at) => {
    const page = globalThis as unknown as Stand;
    const event = "019af463-8f9b-7007-8203-040506070804";
    page.bodies = [];
    page.events = [];
    page.caps = { at, level: "shadow", items: [], left_out: 0, unweighed: [] } as unknown as CapPage;
    const write = JSON.stringify;
    JSON.stringify = (value: unknown, ...rest: unknown[]) => {
      if (value !== null && typeof value === "object" && "cap" in value && "place" in value) page.bodies.push(structuredClone(value) as BudgetBody);
      return write(value, ...(rest as []));
    };
    const json = Response.prototype.json;
    const sets = (url: string): boolean => new URL(url).pathname === "/v1/events" && new URL(url).searchParams.get("kind") === "budget.set";
    const mine = (url: string): boolean => ["/v1/caps", "/v1/budgets"].includes(new URL(url).pathname) || sets(url);
    for (const [name, value] of [["ok", true], ["status", 200]] as const) {
      const own = Object.getOwnPropertyDescriptor(Response.prototype, name)!.get!;
      Object.defineProperty(Response.prototype, name, { configurable: true, get(this: Response) { return mine(this.url) ? value : own.call(this); } });
    }
    Response.prototype.json = async function () {
      if (!mine(this.url)) return json.call(this);
      if (sets(this.url)) return { at, items: structuredClone(page.events), next: null };
      if (this.url.endsWith("/v1/budgets")) {
        const { place, cap } = page.bodies.at(-1)!;
        const others = page.caps.items.filter((one) => write(one.place) !== write(place));
        const figures = { span: null, spent: { money: 1_250_000, unpriced: 0 }, estimate: 0, unpriced_models: [], held: null, left: Math.max(0, (cap ?? 0) - 1_250_000) };
        const set = { event: event.slice(0, -2) + String(10 + page.bodies.length), at, by: event };
        page.caps.items = cap === null ? others : [{ place, counts_as: null, cap, unit: "money", per: place.kind === "run" ? "run" : "day", stands: { kind: "command" }, set, reached: null, figures } as unknown as CapPage["items"][number], ...others];
        page.events.push({ state: "read", event: { id: set.event, at, kind: "budget.set", run: null, data: { budget: place, cap } } });
        return { event: set.event, binds: [], unweighed: [] };
      }
      return structuredClone(page.caps);
    };
  }, "2026-12-22T09:00:00.000Z");
}

/** Opens another place of the page, as a link in it does. */
const goes = (tab: Tab, to: string): Promise<unknown> =>
  tab.run((to) => {
    history.pushState(null, "", to);
    window.dispatchEvent(new PopStateEvent("popstate"));
  }, to);

/** Writes the amount into its field, as a paste does. */
const writes = (tab: Tab, text: string): Promise<unknown> =>
  tab.run(([at, text]) => {
    const field = document.querySelector<HTMLInputElement>(at)!;
    field.value = text;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  }, [AMOUNT, text] as const);

const chooses = (tab: Tab, at: string, value: string): Promise<unknown> =>
  tab.run(([at, value]) => {
    const field = document.querySelector<HTMLSelectElement>(at)!;
    field.value = value;
    field.dispatchEvent(new Event("change", { bubbles: true }));
  }, [at, value] as const);

const shows = (tab: Tab, at: string, words: string): Promise<void> => tab.waitFor(([at, words]) => [...document.querySelectorAll(at!)].some((one) => one.textContent!.replace(/\s+/g, " ").trim() === words), [at, words]);

/** Presses the control that sends until the form is gone: it takes no press in the first half second. */
async function meant(tab: Tab, press: () => Promise<void>): Promise<void> {
  await tab.wait(`${SEND}:not([aria-disabled=true])`);
  do {
    await press();
    await tab.waitFor((open) => document.querySelector(open) === null || document.querySelector(`${open} .send > [role=alert]`) !== null, DIALOG);
  } while ((await tab.texts(SEND)).length > 0);
}

test("the person sets a budget, changes it from the keyboard and takes it away, and the page says each amount back before it counts", async () => {
  const running = await server(LOG);
  try {
    await running.release?.(RAN);
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("cockpit", await running.code()));
      await shows(tab, `${PART} p`, NOT_YET);
      assert.equal(await tab.run(`document.querySelectorAll("${PART} button").length`), 0, "a daemon that lists no caps is offered no command");

      await stands(tab);
      const cockpit = await tab.address();
      await goes(tab, cockpit.replace("/cockpit", "/graph"));
      await tab.waitFor((part) => document.querySelector(part) === null, PART);
      await goes(tab, cockpit);
      await shows(tab, `${PART} p`, "No budget stands.");

      // A budget is set for a place that is chosen, with an amount that is said back whole.
      const opens = `${PART} button`;
      await tab.click(opens);
      await tab.wait(`${PLACE} option:nth-child(2)`);
      assert.equal((await tab.focused()).role, "paragraph", "the focus stands on the words that name the form");
      assert.equal(await tab.attribute(SEND, "aria-disabled"), "true", "nothing is sent without a place and an amount");
      const [project, name] = await tab.run<[string, string]>(`(() => { const one = document.querySelector("${PLACE} option:nth-child(2)"); return [one.value, one.textContent]; })()`);
      await chooses(tab, PLACE, project);
      const kind = `${DIALOG} label:nth-of-type(1) + select`;
      await chooses(tab, kind, "account");
      await shows(tab, `${DIALOG} > p`, ACCOUNT_HOLDS_NONE);
      await chooses(tab, kind, "project");
      await chooses(tab, PLACE, project);
      await writes(tab, "$250");
      await shows(tab, `${DIALOG} .back`, `The budget of the project ${name}: $250.00 on each day.`);
      for (const bare of ["250", "1,000usd", "250eur", "0.0000001usd"]) {
        await writes(tab, bare);
        await tab.wait(`${SEND}[aria-disabled=true]`);
        assert.deepEqual(await tab.texts(`${DIALOG} .back`), [""], `${bare} is no amount that is said back`);
        assert.notEqual((await tab.texts(`${DIALOG} .why`))[0], "", `${bare} is refused in words`);
      }
      await writes(tab, "250.5usd");
      await shows(tab, `${DIALOG} .back`, `The budget of the project ${name}: $250.50 on each day.`);
      const openly = await tab.texts(`${DIALOG} > p`);
      assert.equal(openly[1], IN_SHADOW, "what the router does with a budget stands ahead of everything that is asked");
      assert.ok(openly.includes(GOES_ON), "the form says that a cap is no promise");
      await tab.click(`${DIALOG} summary`);
      assert.deepEqual(await tab.contrast(), [], "the form holds its contrast");
      const pictures = process.env.HIVE_PICTURES;
      if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/budget-form.png`);
      assert.deepEqual(commands(tab), [], "nothing was sent until now");
      await meant(tab, () => tab.click(SEND));
      await shows(tab, `${PART} [role=status] p`, `$250.50 on each day is the cap of the project ${name} now.`);
      assert.deepEqual((await tab.texts(`${PART} [role=status] p`)).slice(1), [IN_SHADOW, GOES_ON], "what a budget does in shadow is said after it was set");
      const place = { kind: "project", project };
      assert.deepEqual(await bodies(tab), [{ place, cap: 250_500_000, unit: "money" }]);
      await tab.wait(`${PART} tbody`);
      assert.deepEqual(await tab.texts(`${PART} .caps > p`), [IN_SHADOW], "it stands over the caps");
      assert.deepEqual(await tab.texts(`${PART} tbody tr:first-child > *`), [`project ${name}`, "$250.50 a day", "$1.25", "$249.25"]);
      if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/budget-list.png`);

      // It is changed from the keyboard, and the amount that stands is in the field.
      const change = `${PART} tbody button:nth-of-type(1)`;
      await tab.focus(change);
      await tab.press("Enter");
      await tab.wait(AMOUNT);
      assert.equal(await tab.run((at) => document.querySelector<HTMLInputElement>(at)!.value, AMOUNT), "250.50usd");
      await tab.press("Escape");
      await tab.waitFor((open) => document.querySelector(open) === null, DIALOG);
      assert.equal((await tab.focused()).name, `Change the budget of the project ${name}`, "the focus goes back to the button");
      assert.equal(commands(tab).length, 1, "Escape sends nothing");
      await tab.press("Enter");
      await tab.wait(AMOUNT);
      await tab.focus(AMOUNT);
      await tab.run((at) => document.querySelector<HTMLInputElement>(at)!.select(), AMOUNT);
      for (const key of "300usd") await tab.press(key);
      for (let step = 0; step < 8 && (await tab.focused()).name !== "Set it"; step += 1) await tab.press("Tab");
      assert.equal((await tab.focused()).name, "Set it");
      await meant(tab, () => tab.press("Enter"));
      await shows(tab, `${PART} tbody td:nth-child(2)`, "$300.00 a day");

      // A budget that another command changed while the form stood open is read anew first.
      await tab.click(change);
      await tab.wait(AMOUNT);
      await tab.focus(SEND);
      await tab.run(() => { (globalThis as unknown as Stand).caps.items[0]!.set!.event = "019af463-8f9b-7007-8203-040506070899"; }, null);
      await running.release?.(LATER);

      // At the width of a phone what is open and what is listed stay within the window, in both schemes.
      await tab.size(320, 800);
      assert.deepEqual(await tab.overflow(DIALOG, `${DIALOG} button`), []);
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `every text holds its contrast in the ${scheme} scheme`);
      }
      const anew = `${DIALOG} > button:nth-of-type(2)`;
      await tab.waitFor((at) => document.querySelector(at)?.textContent === "Read it as it is now", anew);
      assert.equal((await tab.texts(SEND)).length, 0, "nothing is sent before it was read anew");
      await tab.waitFor((at) => document.activeElement === document.querySelector(at), `${DIALOG} .stands`);
      await tab.focus(anew);
      await tab.press("Enter");
      await tab.wait(SEND);
      await tab.waitFor((at) => document.activeElement === document.querySelector(at), `${DIALOG} .stands`);

      await tab.press("Escape");
      await tab.waitFor((open) => document.querySelector(open) === null, DIALOG);
      assert.deepEqual(await tab.overflow(PART, `${PART} button`), []);

      // Sums of four digits, and one beside requests of unknown cost: on a phone the cells stand under each other, within the
      // panel, and on a wide screen beside each other.
      await tab.run(() => {
        const { items } = (globalThis as unknown as Stand).caps;
        const one = items[0]!;
        const spent = { money: 1_229_129_999, unpriced: 1_234 };
        const figures = { ...one.figures!, spent, left: 8_270_870_001, estimate: 1_500_000_000, unpriced_models: [{ model: "model-of-a-test", by: null }], held: { money: 1_015_000_000, since: one.set!.at } };
        const more = { cap: 12_500_000_000, set: null, stands: { kind: "project_file", file: "media/.hive/project.toml" }, figures };
        items.push({ ...one, cap: 1_500_000_000, set: null, stands: more.stands, figures: { ...one.figures!, left: 1_498_750_000 } } as typeof one, { ...one, ...more } as typeof one, { ...one, place: { kind: "account", account: one.set!.by }, set: null, stands: { kind: "accounts_file", file: "accounts.toml" } } as typeof one);
      }, null);
      await tab.click(change);
      await tab.wait(`${PART} tbody:nth-of-type(3)`);
      await tab.press("Escape");
      await tab.waitFor((open) => document.querySelector(open) === null, DIALOG);
      assert.deepEqual(await tab.texts(`${PART} .caps > p`), [IN_SHADOW, ACCOUNT_HOLDS_NONE], "each place that stands there has its words");
      const cells = `${PART} tbody:nth-of-type(3) tr:first-child > *`;
      assert.deepEqual((await tab.texts(cells)).slice(1), ["$12500.00 a day", "at least $1229.12 (1234 requests of unknown cost)", "at most $8270.87"]);
      for (const width of [320, 360, 1280]) {
        await tab.size(width, 800);
        assert.deepEqual(await tab.overflow(PART, `${PART} button`), [], `at ${width} px`);
        const tops = await tab.run<number[]>(`[...document.querySelectorAll("${cells}")].map((one) => Math.round(one.getBoundingClientRect().top))`);
        assert.equal(new Set(tops).size, width < 1000 ? 4 : 1, `the cells at ${width} px: ${tops}`);
        for (const scheme of ["light", "dark"] as const) {
          await tab.scheme(scheme);
          assert.deepEqual(await tab.contrast(), [], `every text holds its contrast in the ${scheme} scheme at ${width} px`);
        }
        if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/budget-list-${width}.png`);
      }
      await tab.run(() => { (globalThis as unknown as Stand).caps.items.length = 1; }, null);

      // A cap that appears ahead of it leaves its button in its place, so the focus goes back there.
      const account = "019af463-8f9b-7009-8203-040506070877";
      const away = (of: string): string => `${PART} button[aria-label^="Take away the budget of the ${of}"]`;
      await tab.run((account) => {
        const { items } = (globalThis as unknown as Stand).caps;
        const one = items[0]!;
        items.unshift({ ...one, place: { kind: "run", run: account }, per: "run" } as typeof one);
        items.push({ ...one, place: { kind: "account", account } } as typeof one);
      }, account);
      await tab.focus(change);
      await tab.press("Enter");
      await tab.wait(away("run"));
      await tab.press("Escape");
      await tab.waitFor((open) => document.querySelector(open) === null, DIALOG);
      assert.equal((await tab.focused()).name, `Change the budget of the project ${name}`);
      await tab.run(() => void (globalThis as unknown as Stand).caps.items.shift(), null);

      // It is taken away, which the form asks for in words of its own. Another command came right before, which is said.
      await tab.run(() => {
        const page = globalThis as unknown as Stand;
        page.events.push({ state: "read", event: { id: "019af463-8f9b-7007-8203-040506070898", at: page.caps.at, kind: "budget.set", run: null, data: { budget: page.caps.items[0]!.place, cap: 90_000_000 } } });
      }, null);
      await tab.click(away("project"));
      await tab.wait(SEND);
      assert.deepEqual(await tab.texts(SEND), ["Take it away"]);
      assert.equal((await tab.texts(AMOUNT)).length, 0);
      await meant(tab, () => tab.click(SEND));
      await shows(tab, `${PART} [role=status] p`, `The budget of the project ${name} is taken away.`);
      await shows(tab, `${PART} [role=status] p`, "Another command came right before this one and had set the cap to $90.00. This one has taken its place.");
      // Its row goes, and the focus stands on the next one. With the last row it goes to the heading.
      const holds = (at: string): Promise<void> => tab.waitFor((at) => document.activeElement === document.querySelector(at), at);
      await tab.waitFor((at) => document.querySelectorAll(at).length === 1, `${PART} tbody`);
      await holds(`${PART} tbody th`);
      await tab.click(away("account"));
      await tab.wait(SEND);
      await meant(tab, () => tab.click(SEND));
      await shows(tab, `${PART} p`, "No budget stands.");
      await holds(`${PART} h3`);
      const sent = [250_500_000, 300_000_000, null].map((cap) => ({ place, cap, unit: "money" }));
      assert.deepEqual(await bodies(tab), [...sent, { place: { kind: "account", account }, cap: null, unit: "money" }]);
      assert.deepEqual(commands(tab), Array.from({ length: 4 }, () => "/v1/budgets"));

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
