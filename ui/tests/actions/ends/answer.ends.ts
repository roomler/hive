// The browser flows of an answer to an item of the inbox and of putting one aside in the Cockpit,
// run by `just ui-ends <engine>` against the server of the flows (`../../kit/ends/servers.ts`), on a
// sample run with items that wait. The server takes the commands of the inbox, so the flow holds
// what the person does, what the page sends for it and that the page says that it was taken. What the
// page says of a refusal and of an answer that came first is held by `../answer.test.ts`.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import type { InboxItemViewPage } from "../../../src/api/generated.ts";
import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening, server } from "../../kit/ends/servers.ts";
import { MAY_BE_LATE } from "../../../src/tabs/cockpit/actions/answer.ts";
import { TELLS } from "../../../src/tabs/cockpit/actions/late.ts";
import { CONFLICT } from "../../../src/tabs/cockpit/actions/steer.ts";

/** The golden log of a run with an item that waits, with options, at a checkpoint. */
const LOG = "export-214";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The checkpoints of the log, by the events before each. */
function checkpoints(): number[] {
  const root = fileURLToPath(new URL("../../../..", import.meta.url));
  const views = JSON.parse(readFileSync(join(root, "crates", "hive-testkit", "logs", LOG, "views.json"), "utf8")) as { checkpoints: { after: number }[] };
  return views.checkpoints.map((checkpoint) => checkpoint.after);
}

/** The commands that the page sent. */
function commands(tab: Tab): Sent[] {
  return tab.requests().filter((sent) => sent.method === "POST" && !sent.target.endsWith("/v1/open"));
}

/** The page while nothing is open. */
const CLOSED = ".cockpit:not(:has(dialog))";

/** The item that is open. */
const OPEN = ".cockpit .panel.needs > .became-of > dialog.item";

/** The button that answers with an option. */
const option = (number: number): string => `${OPEN} .options > li:nth-child(${number}) .send > button`;

/** Presses the control that has the focus or stands under the pointer, once `control` takes a press, until
 * it takes it. It takes none in the first half second of what opened, and says so, and what is open closes
 * on the press that it takes. */
async function meant(tab: Tab, control: string, press: () => Promise<void>): Promise<void> {
  await tab.wait(`${control}:not([aria-disabled=true])`);
  do {
    await press();
    await tab.wait(`${CLOSED}, ${OPEN} .send > [role=alert]`);
  } while ((await tab.texts(`${OPEN} .send > button`)).length > 0);
}

/** Scrolls the open item from its top to its end, in steps that leave no line out, and rests at each. `short`
 * ends where the last of what is read stands behind the foot of the dialog. It gives how many pixels of
 * the last line the foot hides then, by where both stand, whatever the fonts of the system are. */
async function reads(tab: Tab, short = false): Promise<number> {
  return tab.run(async ([open, short]) => {
    const body = document.querySelector(open)!;
    const rests = () => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 400)));
    const hides = () => [...body.querySelectorAll(":is(.words > p, .cut, .missing)")].at(-1)!.getBoundingClientRect().bottom - body.getBoundingClientRect().bottom;
    const end = short ? hides() + body.scrollTop - 4 : body.scrollHeight - body.clientHeight;
    for (let top = 0; top < end; top += Math.max(12, body.clientHeight - 48)) { body.scrollTop = top; await rests(); }
    body.scrollTop = end;
    await rests();
    return hides();
  }, [`${OPEN} > .body`, short]);
}

/** The item that waits. `leaves` takes it from every later read of the inbox and lets the log go on, so that
 * the page reads again. `turns` lets the log go on by a few events, and has the item in every later read of
 * the inbox in another state, answered with `answer` where it names one, until the session has that answer. One
 * that the daemon then takes from the page stands in its place. `now` gives the daemon's time. */
interface Waits {
  id: string;
  number: number;
  options: number;
  leaves: () => Promise<void>;
  turns: (state: string, answer?: object) => Promise<void>;
  now: () => Promise<number>;
}

/** What `turns` leaves in the page, as far as a flow changes it there. */
interface Turned {
  turned: { answer: { went: { kind: string; event?: string } } };
}

/** Runs `then` on the Cockpit with an item that waits, where every read of it says of it what `words`
 * says, a script that changes `item`. */
