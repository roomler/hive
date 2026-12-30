// The browser of a flow, driven through `playwright-core`: the one file of the web UI that names a
// type or a function of it (`./driver.ts`).
//
// What it starts on the machine that runs the flows:
//
// - **Only an engine that the recipe `ui-browsers` installed**, into the folder that
//   `PLAYWRIGHT_BROWSERS_PATH` names. A launch without that folder is refused, so that the kit
//   never starts a browser that the person installed, nor one of the folder that the library
//   would choose in the profile of the person. It names no channel and no path of a program.
// - **Without a window, in a profile of its own**: a temporary folder that the browser holds while
//   it runs and that `close` removes, so no storage, no history and no setting outlives a flow.
// - **With the network cut.** Every request that leaves the loopback goes to the cut, a server of
//   the kit on the loopback that keeps the first line of each connection and closes it, so a
//   request that the page or the engine makes to the network goes nowhere and is seen
//   (`Browser.leaks`). A tab refuses every request to another origin than its own besides
//   (`Tab.refused`).
// - **In another zone than the machine's**, `Pacific/Kiritimati`, and the language `en-GB`, so
//   that a figure that the page took from the zone of the browser instead of the installation's
//   differs from the oracle on every machine.
//
// What a flow starts it ends: `close` ends the tabs, the engine and the cut, and removes the
// profile, and a flow calls it in a `finally`. Each call that a flow waits for is a step of it, and a
// flow that stands is cut and its browser ended (`./bound.ts`). A browser that is not there within
// `START_MS` is ended with every process that it started, and is started once more with a profile of its
// own. The library has a limit for a start too, but where it runs out the library asks the browser to
// close and kills it 30 s after that.

import { type ChildProcess, spawnSync } from "node:child_process";
import { subscribe, unsubscribe } from "node:diagnostics_channel";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { rm } from "node:fs/promises";
import { createServer, type Server as Listener, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { isAbsolute, join } from "node:path";

import { type BrowserContext, chromium, firefox, type Page, webkit } from "playwright-core";

import { type Begun, type Bound, bound, stepsOf } from "./bound.ts";
import {
  BOUND_MS,
  type Browser,
  type Engine,
  type Focused,
  type Launch,
  type LowContrast,
  type Row,
  type Sent,
  type Shown,
  type Tab,
  type Table,
} from "./driver.ts";

const TYPES = { chromium, firefox, webkit } as const;

/** The zone that the browser runs in, which no installation of the golden logs names. */
export const BROWSER_ZONE = "Pacific/Kiritimati";

/** The folder of the engines, which the recipe `ui-browsers` installed, or a refusal. */
export function browsersFolder(value: string | undefined): string {
  if (value === undefined || value === "" || value === "0" || !isAbsolute(value)) {
    throw new Error(
      "PLAYWRIGHT_BROWSERS_PATH names no folder in full: the flows start only an engine that `just ui-browsers <engine>` installed into that folder",
    );
  }
  return value;
}

/** The cut: a server on the loopback that every request past the loopback reaches, as the proxy of
 * the browser. It keeps the first line of each connection and closes it at once. */
async function cut(): Promise<{ port: number; seen: string[]; close(): Promise<void> }> {
  const seen: string[] = [];
  const sockets = new Set<Socket>();
  const listener: Listener = createServer((socket) => {
    sockets.add(socket);
    socket.once("close", () => sockets.delete(socket));
    socket.once("data", (chunk) => {
      seen.push(chunk.toString("latin1").split("\r\n")[0] ?? "");
      socket.destroy();
    });
    socket.on("error", () => socket.destroy());
  });
  await new Promise<void>((done, fail) => {
    listener.once("error", fail);
    listener.listen(0, "127.0.0.1", done);
  });
  const address = listener.address();
  if (address === null || typeof address === "string") throw new Error("the cut has no port");
  return {
    port: address.port,
    seen,
    close: () =>
      new Promise<void>((done) => {
        for (const socket of sockets) socket.destroy();
        listener.close(() => done());
      }),
  };
}

/** The parts of a launch that a test of the kit stands in for, where no browser runs. */
export interface Parts {
  /** Has the library start `engine` on `profile`, with `proxy` before it. */
  open(engine: Engine, profile: string, proxy: string): Promise<BrowserContext>;
  /** The bound of the flow. */
  of: Bound;
}

const built: Parts = {
  open(engine, profile, proxy) {
    browsersFolder(process.env.PLAYWRIGHT_BROWSERS_PATH);
    return TYPES[engine].launchPersistentContext(profile, {
      headless: true,
      proxy: { server: proxy, bypass: "127.0.0.1" },
      timezoneId: BROWSER_ZONE,
      locale: "en-GB",
      viewport: { width: 1280, height: 900 },
      serviceWorkers: "block",
      acceptDownloads: false,
      timeout: BOUND_MS * 2,
    });
  },
  of: bound,
};

/** Starts a browser of `engine`, as the module says. */
export const launch: Launch = (engine) => launchWith(engine, built);

/** `launch` with the parts that a test gives. */
export function launchWith(engine: Engine, parts: Parts): Promise<Browser> {
  return parts.of.step(`launch(${JSON.stringify(engine)})`, start(engine, parts));
}

/** Ends the process `pid`, which leads a group of its own where the system has groups, and every process
 * that it started, as the library does. */
function endTree(pid: number): void {
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/pid", String(pid), "/T", "/F"], { stdio: "ignore", windowsHide: true, timeout: BOUND_MS / 2 });
    return;
  }
  try {
    process.kill(-pid, "SIGKILL");
  } catch {
    // It has ended.
  }
}

