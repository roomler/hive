// The browser flows of a prompt, of an interrupt, a stop and an answer from the conversation of a session, and of a
// launch from the Cockpit, run by `just ui-ends <engine>` against the mock (`../../kit/ends/servers.ts`). No server of
// this build turns the setting steer on, so the mock refuses each command of a session at the door: the flows hold what the person does, what the
// page sends for it, and that the words of the refusal are what it shows. What the page does with a prompt that the
// daemon took is held here with an answer that the page is given in the place of the refusal, and by
// `../talk.test.ts`.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { InboxItemViewPage, TranscriptPage } from "../../../src/api/generated.ts";
import { engineOf, type Sent, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log, its session that Hive launched, the one that asks the person for a permission, and the events up to
 * the point in which it asks. */
const LOG = "permission";
const SESSION = "01b8fb63-5000-7f9b-adae-6f4c57a82ac2";
const ASKS = "29b4d07a-4aec-8a94-8749-7e4d612211c5";
const RELEASED = 21;
/** The sentence with which the daemon refuses a command of a session while steer is off. */
const OFF = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";
/** How many lines of the mock hold one prompt. */
const ROUND = 17;

const FIELD = ".conversation .talk textarea";
const LINE = ".conversation .talk .why";
const SEND = ".conversation .talk button[type=submit]";
const INTERRUPT = ".conversation .talk button[data-does=interrupt]:not([aria-disabled])";
const ON_THE_WAY = ".conversation .on-the-way article";
const DIALOG = ".over-talk dialog";

/** A question of the session with the tool of its harness, as the text of its item holds it. */
const QUESTION = `A session asks the person a question:\n${JSON.stringify({ questions: [{ question: "Which basket?", header: "Basket", options: [{ label: "Red", description: "The large one" }, { label: "Green" }], multiSelect: false }] })}`;

/** A mock whose conversations hold `lines` lines, and the conversation of a session open in a tab. */
async function within(lines: number, body: (running: Server, tab: Tab) => Promise<void>, session = SESSION): Promise<void> {
  const running = await mock(LOG, undefined, ["--transcripts", String(lines)]);
  try {
    await running.release?.(RELEASED);
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 800);
      await tab.goto(opening(`transcript/${session}`, await running.code()));
      await tab.wait(".conversation .talk-asks");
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
  await tab.run(([at, text]) => { const field = document.querySelector<HTMLTextAreaElement>(at)!; field.value = text; field.dispatchEvent(new Event("input", { bubbles: true })); }, [FIELD, text]);
  await tab.wait(`${SEND}:not([aria-disabled])`);
}
const written = (tab: Tab): Promise<string> => tab.run((field) => document.querySelector<HTMLTextAreaElement>(field)!.value, FIELD);
const says = (tab: Tab, selector: string, words: string): Promise<void> => tab.waitFor(([selector, words]) => [...document.querySelectorAll(selector!)].some((one) => one.textContent?.trim() === words), [selector, words]);

/** How high the line under the field is with one letter, with its words and with those of a turn. */
const heights = (tab: Tab): Promise<number[]> =>
  tab.run((at) => {
    const line = document.querySelector<HTMLElement>(at)!;
    const words = line.querySelector("span")!;
    const shown = words.textContent;
    const high = ["x", shown, line.dataset.most!].map((text) => { words.textContent = text; return line.getBoundingClientRect().height; });
    words.textContent = shown;
    return high;
  }, LINE);

/** Presses a control until its command is answered: it takes no press in the first half second, and says so. */
async function meant(tab: Tab, path: string, press: () => Promise<void>): Promise<void> {
  const answered = (): Promise<number> => tab.run((path) => performance.getEntriesByType("resource").filter((one) => one.name.endsWith(path)).length, path);
  const before = await answered();
  do {
    await press();
    await tab.waitFor(([path, before]) => document.querySelector(".send > [role]") !== null || performance.getEntriesByType("resource").filter((one) => one.name.endsWith(String(path))).length > Number(before), [path, before]);
  } while ((await answered()) === before);
}

/** The items of the inbox say these words in the page from its next read on, in the place of those of the mock, which
 * holds no question of a session. */
async function saying(tab: Tab, question: string, first: string): Promise<void> {
  await tab.run(([question, first]) => {
    const json = Response.prototype.json, write = JSON.stringify as (...all: unknown[]) => string;
    const bodies: string[] = [];
    Object.assign(globalThis, { bodies });
    JSON.stringify = (value: unknown, ...rest: unknown[]) => { if (value !== null && typeof value === "object" && "choice" in value) bodies.push(write(value)); return write(value, ...rest); };
    const text = (words: string) => ({ text: words, cut: false });
    const other = (item?: { said?: object | null }) => { if (item?.said) item.said = { ...item.said, question: text(question), options: [{ text: text(first), then: text("It goes on.") }, { text: text("deny"), then: text("It is told so.") }] }; };
    Response.prototype.json = async function () { const body = await json.call(this); if (new URL(this.url).pathname.startsWith("/v1/inbox")) { other(body.item); for (const item of body.items ?? []) other(item); } return body; };
  }, [question, first]);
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

test("the arrows step through what the person said before, and Escape interrupts the turn", async () => {
  await within(ROUND + 1, async (running, tab) => {
    const { items } = (await running.ask(`/v1/transcripts/${SESSION}?limit=100`)) as TranscriptPage;
    const said = items.flatMap(({ by, content }) => (by === "person" && content.kind === "words" ? [content.text.text] : []));
    assert.equal(new Set(said).size, 2, `the premise: ${said.join(" | ")}`);
    await writes(tab, "typed");
    await tab.press("ArrowUp");
    assert.equal(await written(tab), "typed", "the caret moves in the text first");
    await tab.press("Home");
    for (const before of [...said].reverse()) {
      await tab.press("ArrowUp");
      assert.equal(await written(tab), before);
    }
    for (const after of [...said.slice(1), "typed"]) {
      await tab.press("ArrowDown");
      assert.equal(await written(tab), after);
    }
    // What was typed stays beside a prompt of before that the person changed, also after a while in another place.
    await tab.press("Home");
    await tab.press("ArrowUp");
    await writes(tab, "taken and changed");
    await goes(tab, "/cockpit");
    await tab.waitFor((field) => document.querySelector(field) === null, FIELD);
    await tab.back();
    await tab.wait(FIELD);
    assert.equal(await written(tab), "taken and changed");
    await tab.click(FIELD);
    await tab.press("End");
    await tab.press("ArrowDown");
    assert.equal(await written(tab), "typed");
    assert.deepEqual(commands(tab), [], "a step sends nothing");
    // Escape presses no button, so the control takes it as the click of a reader of the screen: it has to stand for half
    // a second, and a second click within that is the first one once more. One press is enough then. The page that came
    // back may not know yet that a turn runs: until then no control is there that takes it, and Escape does nothing.
    await tab.wait(INTERRUPT);
    const before = await tab.run<number>("performance.now()");
    await tab.waitFor((before) => performance.now() - Number(before) > 600, before);
    await tab.press("Escape");
    await says(tab, ".conversation .talk .became > span", `Not interrupted. ${OFF}`);
    assert.deepEqual(commands(tab), [`/v1/sessions/${SESSION}/interrupt`]);
    assert.equal(await written(tab), "typed");
    assert.equal((await tab.focused()).name, "Prompt", "the field keeps the focus");
    for (const width of [1280, 360]) {
      await tab.size(width, 800);
      assert.equal(new Set(await heights(tab)).size, 1, `the field moves as a turn begins, at ${width}`);
    }
  });
});

test("the arrows lead to what the person changed and did not send also while the page knows nothing of the session", async () => {
  await within(ROUND + 1, async (_running, tab) => {
    await tab.wait(FIELD);
    await tab.click(FIELD);
    await tab.press("ArrowUp");
    await writes(tab, "taken and changed");
    await tab.press("End");
    await tab.press("ArrowDown");
    assert.equal(await written(tab), "");
    // The daemon is away: no answer comes to the page any more.
    await tab.run("Response.prototype.json = () => new Promise(() => {}), null");
    await goes(tab, "/cockpit");
    await tab.waitFor((field) => document.querySelector(field) === null, FIELD);
    await tab.back();
    await tab.wait(`${FIELD}[readonly]`);
    assert.equal(await written(tab), "");
    await says(tab, LINE, "Up arrow: your earlier prompts, with what you changed in them and did not send.");
    await tab.click(FIELD);
    await tab.press("ArrowUp");
    assert.equal(await written(tab), "taken and changed");
    await says(tab, LINE, "Your earlier prompt, 1 back. Down arrow: forward, up to what you typed.");
    await tab.press("ArrowDown");
    assert.equal(await written(tab), "");
  });
});

test("a prompt that was sent stands after the last line, also as taken up, until the conversation holds it, and then once", async () => {
  const rounds = 5;
  await within(ROUND * rounds, async (running, tab) => {
    const page = (await running.ask(`/v1/transcripts/${SESSION}?limit=50`)) as TranscriptPage;
    const next = "Count the invoices once more.\nThen say which one is late.";
    // The daemon takes the prompt, and its log says that the session took it up once the test lets it.
    await tab.run(({ later, round, next }) => {
      const ok = Object.getOwnPropertyDescriptor(Response.prototype, "ok")!.get!, json = Response.prototype.json, parse = JSON.parse;
      const page = Object.assign(window, { takenUp: false });
      const answers: [(url: string) => boolean, object][] = [
        [(url) => url.endsWith("/prompt"), { command: "c", event: "e", cursor: "m1.ab.9" }],
        [(url) => url.endsWith("/v1/events/e"), { item: { state: "read", event: { kind: "session.prompted", data: { prompt: "p1" } } } }],
        [(url) => page.takenUp && url.includes("prompt_reached"), { items: [{ state: "read", event: { kind: "session.prompt_reached", data: { harness_id: "p1" } } }], next: null }],
      ];
      const given = (answer: Response) => answers.find(([is]) => is(answer.url))?.[1];
      Object.defineProperty(Response.prototype, "ok", { get(this: Response) { return given(this) !== undefined || ok.call(this); } });
      Response.prototype.json = async function () { const body = await json.call(this); return given(this) ?? body; };
      // The lines of the mock are older than its log, so those that come are moved up to the time of its daemon. The
      // words of the next round are those of the prompt.
      JSON.parse = (text, ...rest) => {
        const value = parse(text, ...rest);
        for (const item of value?.items ?? []) {
          if (item.at) item.at = new Date(Date.parse(item.at) + later).toISOString();
          if (item.by === "person" && item.content.text?.text.startsWith(round)) item.content.text = { text: next, bytes: next.length, cut: false, masked: 0 };
        }
        return value;
      };
    }, { later: Date.parse(page.at) - Date.parse(page.items.filter((item) => item.at != null).at(-1)!.at!), round: `Round ${rounds + 1}:`, next });
    await writes(tab, next);
    await meant(tab, "/prompt", () => tab.press("Enter"));
    await tab.wait(`${ON_THE_WAY}[data-sent=sent]`);
    assert.equal(await written(tab), "");
    const [row] = await tab.texts(ON_THE_WAY);
    assert.ok(row!.includes(next) && row!.includes("Sent.") && row!.includes("It stands here until the conversation holds it."), row);
    await tab.run("window.takenUp = true, null");
    await tab.wait(`${ON_THE_WAY}[data-sent=taken]`);
    const [taken] = await tab.texts(ON_THE_WAY);
    assert.ok(taken!.includes(next) && taken!.includes("Taken up by the session.") && !taken!.includes("Sent."), taken);
    await running.tell!("append 1");
    await tab.waitFor((selector) => document.querySelector(selector) === null, ON_THE_WAY);
    const holds = await tab.run((next) => [...document.querySelectorAll(".conversation .text > p")].filter((one) => one.textContent === next).length, next);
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

/** The one permission that the session asks for, as the mock holds it. */
async function asks(running: Server): Promise<string> {
  const items = ((await running.ask("/v1/inbox")) as InboxItemViewPage).items.filter((item) => item.session === ASKS && item.kind.kind === "permission");
  assert.equal(items.length, 1, "the session asks for one permission");
  return items[0]!.item;
}
const bodies = async (tab: Tab): Promise<unknown[]> => (await tab.run<string[]>("globalThis.bodies")).map((body) => JSON.parse(body));

test("a permission of the session is answered in its conversation, as the item of the inbox that it is", async () => {
  await within(20, async (running, tab) => {
    const item = await asks(running);
    const card = `.conversation .talk-asks [data-ask="${item}"]`;
    await tab.wait(card);
    await saying(tab, "May it run <b>the export</b>?", "allow");
    assert.deepEqual(await tab.texts(`${card} .who`), ["The session asks for your permission."]);
    await tab.click(`${card} .steer > button:first-of-type`);
    const option = `${DIALOG}.item .options > li:nth-child(1) .send > button`;
    await tab.wait(`${option}:not([aria-disabled=true])`);
    assert.equal(await tab.run("document.querySelector('.over-talk textarea, .over-talk b')"), null, "it takes no words, and its text is no HTML");
    assert.deepEqual(await tab.contrast(), [], "the dialog holds its contrast");
    await meant(tab, "/answer", () => tab.click(option));
    assert.deepEqual(commands(tab), [`/v1/inbox/${item}/answer`]);
    assert.deepEqual(await bodies(tab), [{ choice: 0, text: null, seen: null }]);
    await tab.waitFor((selector) => (document.querySelector(selector)?.textContent ?? "").includes("The answer is sent."), ".conversation .talk-asks");
  }, ASKS);
});

test("a question of the session is answered with a choice as text, from the keyboard and at the width of a phone", async () => {
  await within(20, async (running, tab) => {
    const item = await asks(running);
    const answer = `.conversation .talk-asks [data-ask="${item}"] .steer > button:first-of-type`;
    await tab.wait(answer);
    await saying(tab, QUESTION, "answer");
    await tab.size(320, 700);
    await tab.focus(answer);
    await tab.press("Enter");
    const choose = `${DIALOG}.item .choices button`;
    await tab.wait(choose);
    assert.deepEqual(await tab.texts(`${DIALOG}.item button`), ["Choose 1", "Choose 2", "Give no answer", "Send", "Close"], "a question takes no plain yes");
    assert.deepEqual(await tab.contrast(), []);
    assert.deepEqual(await tab.overflow(`${DIALOG}.item`, `${DIALOG}.item button`), []);
    const pictures = process.env.HIVE_PICTURES;
    if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/talk-question.png`);
    const reaches = async (name: string): Promise<void> => {
      for (let step = 0; step < 20 && (await tab.focused()).name !== name; step += 1) await tab.press("Tab");
      assert.equal((await tab.focused()).name, name);
    };
    await reaches("Choose 1 of question 1");
    await tab.press("Enter");
    assert.equal(await tab.run((field) => document.querySelector<HTMLTextAreaElement>(field)!.value, `${DIALOG}.item textarea`), "Red");
    // Every line rests in sight before an answer.
    await tab.run(async (open) => {
      const body = document.querySelector(open)!;
      for (let top = 0; ; top += body.clientHeight / 2) {
        body.scrollTop = top;
        await new Promise((done) => requestAnimationFrame(() => setTimeout(done, 400)));
        if (top >= body.scrollHeight - body.clientHeight) return;
      }
    }, `${DIALOG} > .body`);
    await reaches("Send");
    await tab.wait(`${DIALOG}.item .own .send > button:not([aria-disabled=true])`);
    await meant(tab, "/answer", () => tab.press("Enter"));
    assert.deepEqual(await bodies(tab), [{ choice: 0, text: "Red", seen: null }]);
    assert.deepEqual(commands(tab), [`/v1/inbox/${item}/answer`]);
  }, ASKS);
});

/** The page of a test that holds an answer back until it lets it come. */
type Waits = Window & { held?: Promise<void>; comes?: () => void };

/** Opens another place of the page, as a link in it does. */
const goes = (tab: Tab, to: string): Promise<unknown> => tab.run((to) => { history.pushState(null, "", to); window.dispatchEvent(new PopStateEvent("popstate")); }, to);

test("in a low window the button that sends stands whole once a choice is in the field, a choice counts while the field holds it, and the note of the answer stays with its session", async () => {
  await within(20, async (running, tab) => {
    const item = await asks(running);
    const answer = `.conversation .talk-asks [data-ask="${item}"] .steer > button:first-of-type`;
    await tab.wait(answer);
    await saying(tab, QUESTION, "answer");
    const field = `${DIALOG}.item textarea`;
    const choices = `${DIALOG}.item .choices button`;
    const send = `${DIALOG}.item .own .send > button`;
    /** How far the button reaches below the end of the body of the dialog, and how high it is. */
    const below = (): Promise<{ by: number; height: number }> =>
      tab.run(([body, send]) => { const [end, box] = [document.querySelector(body)!.getBoundingClientRect().bottom, document.querySelector(send)!.getBoundingClientRect()]; return { by: box.bottom - end, height: box.height }; }, [`${DIALOG} > .body`, send]);
    await tab.click(answer);
    await tab.wait(choices);
    // The window is made as low as it has to be for the end of the body to cut the button in two.
    const { by, height } = await below();
    await tab.size(1280, Math.round(800 + (by - height / 2) / 0.94));
    const cut = await below();
    assert.ok(cut.by > 2 && cut.by < cut.height - 2, `the end of the body cuts the button: ${JSON.stringify(cut)}`);
    const pictures = process.env.HIVE_PICTURES;
    if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/talk-low.png`);
    // The focus of the field brings it into sight, and so does a choice after the person scrolled back.
    const body = `${DIALOG} > .body`;
    const top = await tab.run((body) => document.querySelector(body)!.scrollTop, body);
    await tab.focus(field);
    assert.ok((await below()).by <= 1, "the button stands whole once the field has the focus");
    await tab.run(([body, top]) => { (document.activeElement as HTMLElement).blur(); document.querySelector(body)!.scrollTop = top; }, [body, top] as const);
    assert.ok((await below()).by > 2, "it is cut again");
    await tab.click(`${DIALOG}.item .choices > li:nth-child(1) button`);
    await tab.waitFor((field) => document.querySelector<HTMLTextAreaElement>(field)!.value === "Red", field);
    assert.ok((await below()).by <= 1, "the button stands whole");
    assert.deepEqual(await tab.texts(choices), ["Chosen 1", "Choose 2"]);

    // Other words take the place of the choice, and the next one stands after them.
    await tab.run((field) => document.querySelector<HTMLTextAreaElement>(field)!.select(), field);
    await tab.focus(field);
    for (const key of ["n", "o"]) await tab.press(key);
    await tab.waitFor((choices) => [...document.querySelectorAll(choices)].every((one) => one.textContent!.startsWith("Choose ") && one.getAttribute("aria-pressed") === "false"), choices);
    await tab.click(`${DIALOG}.item .choices > li:nth-child(1) button`);
    await tab.waitFor((field) => document.querySelector<HTMLTextAreaElement>(field)!.value === "no\nRed", field);
    assert.deepEqual(await tab.texts(choices), ["Chosen 1", "Choose 2"]);

    // The other one takes its place, and what the field holds is chosen when the item is opened again.
    const second = `${DIALOG}.item .choices > li:nth-child(2) button`;
    await tab.click(second);
    await tab.waitFor((field) => document.querySelector<HTMLTextAreaElement>(field)!.value === "no\nGreen", field);
    await tab.click(`${DIALOG}.item .foot button`);
    await tab.waitFor((dialog) => document.querySelector(dialog) === null, `${DIALOG}.item`);
    await tab.click(answer);
    await tab.wait(choices);
    assert.deepEqual(await tab.texts(choices), ["Choose 1", "Chosen 2"]);
    await tab.click(second);
    await tab.waitFor((field) => document.querySelector<HTMLTextAreaElement>(field)!.value === "no", field);

    // The whole of it was in sight or comes there, and it is sent.
    await tab.size(1280, 1000);
    await tab.wait(`${send}:not([aria-disabled=true])`);
    await meant(tab, "/answer", () => tab.click(send));
    assert.deepEqual(await bodies(tab), [{ choice: 0, text: "no", seen: null }]);
    // The log holds a permission, so the daemon refuses the words, and that stands as a note as well.
    const isSaid = (of: string): boolean => (document.querySelector(of)?.textContent ?? "").includes("Not answered.");
    await tab.waitFor(isSaid, ".conversation .talk-asks .became");
    const address = await tab.run<string>("location.pathname + location.search");
    await goes(tab, address.replace(ASKS, SESSION));
    await tab.wait(FIELD);
    assert.ok(!(await tab.run<string>("document.querySelector('.conversation .talk-asks').textContent")).includes("Not answered."), "another conversation says nothing of it");
    await goes(tab, address);
    await tab.waitFor(isSaid, ".conversation .talk-asks .became");
  }, ASKS);
});

test("a launch whose tier a budget lowered leads to its conversation, and says it there until the person puts it away", async () => {
  await within(20, async (_running, tab) => {
    // The daemon takes the launch, which became the session of the log, and its router lowered the tier.
    await tab.run((session) => {
      const ok = Object.getOwnPropertyDescriptor(Response.prototype, "ok")!.get!, json = Response.prototype.json;
      const placement = { tier: "standard", model: "middle", effort: "medium", reason: { downgraded_from: "deep" } };
      const answers: [(url: string) => boolean, object][] = [
        [(url) => url.endsWith("/v1/sessions"), { command: "c", event: "e", cursor: "m1.ab.9" }],
        [(url) => url.endsWith("/v1/events/e"), { item: { state: "read", event: { kind: "session.launched", session, data: {} } } }],
        [(url) => url.includes("placement.decided"), { items: [{ state: "read", event: { kind: "placement.decided", session, data: { level: "enforce", placement } } }], next: null }],
      ];
      const given = (answer: Response) => answers.find(([is]) => is(answer.url))?.[1];
      Object.defineProperty(Response.prototype, "ok", { get(this: Response) { return given(this) !== undefined || ok.call(this); } });
      Response.prototype.json = async function () {
        const body = await json.call(this);
        if (this.url.endsWith("/v1/events/e")) await (window as Waits).held;
        return given(this) ?? body;
      };
    }, SESSION);
    await tab.click('nav a[href^="/ui/cockpit"]');
    await tab.wait(".cockpit .new-session > button");
    await tab.click(".cockpit .new-session > button");
    const form = "dialog.launches";
    await tab.wait(`${form}[open] textarea`);
    await tab.click(`${form} textarea`);
    await tab.press("a");
    const launches = `${form} .send > button`;
    await tab.wait(`${launches}:not([aria-disabled])`);
    await meant(tab, "/v1/sessions", () => tab.click(launches));
    const line = ".conversation .foot .talk-launched .note";
    await tab.wait(line);
    assert.deepEqual(await tab.texts(line), [`A budget lowered it from deep to standard: it runs on the model middle at the effort medium. hive why ${SESSION} names the budget.`]);
    await tab.size(320, 700);
    assert.deepEqual(await tab.contrast(), []);
    assert.deepEqual(await tab.overflow(".conversation .foot", ".talk-launched button"), []);
    const address = await tab.run<string>("location.pathname + location.search");
    await goes(tab, address.replace(SESSION, ASKS));
    await tab.wait(`.conversation .talk-asks [data-ask]`);
    assert.deepEqual(await tab.texts(line), [], "another conversation says nothing of it");
    await goes(tab, address);
    await tab.wait(line);
    // The controls of the field come once the session is read, under the line, and move it: no press before that.
    await tab.wait(SEND);
    await tab.click(".talk-launched button");
    await tab.waitFor((line) => document.querySelector(line) === null, line);

    // Where the person closes the form before the session is known, the line stands at the foot of the runs beside
    // what became of the launch. Put away takes both, so the conversation says nothing of it later.
    await tab.run((_) => { const waits: Waits = window; waits.held = new Promise((done) => { waits.comes = done; }); }, null);
    await tab.size(1280, 800);
    await tab.click('nav a[href^="/ui/cockpit"]');
    await tab.wait(".cockpit .new-session > button");
    await tab.click(".cockpit .new-session > button");
    await tab.wait(`${form}[open] textarea`);
    await tab.click(`${form} textarea`);
    await tab.press("b");
    await tab.wait(`${launches}:not([aria-disabled])`);
    await meant(tab, "/v1/sessions", () => tab.click(launches));
    await tab.press("Escape");
    await tab.waitFor((form) => document.querySelector(form) === null, form);
    await tab.run("comes()");
    const became = ".cockpit .new-session > p";
    await tab.wait(`${became} .lowered`);
    await tab.wait(`${became} > button`);
    await tab.click(`${became} > button`);
    await tab.waitFor((became) => document.querySelector(became) === null, became);
    await goes(tab, address);
    await tab.wait(FIELD);
    assert.deepEqual(await tab.texts(line), []);
    assert.deepEqual(commands(tab), ["/v1/sessions", "/v1/sessions"]);
  });
});

test("a launch that did not start keeps its brief in the form, which takes no key before that is known", async () => {
  await within(20, async (_running, tab) => {
    // The daemon takes the launch, whose session it never lists, and the start of that one failed.
    await tab.run((session) => {
      const ok = Object.getOwnPropertyDescriptor(Response.prototype, "ok")!.get!, json = Response.prototype.json;
      const answers: [(url: string) => boolean, object][] = [
        [(url) => url.endsWith("/v1/sessions"), { command: "c", event: "e", cursor: "m1.ab.9" }],
        [(url) => url.endsWith("/v1/events/e"), { item: { state: "read", event: { kind: "session.launched", session, data: {} } } }],
        [(url) => url.includes("placement.decided"), { items: [], next: null }],
        [(url) => url.includes("session.ended"), { items: [{ state: "read", event: { kind: "session.ended", session, data: { cause: { kind: "crashed" }, harness_id: null } } }], next: null }],
      ];
      const given = (answer: Response) => answers.find(([is]) => is(answer.url))?.[1];
      Object.defineProperty(Response.prototype, "ok", { get(this: Response) { return given(this) !== undefined || ok.call(this); } });
      const waits: Waits = window;
      waits.held = new Promise((done) => { waits.comes = done; });
      Response.prototype.json = async function () {
        const body = await json.call(this);
        if (this.url.endsWith("/v1/events/e")) await waits.held;
        return given(this) ?? body;
      };
    }, "019af463-8f9b-7001-8203-0405060708aa");
    await tab.click('nav a[href^="/ui/cockpit"]');
    await tab.wait(".cockpit .new-session > button");
    await tab.click(".cockpit .new-session > button");
    const form = "dialog.launches";
    await tab.wait(`${form}[open] textarea`);
    await tab.click(`${form} textarea`);
    await tab.press("a");
    const launches = `${form} .send > button`;
    await tab.wait(`${launches}:not([aria-disabled])`);
    await meant(tab, "/v1/sessions", () => tab.click(launches));
    await says(tab, `${form} .stand`, "The launch is recorded, and the daemon now starts the session.");
    const brief = (): Promise<string> => tab.run((at) => document.querySelector<HTMLTextAreaElement>(at)!.value, `${form} textarea`);
    await tab.click(`${form} textarea`);
    await tab.press("x");
    assert.equal(await brief(), "a", "what was launched stands there, and no key comes to it");
    await tab.run("comes()");
    await tab.wait(`${form} .stand.alarm`);
    assert.match((await tab.texts(`${form} .stand`))[0]!, /^The session did not start\. .* What you wrote is kept for the form of a new session\.$/);
    await tab.press("b");
    assert.equal(await brief(), "ab", "the person goes on with it");
    await tab.wait(`${launches}:not([aria-disabled])`);
    assert.deepEqual(commands(tab), ["/v1/sessions"]);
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
      assert.deepEqual(await tab.overflow(".conversation .foot, .talk-asks", ".talk .send button"), [], `${width} pixels`);
      const inSight = await tab.run((both) => both.every((one) => { const box = document.querySelector(one)!.getBoundingClientRect(); return box.top >= 0 && box.bottom <= innerHeight && box.left >= 0 && box.right <= innerWidth; }), [FIELD, SEND]);
      assert.ok(inSight, `the field and its button at ${width} pixels`);
      const pictures = process.env.HIVE_PICTURES;
      if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/talk-${width}.png`);
    }
    const tree = await tab.aria(".conversation .talk");
    for (const name of ['textbox "Prompt"', 'button "Send"', 'button "Interrupt ', 'button "Stop ']) assert.ok(tree.includes(name), tree);
  });
});

test("a new session is asked for from the Cockpit with its project and its brief, and a refusal keeps both", async () => {
  await within(20, async (_running, tab) => {
    await tab.click('nav a[href^="/ui/cockpit"]');
    const button = ".cockpit .new-session > button";
    await tab.wait(button);
    await tab.size(320, 700);
    await tab.focus(button);
    await tab.press("Enter");
    const form = "dialog.launches";
    await tab.wait(`${form}[open] textarea`);
    const chosen = await tab.run((at) => { const select = document.querySelector<HTMLSelectElement>(at)!; select.value = select.options[1]!.value; select.dispatchEvent(new Event("change", { bubbles: true })); return select.value; }, `${form} select`);
    await tab.click(`${form} textarea`);
    for (const key of ["a", "Enter", "b"]) await tab.press(key);
    assert.deepEqual(commands(tab), [], "Enter begins a line of the brief");
    assert.deepEqual(await tab.contrast(), []);
    assert.deepEqual(await tab.overflow(form, `${form} button`), []);
    const pictures = process.env.HIVE_PICTURES;
    if (pictures !== undefined && pictures !== "") await tab.picture(`${pictures}/launch.png`);
    // A folder that is no path is said, and an empty one leaves it to the daemon.
    const written = (value: string): Promise<void> => tab.run(([at, value]) => { const field = document.querySelector<HTMLInputElement>(at)!; field.value = value; field.dispatchEvent(new Event("input", { bubbles: true })); }, [`${form} input`, value]);
    const launches = `${form} .send > button`;
    await written("shop");
    await says(tab, `${form} .why`, "The folder is not a whole path. Write it as the project file names it, or leave it empty.");
    await written("/srv/shop");
    await tab.wait(`${launches}:not([aria-disabled])`);
    await meant(tab, "/v1/sessions", () => tab.click(launches));
    await says(tab, `${form} .stand`, `Not launched. ${OFF} You turn it on with hive steer on, in a terminal.`);
    assert.deepEqual(commands(tab), ["/v1/sessions"]);
    await tab.press("Escape");
    await tab.waitFor((selector) => document.querySelector(selector) === null, form);
    assert.equal((await tab.focused()).name, "New session");
    await says(tab, ".cockpit .new-session > p > span", `Not launched. ${OFF} You turn it on with hive steer on, in a terminal.`);
    await tab.press("Enter");
    await tab.wait(`${form}[open] textarea`);
    assert.deepEqual(await tab.run((fields) => fields.map((one) => document.querySelector<HTMLSelectElement | HTMLTextAreaElement>(one)!.value), [`${form} select`, `${form} textarea`]), [chosen, "a\nb"]);
  });
});