async function onItem(words: string, then: (tab: Tab, item: Waits) => Promise<void>): Promise<void> {
  const running = await server(LOG);
  try {
    let found: InboxItemViewPage["items"][number] | undefined;
    const later = checkpoints();
    const read = async (): Promise<InboxItemViewPage> => (await running.ask("/v1/inbox")) as InboxItemViewPage;
    let after = 0;
    while (later.length > 0) {
      after = later.shift()!;
      await running.release?.(after);
      const inbox = await read();
      found = inbox.items.find((item) => item.options.length > 1 && item.way.kind !== "attach");
      if (found !== undefined) break;
    }
    assert.ok(found !== undefined, `${LOG} holds an item with options`);

    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("cockpit", await running.code()));
      await tab.wait(`${rowOf(found.item)} > button`);
      // What each answer chose and until when an item is put aside, as the page writes it.
      await tab.run(`{
        const write = JSON.stringify;
        globalThis.bodies = [];
        JSON.stringify = (value, ...rest) => { if (value !== null && typeof value === "object" && ("choice" in value || "until" in value)) globalThis.bodies.push(value.choice ?? value.until ?? value.text); return write(value, ...rest); };
        null
      }`);
      if (words !== "") {
        await tab.run(`{
          const json = Response.prototype.json, text = Response.prototype.text;
          const other = (body, url) => { if (globalThis.turned?.answer && url.endsWith("/answer") && typeof body?.event === "string") Object.assign(globalThis.turned.answer, { event: body.event, choice: globalThis.bodies.at(-1) }); if (Array.isArray(body?.items)) body.items = body.items.filter((one) => one.item !== globalThis.left); if (globalThis.turned && !["reached", "earlier", "gone"].includes(globalThis.turned.answer?.went?.kind) && new URL(url).pathname === "/v1/inbox") body.items.unshift(structuredClone(globalThis.turned)); const item = body?.item; if (item?.said) { ${words} } return body; };
          Response.prototype.json = async function () { return other(await json.call(this), this.url); };
          Response.prototype.text = async function () { const body = await text.call(this); try { return JSON.stringify(other(JSON.parse(body), this.url)); } catch { return body; } };
          null
        }`);
      }
      const { item } = found;
      const leaves = async (): Promise<void> => {
        await tab.run((left) => { Object.assign(globalThis, { left }); }, item);
        assert.ok(later.length > 0, "the log goes on after the item was raised");
        for (const after of later.splice(0)) await running.release?.(after);
      };
      const turned = found;
      const turns = async (state: string, answer: object | null = state === "taken" ? BY_RULE : null): Promise<void> => {
        await tab.run((turned) => { Object.assign(globalThis, { turned }); }, { ...turned, state, answer });
        await tab.run((left) => { Object.assign(globalThis, { left }); }, item);
        after += 7;
        assert.ok(after < later[0]!, "the log goes on after the item was raised");
        await running.release?.(after);
      };
      await then(tab, { id: item, number: found.number, options: found.options.length, leaves, turns, now: async () => Date.parse((await read()).at) });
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

/** The answer of a standing rule, which the person may overturn. */
const BY_RULE = { event: "019af463-8f9b-7961-8203-040506070899", by: { kind: "rule", rule: "take-recommended" }, at: "2026-01-01T00:00:00Z", choice: 0 };

const rowOf = (item: string): string => `.cockpit .panel.needs li[data-id="${item}"] .answer`;
const says = (tab: Tab, text: string): Promise<unknown> => tab.waitFor((want) => [...document.querySelectorAll(".cockpit .panel.needs .answer > .became")].some((one) => one.textContent === want), text);
const sentOf = (tab: Tab): string[] => commands(tab).map((sent) => new URL(sent.target).pathname);

/** A permission whose command has `lines` lines and ends with one that says what it does. */
const permission = (lines: number): string => `
  item.kind = { kind: "permission", request: "019af463-8f9b-7961-8203-040506070809" };
  item.recommended = null;
  item.answer = null;
  item.options = [item.options[0], item.options[1]];
  item.said = { question: { text: "echo one line of a long command\\n".repeat(${lines}) + "rm -rf build", cut: false }, options: [["allow", "The call runs."], ["deny", "The call does not run."]].map(([text, then]) => ({ text: { text, cut: false }, then: { text: then, cut: false } })), answer: null };
`;

test("the person answers an item with an option and in words, and puts it aside, from the keyboard and the mouse", async () => {
  await onItem("", async (tab, item) => {
    const row = rowOf(item.id);
    const button = (n: number): string => `${row} > button:nth-of-type(${n})`;

    // The item opens with the focus on the words that name it, on which no key does anything, and Esc
    // closes it and sends nothing.
    await tab.click(button(1));
    await tab.wait(`${OPEN} .options li`);
    const first = await tab.focused();
    assert.equal(first.role, "paragraph", "the words that name the item");
    const who = (await tab.attribute(OPEN, "aria-label"))!;
    assert.match(who, new RegExp(`^Answer item ${item.number} of .+`), "the dialog names the item by its number");
    assert.deepEqual(await tab.texts(`${OPEN} .of`), [`Answer item ${item.number}`]);
    assert.equal((await tab.texts(`${OPEN} .options .send > button`)).length, item.options, "each option has its button");
    assert.deepEqual(await tab.contrast(), [], "the options hold their contrast");
    await tab.press("Escape");
    await tab.wait(CLOSED);
    const back = await tab.focused();
    assert.equal(`${back.role} ${back.name}`, `button ${who.replace(`item ${item.number}`, "the item")}`, "the focus goes back to the button that opened it");
    assert.deepEqual(commands(tab), []);

    // Enter that is held opens it once, and answers nothing.
    for (let repeat = 0; repeat < 12; repeat += 1) await tab.key("down", "Enter");
    await tab.wait(`${OPEN} .options li`);
    await tab.key("up", "Enter");
    const still = await tab.focused();
    assert.equal(still.role, "paragraph", "a key that is held leaves the item open");
    assert.deepEqual(commands(tab), []);

    // Tab goes round every control, the second time as the first.
    const round = async (): Promise<string[]> => {
      const names: string[] = [];
      for (let step = 0; step < item.options + 12 && names.at(-1) !== "Close"; step += 1) {
        await tab.press("Tab");
        names.push((await tab.focused()).name);
      }
      return names.filter((name) => /^(Answer \d+|Send|Close)$/.test(name));
    };
    const controls = [...Array.from({ length: item.options }, (_, place) => `Answer ${place + 1}`), "Send", "Close"];
    assert.deepEqual(await round(), controls);
    assert.deepEqual(await round(), controls, "the round after the last control reaches every option again");

    // From the keyboard: Enter on the second option answers.
    for (let step = 0; step < 12 && (await tab.focused()).name !== "Answer 2"; step += 1) await tab.press("Tab");
    const second = await tab.focused();
    assert.equal(second.name, "Answer 2");
    await meant(tab, option(2), () => tab.press("Enter"));
    await says(tab, "The answer is sent.");
    const told = await tab.texts(".cockpit .panel.needs .became-of > [role=status]");
    assert.equal(told[0], `${who.replace("Answer", "Answer to")}: The answer is sent.`, "a reader of the screen is told, with the item that it was for");
    assert.deepEqual(sentOf(tab), [`/v1/inbox/${item.id}/answer`]);

    // Words of the person's own, which stand where an option is chosen, and are sent with their lines.
    const field = `${OPEN} .own textarea`;
    const written = (): Promise<string> => tab.run((field) => document.querySelector<HTMLTextAreaElement>(field)!.value, field);
    const opens = async (): Promise<void> => {
      await tab.click(button(1));
      await tab.wait(field);
    };
    await opens();
    await tab.click(field);
    await tab.press("n");
    await tab.press("o");
    await meant(tab, option(1), () => tab.click(option(1)));
    await says(tab, "The answer is sent. Your own words were not sent with it. They still stand in the field of the item.");
    await opens();
    assert.equal(await written(), "no", "no word is lost");
    // A number alone reads as an option, and Enter begins a line of the words.
    const own = `${OPEN} .own .send > button`;
    await tab.run((field) => document.querySelector<HTMLTextAreaElement>(field)!.select(), field);
    await tab.press("2");
    await tab.wait(`${OPEN} .own .why:not(:empty)`);
    await tab.waitFor((why) => /^A number alone reads as an option\./.test(document.querySelector(why)?.textContent ?? ""), `${OPEN} .own .why`);
    assert.equal(await tab.attribute(own, "aria-disabled"), "true");
    for (const key of ["Backspace", "n", "Enter", "o", "Tab"]) await tab.press(key);
    assert.equal((await tab.focused()).name, "Send");
    await meant(tab, own, () => tab.press("Enter"));
    await says(tab, "The answer is sent.");
    assert.equal(commands(tab).length, 3, "the words were sent");
    await opens();
    assert.equal(await written(), "", "the words that were taken are gone from the field");
    await tab.press("Escape");
    await tab.wait(CLOSED);

    // The times to put it aside for.
    await tab.click(button(2));
    const day = `${OPEN} .does:last-child .send > button`;
    await meant(tab, day, () => tab.click(day));
    await says(tab, "The item is put aside.");
    assert.deepEqual(sentOf(tab), ["answer", "answer", "answer", "defer"].map((what) => `/v1/inbox/${item.id}/${what}`));
    const [answer, choice, text, until] = await tab.run<[number, number, string, string]>("globalThis.bodies");
    assert.deepEqual([answer, choice, text], [1, 0, "n\no"]);
    const minutes = (Date.parse(until) - (await item.now())) / 60_000;
    assert.ok(Math.abs(minutes - 24 * 60) < 5, `it is put aside for a day, and not for ${minutes} minutes`);

    // At 320 pixels what is open stays within its window.
    await tab.size(320, 800);
    await opens();
    assert.deepEqual(await tab.overflow(OPEN, `${OPEN} button`), []);
    for (const scheme of ["light", "dark"] as const) {
      await tab.scheme(scheme);
      assert.deepEqual(await tab.contrast(), [], `every text holds its contrast in the ${scheme} scheme`);
    }
  });
});

test("a permission is allowed once each line of its command rested in sight, in a window of any size, and refused at once", async () => {
  await onItem(permission(16), async (tab, item) => {
    const row = rowOf(item.id);
    const sends = (): number => commands(tab).length;
    /** Where the top of each button that sends stands in the body of the dialog. */
    const places = (): Promise<number[]> =>
      tab.run((open) => { const body = document.querySelector(open)!; const top = body.getBoundingClientRect().top - body.scrollTop; return [...body.querySelectorAll(".send > button")].map((each) => Math.round(each.getBoundingClientRect().top - top)); }, `${OPEN} > .body`);
    /** Where the foot of the dialog begins. */
    const foot = (): Promise<number> => tab.run((foot) => document.querySelector(foot)!.getBoundingClientRect().top, `${OPEN} > .foot`);
    // The least ones are those of a page that is zoomed to 400 and to 300 percent.
    for (const [width, height] of [[320, 180], [427, 240], [390, 500], [1280, 300]] as const) {
      const at = `${width} by ${height}`;
      await tab.size(width, height);
      await tab.click(`${row} > button:nth-of-type(1)`);
      await tab.wait(option(1));
      const before = sends();
      const stood = await places();
      const footed = await foot();
      const shows = await tab.run((lines) => [...document.querySelectorAll(lines)].filter((one) => one.textContent !== "" && getComputedStyle(one).visibility === "visible").map((one) => one.className), `${OPEN} > .foot > p:not(.hidden)`);
      assert.deepEqual(shows, ["alarm more"], `the foot shows one sentence, over the room of the longest, ${at}`);
      // The keys reach the yes before the end of the command was in sight, and it sends nothing.
      for (let step = 0; step < 6 && (await tab.focused()).name !== "Answer 1"; step += 1) await tab.press("Tab");
      assert.equal((await tab.focused()).name, "Answer 1", at);
      await new Promise((done) => setTimeout(done, 700));
      await tab.press("Enter");
      assert.equal(await tab.attribute(option(1), "aria-disabled"), "true", at);
      assert.match((await tab.texts(`${OPEN} > .foot > .more`))[0]!, /^Not seen long enough: .+\. (Scroll (up|down) to it|Leave it in sight for a moment)\. A refusal need not wait\.$/, at);
      assert.equal(await tab.attribute(option(2), "aria-disabled"), null, `the refusal needs no reading, ${at}`);
      assert.equal(sends(), before, `nothing is sent before the end was in sight, ${at}`);

      // The focus brought the texts around the yes into sight, so the reading begins again at the top.
      await tab.run((body) => { document.querySelector(body)!.scrollTop = 0; }, `${OPEN} > .body`);
      await tab.size(width, height + 20);
      await tab.size(width, height);
      await tab.run("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(null))))");
      assert.ok((await reads(tab, true)) > 2, `the foot hides a part of the last line, ${at}`);
      assert.equal(await foot(), footed, `the foot does not move as it says that less is left, ${at}`);
      assert.equal(await tab.attribute(option(1), "aria-disabled"), "true", `the last line stands behind the foot, ${at}`);
      await reads(tab);
      await tab.wait(`${option(1)}:not([aria-disabled=true])`);
      assert.deepEqual(await places(), stood, `no button moves as the end comes into sight, ${at}`);
      assert.equal(await foot(), footed, `the foot does not move once nothing is left, ${at}`);

      // A new size of the window begins the reading again.
      await tab.size(width, height + 20);
      await tab.wait(`${option(1)}[aria-disabled=true]`);
      await tab.size(width, height);
      await reads(tab);
      await tab.run((yes) => document.querySelector<HTMLElement>(yes)!.focus(), option(1));
      await meant(tab, option(1), () => tab.press("Enter"));
      assert.equal(sends(), before + 1, at);
    }
    // The refusal goes at once, by its own place.
    await tab.size(320, 180);
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(option(2));
    await tab.run((no) => document.querySelector<HTMLElement>(no)!.focus(), option(2));
    await meant(tab, option(2), () => tab.press("Enter"));
    assert.deepEqual(await tab.run("globalThis.bodies"), [0, 0, 0, 0, 1]);
  });
});

test("what is open stands where its row moves in the list, a permission whose words were cut sends its refusal, and the focus goes to a named place as the row leaves", async () => {
  await onItem(`${permission(1)} item.said.question.cut = true;`, async (tab, item) => {
    const row = rowOf(item.id);
    const place = `.cockpit .needs li[data-id="${item.id}"]`;
    const stands = (): Promise<boolean> => tab.run((open) => { const dialog = document.querySelector(open); return dialog !== null && dialog.matches(":modal") && dialog.contains(document.activeElement); }, OPEN);
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(option(1));
    assert.deepEqual(await tab.texts(`${OPEN} .options .send > button`), ["Answer 2"], "the yes is offered nowhere");
    // The row moves in the list, as where the order of the inbox changes.
    await tab.run((at) => { const row = document.querySelector(at)!; const list = row.parentElement!; const next = row.nextSibling; row.remove(); list.insertBefore(row, next); }, place);
    assert.equal(await stands(), true);

    await meant(tab, option(1), () => tab.click(option(1)));
    await says(tab, "The answer is sent.");
    assert.deepEqual(await tab.run("globalThis.bodies"), [1], "the refusal by its own place, and not by that among those offered");
    // With the mouse, which gives a button no focus in every engine.
    await tab.click(`${row} > .became + button`);
    await tab.wait(`${row}:not(:has(.became))`);
    assert.match((await tab.focused()).name, /^Answer the item of /);
    // The row leaves with the focus in it.
    await item.leaves();
    await tab.wait(`.cockpit .panel.needs:not(:has(li[data-id="${item.id}"]))`);
    const focus = await tab.focused();
    assert.match(`${focus.role} ${focus.name}`, /^heading Needs you /);
  });
});

test("an item that was answered loses its buttons where it stands, says so, and the focus in them goes to the heading of the panel", async () => {
  await onItem("item.answer = null;", async (tab, item) => {
    const row = rowOf(item.id);
    const place = `.cockpit .panel.needs li[data-id="${item.id}"]`;
    const names = `${row} > button`;
    assert.deepEqual(await tab.texts(names), ["Answer", "Put aside"]);
    await tab.run((names) => document.querySelector<HTMLElement>(names)!.focus(), names);
    assert.match((await tab.focused()).name, /^Answer the item of /);
    await item.turns("answered");
    await tab.wait(`${place}:has(.answer > .gone)`);
    assert.deepEqual(await tab.texts(`${names}:not(.gone)`), []);
    assert.ok((await tab.texts(`${place} > .note`)).includes("answered"), "the row stands and says so");
    const focus = await tab.focused();
    assert.match(`${focus.role} ${focus.name}`, /^heading Needs you /);
    assert.deepEqual(commands(tab), []);
  });
});

test("an answered item whose session may wait takes a refusal in the place of a yes, and what is open follows how far the answer came with no event", async () => {
  // Every read of the item holds the answer of the list, as far as the flow lets it come.
  await onItem(`${permission(1)} if (globalThis.turned) { item.state = "answered"; item.answer = structuredClone(globalThis.turned.answer); }`, async (tab, item) => {
    const row = rowOf(item.id);
    const place = `.cockpit .panel.needs li[data-id="${item.id}"]`;
    const yes = { event: "019af463-8f9b-7961-8203-040506070898", by: { kind: "person", person: "019af463-8f9b-7961-8203-040506070897" }, at: new Date(await item.now()).toISOString(), choice: 0, went: { kind: "on_its_way" } };
    /** The answer comes as far as `word`, and no event says so. */
    const comes = (word: string): Promise<unknown> => tab.run((kind) => { (globalThis as unknown as Turned).turned.answer.went.kind = kind; }, word);
    const only = (words: string): Promise<unknown> => tab.waitFor(([of, want]) => document.querySelector(of)?.textContent === want, [`${OPEN} .only`, words] as const);
    await item.turns("answered", yes);
    await tab.waitFor((of) => [...document.querySelectorAll(of)].some((note) => note.textContent === "on its way to the session"), `${place} > .note`);
    assert.deepEqual(await tab.texts(`${row} > button:not(.gone)`), ["Answer", "Put aside"]);

    // It is open on the refusal alone, and says what its row learns while the focus stands.
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(`${OPEN} .options li`);
    assert.deepEqual(await tab.texts(`${OPEN} .send > button`), ["Answer 2"]);
    await only(`This item was answered with option 1: on its way to the session. Hive gives that answer to the session by itself while its request waits, so it is not offered again. ${MAY_BE_LATE}`);
    assert.deepEqual(await tab.contrast(), []);
    for (let step = 0; step < 12 && (await tab.focused()).name !== "Answer 2"; step += 1) await tab.press("Tab");
    await comes("not_reached");
    await only(`This item was answered with option 1: not in the session yet, and given again by itself. Hive gives that answer to the session by itself while its request waits, so it is not offered again. ${MAY_BE_LATE}`);
    assert.equal((await tab.focused()).name, "Answer 2");
    await comes("another_call");
    await only("This item was answered with option 1: not given, as the call that waits is not the one that this item shows. No yes goes to the call that waits, so it can only be refused here.");
    assert.equal((await tab.focused()).name, "Answer 2");

    // The server holds no such answer, so it refuses one that names it as the one that was read.
    await meant(tab, `${OPEN} .send > button`, () => tab.press("Enter"));
    await says(tab, `Not answered. ${CONFLICT}`);
    assert.deepEqual([sentOf(tab), await tab.run("globalThis.bodies")], [[`/v1/inbox/${item.id}/answer`], [1]]);

    // The answer arrives while the item is open: the list gives the item no more, with no event, and the item takes
    // no other answer from then on.
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(`${OPEN} .options li`);
    await comes("reached");
    await tab.waitFor((of) => document.querySelector(of)?.textContent === "This item was answered: the session was given it. It takes no other answer.", `${OPEN} > .foot > [role=status]`);
    await tab.wait(`.cockpit .panel.needs:not(:has(li[data-id="${item.id}"]))`);
    assert.equal(commands(tab).length, 1);
  });
});

test("a refusal that came after the session had the yes is told under the list once its item has left", async () => {
  await onItem(`${permission(1)} if (globalThis.turned) { item.state = "answered"; item.answer = structuredClone(globalThis.turned.answer); }`, async (tab, item) => {
    const row = rowOf(item.id);
    const yes = { event: "019af463-8f9b-7961-8203-040506070898", by: { kind: "person", person: "019af463-8f9b-7961-8203-040506070897" }, at: new Date(await item.now()).toISOString(), choice: 0, went: { kind: "on_its_way" } };
    await item.turns("answered", yes);
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(`${OPEN} .options li`);
    // The daemon of the flow holds no answer to the item, so the page's refusal goes to it as the first one.
    await tab.run(`{ const write = JSON.stringify; JSON.stringify = (value, ...rest) => write(value !== null && typeof value === "object" && "seen" in value ? { ...value, seen: null } : value, ...rest); null }`);
    await meant(tab, `${OPEN} .send > button`, () => tab.click(`${OPEN} .send > button`));
    await says(tab, `The answer is sent. ${TELLS}`);
    // It stands beside whatever else becomes of the item, and is not put away before it is known.
    assert.deepEqual(await tab.texts(`${row} > button:not(.gone)`), ["Answer", "Put aside"]);
    await tab.click(`${row} > button:nth-of-type(2)`);
    await meant(tab, `${OPEN} .does:nth-of-type(1) .send > button`, () => tab.click(`${OPEN} .does:nth-of-type(1) .send > button`));
    await says(tab, "The item is put aside.");
    await says(tab, `The answer is sent. ${TELLS}`);
    assert.deepEqual(await tab.texts(`${row} > button:not(.gone)`), ["Answer", "Put aside", "Put away"]);
    await tab.run((event) => { (globalThis as unknown as Turned).turned.answer.went = { kind: "earlier", event }; }, yes.event);
    const late = "The session had your yes before this refusal, and goes on by it.";
    // The row leaves, and the words stand at the foot of the panel as an alarm, until the person puts them away.
    await tab.wait(`.cockpit .panel.needs:not(:has(li[data-id="${item.id}"]))`);
    const line = ".cockpit .panel.needs .became-of li";
    await tab.wait(`${line} > .alarm`);
    const all = await tab.texts(`${line} > p`);
    assert.deepEqual([all.length, all.filter((one) => one.endsWith(late)).length, all.filter((one) => one.endsWith("The item is put aside.")).length], [2, 1, 1]);
    assert.deepEqual(await tab.contrast(), []);
    await tab.click(`${line}:has(> .alarm) > button`);
    await tab.wait(`.cockpit .panel.needs:has(.became-of li):not(:has(.became-of .alarm))`);
    assert.equal(commands(tab).length, 2);
  });
});

for (const [width, height] of [[1280, 1000], [360, 1200]] as const) {
  test(`no button of the session comes to where the answer to an item and putting it aside stood, at ${width} pixels`, async () => {
    await onItem("item.answer = null;", async (tab, item) => {
      await tab.size(width, height);
      const place = `.cockpit .panel.needs li[data-id="${item.id}"]`;
      /** Where the button with these words stands, in the page. */
      const box = (words: string): Promise<{ x: number; y: number }> =>
        tab.run(([buttons, words]) => { const { x, y } = [...document.querySelectorAll(buttons)].find((one) => one.textContent === words)!.getBoundingClientRect(); return { x: x + scrollX, y: y + scrollY }; }, [`${place} .steer > button`, words]);
      const places = async (): Promise<{ x: number; y: number }[]> => [await box("Answer"), await box("Put aside"), await box("Stop"), await box("Pause")];
      /** The places as seen from the first of them: a line that the row says above them moves all alike. */
      const from = (all: { x: number; y: number }[]): number[][] => all.map(({ x, y }) => [Math.round(x - all[0]!.x), Math.round(y - all[0]!.y)]);
      const open = await places();
      assert.ok(open[2]!.y > open[1]!.y, "the buttons of the session stand under those of its item");
      for (const state of ["answered", "open", "expired", "taken", "withdrawn"]) {
        await item.turns(state);
        const takes = state === "open" || state === "taken";
        await tab.wait(`${place}:has(.answer > ${takes ? "button:not(.gone)" : ".gone"})`);
        const now = await places();
        assert.deepEqual(from(now), from(open), state);
        for (const at of [2, 3]) assert.ok(now[at]!.y >= open[at]!.y - 1, `${state}: no button of the session moves up`);
        assert.equal((await tab.texts(`${place} .answer > button:not(.gone)`)).length, takes ? 2 : 0, state);
      }
      assert.deepEqual(commands(tab), []);
    });
  });
}

test("what became of an answer is put away once its item takes no other, and the focus goes to the heading of the panel", async () => {
  await onItem("null;", async (tab, item) => {
    const row = rowOf(item.id);
    const place = `.cockpit .panel.needs li[data-id="${item.id}"]`;
    await tab.click(`${row} > button:nth-of-type(1)`);
    await tab.wait(`${OPEN} .options li`);
    await reads(tab);
    await meant(tab, option(1), () => tab.click(option(1)));
    await says(tab, "The answer is sent.");
    await item.turns("answered");
    await tab.wait(`${place}:has(.answer > .gone)`);
    const put = `${row} > button:not(.gone)`;
    assert.deepEqual(await tab.texts(put), ["Put away"]);
    await tab.focus(put);
    await tab.press("Enter");
    await tab.wait(`${place}:not(:has(.answer > .became))`);
    await tab.waitFor((heading) => document.activeElement === document.querySelector(heading), ".cockpit .panel.needs h2");
    const focus = await tab.focused();
    assert.match(`${focus.role} ${focus.name}`, /^heading Needs you /);
    assert.equal(commands(tab).length, 1, "nothing but the answer was sent");
  });
});

/** A question of 60 lines, of which the end of the last option is missing. */
const LONG = `
  item.said.question.text = "One line of a long question.\\n".repeat(60) + "Go on?";
  item.said.options.at(-1).then = null;
`;

test("one key that scrolls to the end of a long item frees no answer, what Hive says of the words is read with them, and what is open stands as its row leaves and closes with the page", async () => {
  await onItem(LONG, async (tab, item) => {
    const button = `${rowOf(item.id)} > button:nth-of-type(1)`;
    const foot = (part: string): Promise<string[]> => tab.texts(`${OPEN} > .foot > ${part}`);
    await tab.size(390, 500);
    await tab.click(button);
    await tab.wait(option(1));
    await new Promise((done) => setTimeout(done, 700));
    await tab.press("End");
    await tab.waitFor((body) => { const { scrollTop, scrollHeight, clientHeight } = document.querySelector(body)!; return scrollTop + clientHeight >= scrollHeight - 1; }, `${OPEN} > .body`);
    await new Promise((done) => setTimeout(done, 700));
    assert.equal(await tab.attribute(option(1), "aria-disabled"), "true", "what flew past was not read");
    assert.match((await foot(".more"))[0]!, /^Not seen long enough: the question.*\. Scroll up to it\.$/);
    assert.deepEqual(await foot(".hidden"), [""]);

    // The view goes to the top before the size changes: at the end of the item, where the key left it, that end
    // could rest in sight anew before the first scroll of the reading.
    await tab.run((body) => { document.querySelector(body)!.scrollTop = 0; }, `${OPEN} > .body`);
    await tab.size(390, 520);
    await reads(tab, true);
    assert.equal(await tab.attribute(option(1), "aria-disabled"), "true", "that words are missing stands behind the foot");
    assert.equal((await foot(".more"))[0], `Not seen long enough: what follows option ${item.options}. Scroll down to it.`);
    const why = await tab.attribute(option(1), "aria-describedby");
    assert.deepEqual(await tab.texts(`[id="${why}"]`), ["It waits until the whole item was in sight."], "a reader of the screen is told why it waits");
    await reads(tab);
    await tab.wait(`${option(1)}:not([aria-disabled=true])`);
    assert.deepEqual([await foot(".more"), await foot(".hidden")], [[""], ["The whole item was in sight."]]);

    // The person who leaves the page with an item open finds none when they come back.
    const address = await tab.run<string>("location.pathname + location.search + location.hash");
    const goes = (to: string): Promise<unknown> => tab.run((to) => { history.pushState(null, "", to); window.dispatchEvent(new PopStateEvent("popstate")); }, to);
    await goes("/ui/graph");
    await tab.wait("body:not(:has(.cockpit))");
    await goes(address);
    await tab.wait(button);
    await tab.wait(CLOSED);

    await tab.click(button);
    await tab.wait(option(1));
    const name = await tab.attribute(OPEN, "aria-label");
    await item.leaves();
    await tab.wait(`.cockpit .panel.needs:not(:has(li[data-id="${item.id}"]))`);
    assert.equal(await tab.attribute(OPEN, "aria-label"), name, "the item stays open");
    assert.deepEqual(commands(tab), []);
  });
});