/** What the system says that the process `pid` does, on Linux, for the message on one that stands. */
function doing(pid: number): string {
  try {
    return `, in the state ${/^State:\s*(.+)$/m.exec(readFileSync(`/proc/${pid}/status`, "utf8"))?.[1] ?? "unknown"}`;
  } catch {
    return "";
  }
}

/** A browser that is there, on its profile. */
interface There {
  context: BrowserContext;
  profile: string;
  walks: boolean;
}

/** Begins to start a browser on a profile of its own, and gives it once it answers. The profile of one
 * that does not come is removed once its process has ended. */
function begin(engine: Engine, proxy: string, parts: Parts): Begun<There> {
  const profile = mkdtempSync(join(tmpdir(), `hive-ends-${engine}-`));
  const remove = (): Promise<void> => rm(profile, { recursive: true, force: true, maxRetries: 20 });
  // The library names the process of a browser only once it answers, so it is taken from Node, which says
  // of each process that it makes one, and is known by the profile among its arguments.
  const made: ChildProcess[] = [];
  const sees = (message: unknown): void => void made.push((message as { process: ChildProcess }).process);
  const opens = async (): Promise<There> => {
    subscribe("child_process", sees);
    try {
      const context = await parts.open(engine, profile, proxy);
      try {
        context.setDefaultTimeout(BOUND_MS);
        return { context, profile, walks: await walksLinks(context) };
      } catch (error) {
        await context.close();
        throw error;
      }
    } catch (error) {
      await remove();
      throw error;
    } finally {
      unsubscribe("child_process", sees);
    }
  };
  const comes = opens();
  return {
    comes,
    end() {
      comes.then(({ context }) => context.close().finally(remove)).catch(() => undefined);
      const child = made.find(({ spawnargs }) => spawnargs?.some((word) => word.includes(profile)));
      if (child?.pid === undefined) return "It had no process yet.";
      if (child.exitCode !== null || child.signalCode !== null) return `Its process ${child.pid} had ended.`;
      const known = `Its process was ${child.pid}${doing(child.pid)}.`;
      endTree(child.pid);
      return known;
    },
  };
}

async function start(engine: Engine, parts: Parts): Promise<Browser> {
  const { of } = parts;
  const name = `the browser ${engine}`;
  const network = await cut();
  let there: There;
  try {
    there = await of.starts(name, () => begin(engine, `http://127.0.0.1:${network.port}`, parts));
  } catch (error) {
    await network.close();
    throw error;
  }
  const { context, profile, walks } = there;
  // The library kills a browser that does not close. Asked a second time it says at once that the browser is
  // closed, while it still writes to its profile, so whoever closes it waits for the one closing.
  let closing: Promise<void> | null = null;
  const closed = (): Promise<void> => (closing ??= context.close());
  const forget = of.started(name, () => void closed().catch(() => undefined));
  const tabs: PlaywrightTab[] = [];
  let first: Page | null = context.pages()[0] ?? null;
  return stepsOf<Browser>("browser", {
    engine,
    walksLinks: walks,
    async tab(origin, from) {
      const page = first ?? (await context.newPage());
      first = null;
      const tab = await PlaywrightTab.open(page, origin, from);
      tabs.push(tab);
      return stepsOf<Tab>("tab", tab, of);
    },
    leaks: () => [...network.seen],
    async close() {
      try {
        await closed();
      } finally {
        forget();
        await network.close();
        rmSync(profile, { recursive: true, force: true, maxRetries: 20 });
      }
    },
  }, of);
}

/** Whether the key Tab walks the links of a page, asked of the engine on a page of its own that
 * holds a link and then a button, and that asks nothing of the network. WebKit walks them on
 * Linux, and passes over them where the system asks for the buttons and the boxes alone. */
async function walksLinks(context: BrowserContext): Promise<boolean> {
  const page = await context.newPage();
  try {
    await page.setContent('<a href="#walk">a link</a> <button type="button">a button</button>');
    await page.keyboard.press("Tab");
    return await page.evaluate(() => document.activeElement?.tagName === "A");
  } finally {
    await page.close();
  }
}

/** The rows of a table as the page shows them, read in the page. */
function readInPage(table: Table): Row[] {
  return [...document.querySelectorAll(table.rows)].map((row) => ({
    id: table.id === undefined ? null : row.getAttribute(table.id),
    cells: (table.cells === "" ? [row] : [...row.querySelectorAll(table.cells)]).map((cell) => (cell.textContent ?? "").trim()),
  }));
}

/** Whether every part shows its rows in one of the states, read in the page. The engine passes a
 * function to the page by its text alone, so this one reads the rows itself, as `readInPage`
 * does. */
function showsInPage(states: Shown[][]): boolean {
  const read = (table: Table): Row[] =>
    [...document.querySelectorAll(table.rows)].map((row) => ({
      id: table.id === undefined ? null : row.getAttribute(table.id),
      cells: (table.cells === "" ? [row] : [...row.querySelectorAll(table.cells)]).map((cell) => (cell.textContent ?? "").trim()),
    }));
  return states.some((shown) => shown.every(({ table, rows }) => JSON.stringify(read(table)) === JSON.stringify(rows)));
}

/** The start of the line of the console by which a document tells the kit of a breach of its
 * policy. */
const VIOLATION = "hive-ends violation: ";

/** Tells the kit of each breach of the policy of the document, in the page. */
function watchPolicyInPage(prefix: string): void {
  document.addEventListener("securitypolicyviolation", (event) => {
    console.warn(`${prefix}${event.effectiveDirective} ${event.blockedURI}`);
  });
}

/** The focus, read in the page. Where the focus left the document, some engines keep the element
 * that held it last as the active one, so the document is asked whether it holds the focus. */
function focusInPage(): { tag: string; ringed: boolean } {
  const element = document.activeElement;
  if (!document.hasFocus() || element === null || element === document.body || element === document.documentElement) return { tag: "", ringed: false };
  const style = getComputedStyle(element);
  const outline = style.outlineStyle !== "none" && parseFloat(style.outlineWidth) >= 3;
  return { tag: element.tagName.toLowerCase(), ringed: outline || style.boxShadow !== "none" };
}

/** Every text of the page whose contrast is under its least, read in the page: 4.5:1, or 3:1 for
 * large text (24 px, or 18.66 px and bold), by the relative luminance of WCAG 2.2, against the
 * first background behind it that is not transparent. A text that is not drawn is left out. */
function contrastInPage(): LowContrast[] {
  const rgb = (colour: string): [number, number, number, number] | null => {
    const found = /rgba?\(([^)]+)\)/.exec(colour);
    if (found === null) return null;
    const parts = found[1]!.split(/[\s,/]+/).filter((part) => part !== "").map(Number);
    return [parts[0]!, parts[1]!, parts[2]!, parts[3] ?? 1];
  };
  const luminance = ([r, g, b]: [number, number, number, number]): number => {
    const [x, y, z] = [r, g, b].map((value) => {
      const c = value / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * x! + 0.7152 * y! + 0.0722 * z!;
  };
  const behind = (element: Element | null): [number, number, number, number] | null => {
    for (let at = element; at !== null; at = at.parentElement) {
      const colour = rgb(getComputedStyle(at).backgroundColor);
      if (colour !== null && colour[3] > 0) return colour;
    }
    return null;
  };
  const low: LowContrast[] = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const text = (node.textContent ?? "").trim();
    const element = node.parentElement;
    if (text === "" || element === null) continue;
    const range = document.createRange();
    range.selectNodeContents(node);
    const drawn = [...range.getClientRects()].some((rect) => rect.width > 0 && rect.height > 0);
    const style = getComputedStyle(element);
    if (!drawn || style.visibility !== "visible" || element.closest("[hidden], meter, noscript") !== null) continue;
    const fore = rgb(style.color);
    const back = behind(element);
    if (fore === null || back === null) {
      low.push({ text, ratio: 0, least: 4.5 });
      continue;
    }
    const [hi, lo] = [luminance(fore), luminance(back)].sort((a, b) => b - a);
    const ratio = (hi! + 0.05) / (lo! + 0.05);
    const size = parseFloat(style.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
    const least = large ? 3 : 4.5;
    if (ratio < least) low.push({ text, ratio: Math.round(ratio * 100) / 100, least });
  }
  return low;
}

/** What leaves its place, read in the page, as `Tab.overflow` says. A text that is not drawn, as
 * the caption that only a reader of the screen reads, is left out. */
function overflowInPage([containers, unbroken]: [string, string]): string[] {
  const named = (element: Element): string => `${element.tagName.toLowerCase()}${element.className === "" ? "" : `.${String(element.className).replaceAll(" ", ".")}`} "${(element.textContent ?? "").trim().slice(0, 40)}"`;
  const out: string[] = [];
  const page = document.documentElement;
  if (page.scrollWidth > window.innerWidth) out.push(`the page is ${page.scrollWidth} px wide in a window of ${window.innerWidth} px`);
  for (const container of document.querySelectorAll(containers)) {
    if (getComputedStyle(container).overflowX !== "visible") continue;
    const box = container.getBoundingClientRect();
    for (const element of container.querySelectorAll("*")) {
      if (element.closest(".hidden, meter") !== null) continue;
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) continue;
      if (rect.left < box.left - 0.5 || rect.right > box.right + 0.5) {
        out.push(`${named(element)} leaves ${named(container)}: ${Math.round(rect.left)} to ${Math.round(rect.right)} of ${Math.round(box.left)} to ${Math.round(box.right)}`);
      }
    }
  }
  for (const element of document.querySelectorAll(unbroken)) {
    const range = document.createRange();
    range.selectNodeContents(element);
    const tops = new Set([...range.getClientRects()].filter((rect) => rect.width > 0).map((rect) => Math.round(rect.top)));
    if (tops.size > 1) out.push(`${named(element)} takes ${tops.size} lines`);
  }
  return out;
}

/** A tab of the browser. */
class PlaywrightTab implements Tab {
  readonly #page: Page;
  readonly #origin: string;
  readonly #sent: Sent[] = [];
  readonly #refused: string[] = [];
  readonly #errors: string[] = [];
  #violations: string[] = [];
  #headers: Record<string, string> = {};

  private constructor(page: Page, origin: string) {
    this.#page = page;
    this.#origin = origin;
  }

  static async open(page: Page, origin: string, from?: string): Promise<PlaywrightTab> {
    const tab = new PlaywrightTab(page, origin);
    page.on("pageerror", (error) => tab.#errors.push(error.message));
    // Each document tells the kit of each breach of its policy by a line of its console, from
    // before the first script of the page runs.
    page.on("console", (message) => {
      const text = message.text();
      if (text.startsWith(VIOLATION)) tab.#violations.push(text.slice(VIOLATION.length));
    });
    await page.addInitScript(watchPolicyInPage, VIOLATION);
    await page.route("**/*", async (route) => {
      const request = route.request();
      const target = request.url();
      const own = URL.canParse(target) && new URL(target).origin === origin;
      let at = "";
      if (own && !request.isNavigationRequest() && new URL(target).pathname.startsWith("/v1/")) {
        at = await page.evaluate(() => window.location.href).catch(() => "");
      }
      tab.#sent.push({ target, method: request.method(), page: at });
      if (own || target === from) {
        await route.continue();
      } else {
        tab.#refused.push(target);
        await route.abort("blockedbyclient");
      }
    });
    return tab;
  }

  #full(address: string): string {
    return address.startsWith("/") ? `${this.#origin}${address}` : address;
  }

  async goto(address: string): Promise<void> {
    const answer = await this.#page.goto(this.#full(address), { waitUntil: "load" });
    if (answer !== null) this.#headers = await answer.allHeaders();
  }

  async reload(): Promise<void> {
    const answer = await this.#page.reload({ waitUntil: "load" });
    if (answer !== null) this.#headers = await answer.allHeaders();
  }

  async back(): Promise<void> {
    // A step back within the page loads no document, and gives no answer.
    const answer = await this.#page.goBack({ waitUntil: "commit" });
    if (answer !== null) this.#headers = await answer.allHeaders();
  }

  async forward(): Promise<void> {
    const answer = await this.#page.goForward({ waitUntil: "commit" });
    if (answer !== null) this.#headers = await answer.allHeaders();
  }

  async address(): Promise<string> {
    const url = new URL(this.#page.url());
    return `${url.pathname}${url.search}${url.hash}`;
  }

  async wait(selector: string): Promise<void> {
    await this.#page.waitForSelector(selector, { state: "attached" });
  }

  async waitAddress(address: string): Promise<void> {
    try {
      await this.#page.waitForFunction((want) => `${location.pathname}${location.search}${location.hash}` === want, address);
    } catch {
      throw new Error(`the address did not become ${address}: it is ${await this.address()}`);
    }
  }

  async waitFor<T>(test: (value: T) => boolean, value: T): Promise<void> {
    try {
      // The value is JSON, which the page gets as it is.
      await this.#page.waitForFunction(test as (value: unknown) => boolean, value);
    } catch (error) {
      throw new Error(`the page did not come to ${test.toString()} of ${JSON.stringify(value)} within ${BOUND_MS} ms, at ${await this.address()}`, { cause: error });
    }
  }

  texts(selector: string): Promise<string[]> {
    return this.#page.$$eval(selector, (elements) => elements.map((element) => (element.textContent ?? "").trim()));
  }

  attribute(selector: string, name: string): Promise<string | null> {
    return this.#page.locator(selector).first().getAttribute(name);
  }

  async click(selector: string): Promise<void> {
    await this.#page.locator(selector).click();
  }

  async point(selector: string, across = 0): Promise<void> {
    const box = await this.#page.locator(selector).boundingBox();
    if (box === null) throw new Error(`${selector} is not drawn, so the pointer cannot go there`);
    await this.#page.mouse.move(box.x + box.width / 2 + across, box.y + box.height / 2);
  }

  async away(): Promise<void> {
    await this.#page.mouse.move(-5, -5);
  }

  async pointer(way: "down" | "up"): Promise<void> {
    await this.#page.mouse[way]();
  }

  async press(key: string): Promise<void> {
    await this.#page.keyboard.press(key);
  }

  async key(way: "down" | "up", key: string): Promise<void> {
    await this.#page.keyboard[way](key);
  }

  async focus(selector: string): Promise<void> {
    await this.#page.locator(selector).focus();
  }

  async focused(): Promise<Focused> {
    const { tag, ringed } = await this.#page.evaluate(focusInPage);
    if (tag === "") return { role: "none", name: "", ringed };
    const snapshot = await this.#page.locator("*:focus").ariaSnapshot();
    // The first line is `- role "name"`, quoted in YAML's single quotes where the name holds a
    // colon: `- 'button "projects: all"'`.
    let line = (snapshot.split("\n")[0] ?? "").replace(/^- /, "");
    if (line.startsWith("'")) line = line.slice(1, line.lastIndexOf("'")).replaceAll("''", "'");
    const found = /^([a-z]+)(?: "((?:[^"\\]|\\.)*)")?/.exec(line);
    return { role: found?.[1] ?? tag, name: (found?.[2] ?? "").replace(/\\(.)/g, "$1"), ringed };
  }

  async aria(selector: string, without?: string): Promise<string> {
    if (without === undefined) return this.#page.locator(selector).ariaSnapshot();
    // Hidden from the tree while it is read, and shown again after it.
    await this.#page.locator(without).evaluateAll((found) => {
      for (const element of found.filter((one) => !one.hasAttribute("aria-hidden"))) {
        element.setAttribute("aria-hidden", "true");
        element.setAttribute("data-left-out", "");
      }
    });
    try {
      return await this.#page.locator(selector).ariaSnapshot();
    } finally {
      await this.#page.locator("[data-left-out]").evaluateAll((found) => {
        for (const element of found) {
          element.removeAttribute("aria-hidden");
          element.removeAttribute("data-left-out");
        }
      });
    }
  }

  contrast(): Promise<LowContrast[]> {
    return this.#page.evaluate(contrastInPage);
  }

  async scheme(scheme: "light" | "dark"): Promise<void> {
    await this.#page.emulateMedia({ colorScheme: scheme });
  }

  async size(width: number, height: number): Promise<void> {
    await this.#page.setViewportSize({ width, height });
  }

  overflow(containers: string, unbroken: string): Promise<string[]> {
    return this.#page.evaluate(overflowInPage, [containers, unbroken] as [string, string]);
  }

  read(table: Table): Promise<Row[]> {
    return this.#page.evaluate(readInPage, table);
  }

  async until(shown: Shown[], ...or: Shown[][]): Promise<void> {
    try {
      await this.#page.waitForFunction(showsInPage, [shown, ...or]);
    } catch (error) {
      for (const { table, rows } of shown) {
        const read = await this.read(table).catch(() => null);
        if (JSON.stringify(read) !== JSON.stringify(rows)) {
          const text = await this.#page.evaluate(() => document.body.innerText.slice(0, 600)).catch(() => "");
          throw new Error(
            `the part ${table.name} did not show what the API gives within ${BOUND_MS} ms.\nThe API gives:\n${JSON.stringify(rows, null, 1)}\nThe page shows:\n${JSON.stringify(read, null, 1)}\nThe page reads, at ${await this.address()}:\n${text}`,
          );
        }
      }
      throw error;
    }
  }

  run<T>(act: string | ((value: never) => T | Promise<T>), value?: unknown): Promise<T> {
    return this.#page.evaluate(act as string | ((value: unknown) => T | Promise<T>), value) as Promise<T>;
  }

  requests(): Sent[] {
    return [...this.#sent];
  }

  refused(): string[] {
    return [...this.#refused];
  }

  errors(): string[] {
    return [...this.#errors];
  }

  violations(): string[] {
    const violations = this.#violations;
    this.#violations = [];
    return violations;
  }

  headers(): Record<string, string> {
    return { ...this.#headers };
  }

  async picture(file: string): Promise<void> {
    await this.#page.screenshot({ path: file, fullPage: true, animations: "disabled" });
  }

  async close(): Promise<void> {
    await this.#page.close();
  }
}
