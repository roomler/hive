// The browser flows of the Cockpit, run by `just ui-ends <engine>` against the mock or the daemon
// (`../../kit/ends/servers.ts`), on the four sample runs of the cockpit mock, `export-214`, `ep-7`,
// `nightly-import` and `ep-8-plan`, the filter on `project-moved`, the one golden log with a tree of
// projects, and the figures of Cache on `cache`, the one whose sessions hold a cache that goes cold.
// A flow that the engine cannot run is a failure, never a test passed over.
//
// Each flow compares the page with the oracle (`../../kit/ends/oracle.ts`), which asks the API
// itself, and waits for a state of the page within the bound of the kit, never for a span of time.
// The page makes its figures at the time of its answers, the time of the checkpoint, and moves
// them on at the next whole minute of that time; the oracle gives the page at both times, so no
// flow depends on the time of the machine, nor on when the minute turns while it looks. The browser
// runs in a zone that no golden log names, so none depends on the zone of the machine either.
//
// Each time a flow finds the page equal to the oracle, it holds that the page asked the runs that
// ended today since the start of the day of the answers in the zone of the installation, the time
// that the oracle asked them since (D48). No golden log of the kit holds a run that started before
// its day and ended in it: in each the zone is UTC and every run that ended started on the day it
// ended. So what such a run shows is held by the model test of the Cockpit, on answers of its own.
// Where the oracle asked whether any run ever ended, since the page held nothing else (D49), the
// flow holds that the page asked it too, and where the oracle did not, that the last load of the
// page did not. No golden log holds a day after its runs, so the model test of the Cockpit holds
// what the page shows on such a day.
//
// With `HIVE_PICTURES=<folder outside the checkout>`, the first flow writes a picture of each
// checkpoint of the sample runs, with every ended run of the day opened, in the light and the dark
// scheme, into the folder of its engine there, for the person's comparison with the mock that they
// reviewed (D12). It writes none where the variable is not set, and refuses a folder inside the
// checkout: no picture enters the repository.

import assert from "node:assert/strict";
import { mkdirSync, readFileSync } from "node:fs";
import { isAbsolute, join, relative } from "node:path";
import { test, type TestContext } from "node:test";
import { fileURLToPath } from "node:url";

import { PAGE_POLICY, POLICY } from "../../../src/shell/door/policy.ts";
import { nextMinute } from "../../../src/shell/words.ts";
import { BOUND_MS, type Browser, engineOf, type Tab, type Table } from "../../kit/ends/driver.ts";
import { cockpit, type Expected, NOTHING_SENTENCE, openButtons, PARTS } from "../../kit/ends/oracle.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { chosen, mock, opening, type Server, server } from "../../kit/ends/servers.ts";

/** The golden logs of the sample runs. */
export const SAMPLES = ["export-214", "ep-7", "nightly-import", "ep-8-plan"] as const;

/** The golden log with a tree of projects, on which the filter narrows. */
const TREE = "project-moved";

/** The golden log whose sessions hold a cache that goes warm and cold, whose rows of Cache and cells
 * of a cache the flow of the figures holds, at checkpoints between two whole minutes too. */
const CACHE = "cache";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The root of the checkout. */
const ROOT = fileURLToPath(new URL("../../../..", import.meta.url));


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
    await tab.picture(join(PICTURES, `${name}-${scheme}.png`));
  }
  await tab.scheme("light");
}

/** The checkpoints of a golden log, by `after`, with their time, in their order. */
function timed(log: string): { after: number; at: string }[] {
  const views = JSON.parse(readFileSync(join(ROOT, "crates", "hive-testkit", "logs", log, "views.json"), "utf8")) as {
    checkpoints: { after: number; at: string }[];
  };
  return views.checkpoints;
}

/** The checkpoints of a golden log, by `after`, in their order. */
function checkpoints(log: string): number[] {
  return timed(log).map((checkpoint) => checkpoint.after);
}

/** A server on `log` and a browser of the engine, both ended when `body` ends or fails. At the
 * end, no request of any tab went to another origin, none reached the network past the loopback,
 * no script of the page failed, and the page broke no rule of its policy. */
async function within(log: string, body: (server: Server, browser: Browser, tabs: Tab[]) => Promise<void>, begins: () => Promise<Server> = () => server(log)): Promise<void> {
  const running = await begins();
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

/** A new tab of the browser on the server's origin, kept for the checks at the end. */
async function tabOf(running: Server, browser: Browser, tabs: Tab[]): Promise<Tab> {
  const tab = await browser.tab(running.origin);
  tabs.push(tab);
  return tab;
}

/** Releases the log of the mock to a checkpoint. */
async function release(running: Server, after: number): Promise<void> {
  if (running.release === undefined) throw new Error("this flow steps through a log, which only the mock does");
  await running.release(after);
}

/** Opens the Cockpit with a new code, as `hive open` does. */
async function open(running: Server, tab: Tab, projects: string[] | null = null): Promise<void> {
  await tab.goto(opening("cockpit", await running.code(), projects));
}

/** Waits until the page shows what the oracle gives, and gives that. */
async function shows(tab: Tab, running: Server, projects: string[] | null = null, opened?: ReadonlySet<string>): Promise<Expected> {
  const expected = await cockpit(running, { projects, ...(opened === undefined ? {} : { opened }) });
  // The page shows its answers at their time, or, where the minute of that time turned before the
  // engine looked, at the next whole minute.
  await tab.until(expected.shown, expected.next);
  const ended = tab
    .requests()
    .map((sent) => new URL(sent.target))
    .filter((url) => url.pathname === "/v1/runs" && url.searchParams.get("ended") === "true");
  // The page of one with no time, which asks whether any run ever ended, is asked after the list
  // of the runs that ended today, and only by a load that holds nothing else (D49).
  const ever = (url: URL): boolean => url.searchParams.get("limit") === "1" && !url.searchParams.has("ended_since");
  const today = ended.filter((url) => !ever(url)).at(-1);
  assert.equal(today?.searchParams.get("ended_since"), expected.endedSince, "the page asks the runs that ended since the start of its day");
  if (expected.everAsked) assert.ok(ever(ended.at(-1)!), "the page, holding nothing else, asks last whether any run ever ended");
  else assert.ok(ended.length > 0 && !ever(ended.at(-1)!), "the page, holding something, asks nothing more");
  return expected;
}

/** Opens the tree of every ended run of today by its button, and waits for the page to show them. */
async function openEnded(tab: Tab, running: Server, expected: Expected, projects: string[] | null = null): Promise<void> {
  if (expected.ended.length === 0) return;
  for (const button of openButtons(expected)) await tab.click(button);
  await shows(tab, running, projects, new Set(expected.ended));
}

/** The id of a project of the server by its path. */
async function projectAt(running: Server, path: string): Promise<string> {
  const projects = (await running.ask("/v1/projects")) as { items: { path: string; project: { id: string } }[] };
  const found = projects.items.find((view) => view.path === path);
  if (found === undefined) throw new Error(`no project at ${path}`);
  return found.project.id;
}

/** The selector of the box of a project in the filter. */
const box = (project: string): string => `#filter-list label[data-id="${project}"] input`;

/** The button of the filter. */
const FILTER = ".head .filter > button.named";

/** The links of the tabs that are built, and the link of the Cockpit among them. */
const TAB_LINKS = "nav.tabs a";
const COCKPIT_LINK = 'nav.tabs a[href^="/ui/cockpit"]';

test("each panel shows the numbers of the API for every sample run at every checkpoint, and for the caches", async () => {
  // The cache log holds checkpoints between two whole minutes, at which the page makes its figures
  // at the time of its answers and not at the minute below it.
  assert.ok(timed(CACHE).some((checkpoint) => Date.parse(checkpoint.at) % 60_000 !== 0), "a checkpoint between two whole minutes");
  for (const log of [...SAMPLES, CACHE]) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      let opened = false;
      for (const after of checkpoints(log)) {
        await release(running, after);
        if (opened) await tab.reload();
        else await open(running, tab);
        opened = true;
        const expected = await shows(tab, running);
        await openEnded(tab, running, expected);
        await pictures(tab, `${log}-${after}`);
      }
    });
  }
});

// Without the parts of other blocks, which each block holds in flows of its own.
test("the page at each checkpoint equals its snapshot of roles and names", async (t) => {
  for (const log of SAMPLES) {
    await t.test(log, async (t: TestContext) => {
      await within(log, async (running, browser, tabs) => {
        const tab = await tabOf(running, browser, tabs);
        let opened = false;
        for (const after of checkpoints(log)) {
          await release(running, after);
          if (opened) await tab.reload();
          else await open(running, tab);
          opened = true;
          await shows(tab, running);
          t.assert.snapshot(`${log} after ${after}\n${await tab.aria("main", "[data-part]")}`, { serializers: [(text) => String(text)] });
        }
      });
    });
  }
});

test("the page moves its figures on at the next whole minute of the daemon's time", async () => {
  // The checkpoint of the cache log nearest before a whole minute, which the page reaches within
  // the bound of one wait.
  const [checkpoint] = timed(CACHE).sort((a, b) => nextMinute(Date.parse(a.at)) - Date.parse(a.at) - (nextMinute(Date.parse(b.at)) - Date.parse(b.at)));
  const left = nextMinute(Date.parse(checkpoint!.at)) - Date.parse(checkpoint!.at);
  assert.ok(left < BOUND_MS / 2, `the minute turns ${left} ms after the checkpoint`);
  await within(CACHE, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoint!.after);
    await open(running, tab);
    const expected = await shows(tab, running);
    assert.notDeepEqual(expected.next, expected.shown, "the minute changes what the page shows");
    // The page shows the next minute once the daemon's time reached it, and not a minute after its
    // load.
    await tab.until(expected.next);
  });
});

test("a log released while the page is open ends on the figures of its last checkpoint", async () => {
  for (const log of SAMPLES) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      const [first, ...rest] = checkpoints(log);
      await release(running, first!);
      await open(running, tab);
      await shows(tab, running);
      for (const after of rest) {
        await release(running, after);
        await shows(tab, running);
      }
      const documents = tab.requests().filter((sent) => sent.page === "" && new URL(sent.target).pathname.startsWith("/ui/"));
      assert.equal(documents.length, 1, "the page was loaded once, and every later figure came by the live stream");
    });
  }
});

test("how far an answer came is read again with no event, which draws its word, takes no focus and asks the inbox alone", async () => {
  const LOG = "export-214";
  await within(LOG, async (running, browser, tabs) => {
    const [before, last] = checkpoints(LOG).slice(-2) as [number, number];
    await release(running, before);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await tab.wait(".cockpit[data-cursor] .panel.needs");
    // No golden log says what became of an answer, so the page reads an item of its last checkpoint as answered now, its
    // answer as far as the flow says, for as long as the flow says one.
    await tab.run(`{
      globalThis.word = "on_its_way";
      const json = Response.prototype.json, text = Response.prototype.text;
      const other = (body, url) => {
        if (new URL(url).pathname !== "/v1/inbox") return body;
        const [first, ...rest] = body.items;
        if (first === undefined) return body;
        if (globalThis.word === null) return { ...body, items: rest };
        globalThis.since ??= body.at;
        const answer = { event: first.item, at: globalThis.since, by: { kind: "person", person: first.item }, choice: 0, went: { kind: globalThis.word } };
        return { ...body, items: [{ ...first, state: "answered", answer }, ...rest] };
      };
      Response.prototype.json = async function () { return other(await json.call(this), this.url); };
      Response.prototype.text = async function () { const body = await text.call(this); try { return JSON.stringify(other(JSON.parse(body), this.url)); } catch { return body; } };
      null
    }`);
    await release(running, last);
    const [item] = ((await running.ask("/v1/inbox")) as { items: { item: string }[] }).items;
    const row = `.cockpit .panel.needs li[data-id="${item!.item}"]`;
    const says = (word: string): Promise<unknown> => tab.waitFor(([of, want]) => [...document.querySelectorAll(`${of} .note`)].some((note) => note.textContent === want), [`${row}`, word] as const);
    await says("on its way to the session");
    const counted = async (): Promise<string> => (await tab.texts("#needs-title"))[0]!;
    const rows = (await tab.texts(".cockpit .panel.needs > ol > li")).length;
    const count = await counted();

    // The session of the row keeps its buttons, and the one that has the focus keeps it.
    const stop = `${row} button[aria-label^="Stop "]`;
    await tab.focus(stop);
    const focused = await tab.focused();
    assert.equal(focused.role, "button");
    /** Lets the answer come as far as `word`, waits until the row says `note`, and gives the routes asked for it. */
    const comes = async (word: string, note: string): Promise<string[]> => {
      const asked = tab.requests().length;
      await tab.run(`globalThis.word = ${JSON.stringify(word)}; null`);
      await says(note);
      return [...new Set(tab.requests().slice(asked).map((sent) => new URL(sent.target).pathname))];
    };
    // The events of the release may still bring a load of the lists. Once they brought the last, no event comes.
    let asks: string[] = [];
    for (let turn = 0; turn < 10 && asks.join() !== "/v1/inbox"; turn += 1) {
      asks = await (turn % 2 === 0 ? comes("not_reached", "not in the session yet, and given again by itself") : comes("on_its_way", "on its way to the session"));
    }
    assert.deepEqual(asks, ["/v1/inbox"], "the inbox alone is asked");
    for (const [word, note] of [["needs_words", "not given, as the call asks a question, which a yes does not answer"], ["a_later_word", "how far it came is not known to this page, so look at the session"]] as const) {
      assert.deepEqual(await comes(word, note), ["/v1/inbox"]);
      assert.notEqual(await counted(), count, "it waits for the person again");
      assert.deepEqual(await tab.focused(), focused);
    }
    assert.equal((await tab.texts(".cockpit .panel.needs > ol > li")).length, rows, "its session stands once");
    // The item leaves with the answer that arrived.
    await tab.run("globalThis.word = null; null");
    await tab.waitFor((of) => document.querySelector(of) === null, row);
  });
});

test("the filter set to one project changes every panel and survives a reload", async () => {
  await within(TREE, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(TREE).at(-1)!);
    await open(running, tab);
    const whole = await shows(tab, running);
    const billing = await projectAt(running, "internal/billing");
    await tab.click(FILTER);
    await tab.click(box(billing));
    await tab.waitAddress(`/ui/cockpit?project=${billing}`);
    const narrowed = await shows(tab, running, [billing]);
    // The tree log narrows Needs you, Runs with their agents and Spend, the titles that count them,
    // and the head that names the choice. It holds no account and no cache, which a sample run
    // below holds.
    changes(whole, narrowed, [PARTS.head, PARTS.titles, PARTS.needs, PARTS.runs, PARTS.agents, PARTS.spend]);
    await tab.reload();
    assert.equal(await tab.address(), `/ui/cockpit?project=${billing}`);
    await shows(tab, running, [billing]);
  });
  for (const log of SAMPLES) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      await release(running, checkpoints(log).at(-1)!);
      await open(running, tab);
      const whole = await shows(tab, running);
      const project = (await projectsOf(running))[0]!;
      await tab.click(FILTER);
      await tab.click(box(project));
      await tab.waitAddress(`/ui/cockpit?project=${project}`);
      const narrowed = await shows(tab, running, [project]);
      // A sample run holds one project, so its panels show the same rows narrowed, but for the
      // head, and for Limits, which keep each window whole and add the share of the chosen
      // project, where the log knows an account.
      const accounts = whole.shown.find((one) => one.table === PARTS.limits)!.rows.length;
      changes(whole, narrowed, accounts > 0 ? [PARTS.head, PARTS.limits] : [PARTS.head]);
      await tab.reload();
      await shows(tab, running, [project]);
    });
  }
});

/** Holds that the oracle narrowed changes each of `parts` against the whole, and no other: the
 * page, which shows the oracle's rows, changes them as well. */
function changes(whole: Expected, narrowed: Expected, parts: Table[]): void {
  const changed = whole.shown.filter((one, at) => JSON.stringify(one.rows) !== JSON.stringify(narrowed.shown[at]?.rows)).map((one) => one.table.name);
  assert.deepEqual(changed, parts.map((part) => part.name), "the narrowing changes these parts of the page");
}

/** The ids of the projects of the server, in the order of its tree. */
async function projectsOf(running: Server): Promise<string[]> {
  const projects = (await running.ask("/v1/projects")) as { items: { project: { id: string } }[] };
  return projects.items.map((view) => view.project.id);
}

test("the filter holds across the tabs and going back restores the choice before", async () => {
  await within(TREE, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(TREE).at(-1)!);
    await open(running, tab);
    await shows(tab, running);
    const internal = await projectAt(running, "internal");
    const website = await projectAt(running, "clients/website");
    await tab.click(FILTER);
    await tab.click(box(internal));
    await tab.waitAddress(`/ui/cockpit?project=${internal}`);
    await shows(tab, running, [internal]);
    await tab.click(box(website));
    await tab.waitAddress(`/ui/cockpit?project=${internal},${website}`);
    await shows(tab, running, [internal, website]);
    await tab.press("Escape");
    // The link of a tab keeps the choice. The Cockpit is the first of the tabs that are built,
    // and each other tab is the block's own that builds it.
    assert.equal((await tab.texts(TAB_LINKS))[0], "Cockpit");
    assert.equal(await tab.attribute(COCKPIT_LINK, "href"), `/ui/cockpit?project=${internal},${website}`);
    await tab.click(COCKPIT_LINK);
    await tab.waitAddress(`/ui/cockpit?project=${internal},${website}`);
    await shows(tab, running, [internal, website]);
    await tab.back();
    await tab.waitAddress(`/ui/cockpit?project=${internal}`);
    await shows(tab, running, [internal]);
    await tab.back();
    await tab.waitAddress("/ui/cockpit");
    await shows(tab, running);
  });
});

test("where within a tab the address is stands through the door, the filter, a reload and Back, and the link of a tab goes to its start", async () => {
  await within(TREE, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(TREE).at(-1)!);
    // The Cockpit names nothing within itself, and shows the same wherever within it the address is.
    const inside = "/ui/cockpit/r%201/a1";
    await tab.goto(`${inside}#code=${encodeURIComponent(await running.code())}`);
    await shows(tab, running);
    assert.equal(await tab.address(), inside, "the code leaves, and the path stays");
    const billing = await projectAt(running, "internal/billing");
    await tab.click(FILTER);
    await tab.click(box(billing));
    await tab.waitAddress(`${inside}?project=${billing}`);
    await shows(tab, running, [billing]);
    await tab.reload();
    assert.equal(await tab.address(), `${inside}?project=${billing}`);
    await shows(tab, running, [billing]);
    assert.equal(await tab.attribute(COCKPIT_LINK, "href"), `/ui/cockpit?project=${billing}`);
    await tab.click(COCKPIT_LINK);
    await tab.waitAddress(`/ui/cockpit?project=${billing}`);
    await shows(tab, running, [billing]);
    await tab.back();
    await tab.waitAddress(`${inside}?project=${billing}`);
    await shows(tab, running, [billing]);
    await tab.back();
    await tab.waitAddress(inside);
    await shows(tab, running);
    // An address within a tab that is not shown stands for the start of the first tab shown.
    await tab.goto(`/ui/elsewhere/r1?project=${billing}`);
    await tab.waitAddress(`/ui/cockpit?project=${billing}`);
    await shows(tab, running, [billing]);
  });
});

test("the page makes no request outside its origin and works with the network cut", async () => {
  for (const log of SAMPLES) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      const [first, ...rest] = checkpoints(log);
      await release(running, first!);
      await open(running, tab);
      await shows(tab, running);
      await release(running, rest.at(-1)!);
      await shows(tab, running);
      const origins = new Set(tab.requests().map((sent) => new URL(sent.target).origin));
      assert.deepEqual([...origins], [running.origin], "every request of the page went to its own origin");
      assert.ok(
        tab.requests().some((sent) => new URL(sent.target).pathname === "/v1/events/live"),
        "the page followed the live stream through its own origin",
      );
    });
  }
});

test("the page carries its policy, and the daemon sends it as a header", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    assert.equal(
      await tab.attribute('head > meta[http-equiv="Content-Security-Policy"]', "content"),
      PAGE_POLICY,
      "the build writes the policy into the page",
    );
    assert.equal(await tab.run<number>('document.head.querySelector(\'meta[http-equiv="Content-Security-Policy"]\') === document.head.firstElementChild ? 1 : 0'), 1, "the policy stands first in the head");
    if (chosen() === "daemon") assert.equal(tab.headers()["content-security-policy"], POLICY, "the daemon sends the policy as a header");
    // The engine holds the page to its policy: a connection to another origin and an inline script
    // are refused before they leave the page, and the engine says which rule refused them.
    const refused = await tab.run<{ fetched: string; script: boolean; rules: string[] }>(`new Promise((done) => {
      const rules = [];
      document.addEventListener("securitypolicyviolation", (event) => rules.push(event.effectiveDirective));
      const script = document.createElement("script");
      script.textContent = "window.hiveInline = true";
      document.head.append(script);
      fetch("http://127.0.0.2:9/", { cache: "no-store" }).then(
        () => done({ fetched: "answered", script: window.hiveInline === true, rules }),
        () => setTimeout(() => done({ fetched: "refused", script: window.hiveInline === true, rules }), 0),
      );
    })`);
    assert.equal(refused.fetched, "refused");
    assert.equal(refused.script, false, "an inline script did not run");
    assert.ok(refused.rules.includes("connect-src"), `the policy refused the connection: ${refused.rules.join(", ")}`);
    assert.ok(refused.rules.some((rule) => rule.startsWith("script-src")), `the policy refused the inline script: ${refused.rules.join(", ")}`);
    assert.deepEqual(tab.refused(), [], "the connection that the policy refused never left the page");
    // The kit saw both, and the page itself broke no rule before them.
    const seen = tab.violations();
    assert.deepEqual(seen.map((violation) => violation.split(" ")[0]!.replace(/-elem$/, "")).sort(), ["connect-src", "script-src"], `the kit sees each breach: ${seen.join(", ")}`);
  });
});

test("every control is reached with the keyboard in the order of the page, with its ring drawn", async () => {
  await within("nightly-import", async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints("nightly-import").at(-1)!);
    await open(running, tab);
    const expected = await shows(tab, running);
    assert.ok(expected.ended.length > 0, "the checkpoint holds an ended run, whose button the walk reaches");
    const names = (await running.ask("/v1/runs?ended=true&limit=50")) as { items: { run: { id: string; name: string } }[] };
    const ended = expected.ended.map((id) => `button ${names.items.find((view) => view.run.id === id)!.run.name}`);
    const links = (await tab.texts(TAB_LINKS)).map((name) => `link ${name}`);
    assert.equal(links[0], "link Cockpit");
    // The foot of Needs you has a button more where files declare standing rules, once those are read.
    await tab.wait(".cockpit:not(:has(.standing[aria-busy=true]))");
    const rules = (await tab.texts(".cockpit .panel.needs .standing > button")).map((name) => `button ${name}`);
    // The foot of Runs has one where a session may be started from the Cockpit.
    const starts = (await tab.texts(".cockpit .panel.runs .new-session > button")).map((name) => `button ${name}`);
    const controls = ["link Skip to the tab", "button projects: all", ...links, ...rules, ...ended, ...starts];
    // WebKit off Linux may walk the buttons and the boxes alone, as Safari does where the person
    // did not ask for every item: its walk then holds every control of the page but the links.
    const want = browser.walksLinks ? controls : controls.filter((control) => !control.startsWith("link "));
    const walked: string[] = [];
    for (let step = 0; step < want.length; step += 1) {
      await tab.press("Tab");
      const focus = await tab.focused();
      walked.push(`${focus.role} ${focus.name}`);
      assert.ok(focus.ringed, `the ring of the focus is drawn on ${focus.role} ${focus.name}`);
    }
    assert.deepEqual(walked, want, "the walk reaches every control in the order of the page");
    await tab.press("Tab");
    // Past the last control the focus leaves the page (Chromium, WebKit), or stays where it is where
    // the engine has nowhere else to put it (Firefox without a window): no control is left.
    const after = await tab.focused();
    const past = `${after.role} ${after.name}`;
    assert.ok(after.role === "none" || past === want.at(-1), `the walk ends after the last control of the page, and reached ${past}`);
    for (let step = want.length - (after.role === "none" ? 1 : 2); step >= 0; step -= 1) {
      await tab.press("Shift+Tab");
      const focus = await tab.focused();
      assert.equal(`${focus.role} ${focus.name}`, want[step], "the walk back meets each control again");
    }
    // The walk back ends on its first control. The filter opens and closes from the keyboard, and
    // gives the focus back to its button.
    if (browser.walksLinks) await tab.press("Tab");
    const filter = await tab.focused();
    assert.equal(`${filter.role} ${filter.name}`, "button projects: all");
    await tab.press("Enter");
    assert.equal(await tab.attribute(FILTER, "aria-expanded"), "true");
    await tab.press("Tab");
    const inside = await tab.focused();
    assert.equal(inside.role, "checkbox", "the first control of the open filter is the box of a project, since all are shown");
    assert.ok(inside.ringed, "the ring is drawn on the box of a project");
    await tab.press("Escape");
    assert.equal(await tab.attribute(FILTER, "aria-expanded"), "false");
    const back = await tab.focused();
    assert.equal(`${back.role} ${back.name}`, "button projects: all", "Esc gives the focus back to the button of the filter");
    if (browser.walksLinks) {
      // The skip link takes the focus to the tab, and the next controls from there are the button of
      // the rules, where there is one, and that of the ended run.
      await tab.press("Shift+Tab");
      await tab.press("Enter");
      assert.equal((await tab.focused()).role, "main");
    }
    for (const rule of rules) {
      await tab.press("Tab");
      const focus = await tab.focused();
      assert.equal(`${focus.role} ${focus.name}`, rule);
    }
    await tab.press("Tab");
    const run = await tab.focused();
    assert.equal(`${run.role} ${run.name}`, ended.at(-1));
    // The ended run opens from the keyboard.
    await tab.press("Enter");
    await shows(tab, running, null, new Set(expected.ended.slice(-1)));
  });
});

/** A path of a project that no golden log names and that holds no place to break a line, which the
 * flow at 320 pixels writes into the names of the page. */
const LONG_PATH = "clients/an-invented-client-with-a-long-name/media-pipeline-transcoding";

/** The containers that nothing leaves at 320 pixels, and the figures that keep their line. */
const CONTAINERS = ".head, .tabs, .cockpit .summary, .cockpit .panel";
const FIGURES = [
  ".cockpit .spend td",
  ".cockpit .limits dd > span",
  // A note of an item is a text of a few words, which may break at a blank.
  ".cockpit .needs li > span:not(.who):not(.name):not(.note)",
  ".cockpit .cache li > span:not(.who):not(.name)",
  ".cockpit .cache .today > span",
].join(", ");

test("at 320 pixels nothing leaves a panel or the page, and a long name wraps while the figures keep their line", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    await release(running, checkpoints(SAMPLES[0]).at(-1)!);
    const tab = await tabOf(running, browser, tabs);
    await tab.size(320, 800);
    await open(running, tab);
    await shows(tab, running);
    assert.deepEqual(await tab.overflow(CONTAINERS, FIGURES), [], "the page as the API gives it");
    // Each name of a panel takes a long path, as a deep tree of projects gives: Spend, Needs you,
    // Cache, Limits and the head.
    await tab.run(`for (const name of document.querySelectorAll(".cockpit .spend tbody th[scope=row], .cockpit .needs .who, .cockpit .needs .name, .cockpit .cache .who, .cockpit .cache .name, .cockpit .limits h3, .cockpit .summary > span:nth-child(3)")) name.textContent = ${JSON.stringify(LONG_PATH)}; null`);
    assert.deepEqual(await tab.overflow(CONTAINERS, FIGURES), [], "the page with long names");
  });
});

test("the events of the log that are not known are said in both schemes and at every width, and go from a page that stays open", async () => {
  const LOG = SAMPLES[0];
  await within(LOG, async (running, browser, tabs) => {
    const [before, some, last] = checkpoints(LOG).slice(-3) as [number, number, number];
    await release(running, before);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    const line = ".cockpit .panel.needs > .lost";
    assert.deepEqual(await tab.texts(line), []);
    // The mock's log is whole, so the page reads the number of the flow in the answer of the installation.
    await tab.run(`{
      globalThis.unknown = 23;
      const json = Response.prototype.json, text = Response.prototype.text;
      const other = (body, url) => (new URL(url).pathname === "/v1/installation" && globalThis.unknown > 0 ? { ...body, unknown_events: globalThis.unknown } : body);
      Response.prototype.json = async function () { return other(await json.call(this), this.url); };
      Response.prototype.text = async function () { const body = await text.call(this); try { return JSON.stringify(other(JSON.parse(body), this.url)); } catch { return body; } };
      null
    }`);
    await release(running, some);
    await tab.wait(line);
    const [said] = await tab.texts(line);
    assert.match(said!, /^23 log events not known, .*: hive db check names them\. Meanwhile .* your yes\.$/);
    for (const width of [320, 390, 1280]) {
      await tab.size(width, 800);
      assert.deepEqual(await tab.overflow(CONTAINERS, FIGURES), [], `${width}`);
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `${width}, ${scheme}`);
      }
      await pictures(tab, `lost-${width}`);
    }
    // A reader of the screen comes to it behind the title of the panel and before what waits, as to a text of its own.
    const [, title, next] = (await tab.aria(".cockpit .panel.needs", "[data-part]")).split("\n").map((role) => role.trim());
    assert.match(title!, /^- heading "Needs you/);
    assert.ok(next!.startsWith("- paragraph: ") && next!.includes(said!), next);

    await tab.run("globalThis.unknown = 0; null");
    await release(running, last);
    await tab.waitFor((of) => document.querySelector(of) === null, line);
    await shows(tab, running);
  });
});

/** A command of eight lines, whose last one matters most. */
const SCRIPT = [
  "cd /srv/shop-backend && git fetch origin",
  "git checkout main && git pull --ff-only",
  "cargo build --release --workspace",
  "cp target/release/shop /usr/local/bin/",
  "systemctl restart shop-backend.service",
  "curl -fsS localhost:8080/health || exit 1",
  "ls -la /srv/shop-backend/target/old",
  "rm -rf /srv/shop-backend/target/old",
].join("\n");

/** What a box of an agent's words shows, read in the page. */
interface Boxed {
  /** Whether a part of the text is out of sight. */
  hides: boolean;
  /** Whether the page says so. */
  says: boolean;
  /** Whether the keys reach the box. */
  focus: boolean;
  /** Whether the label of the box stands above it, and not beside it. */
  below: boolean;
  /** The share of the width of the words of the item that the box takes. */
  share: number;
}

test("a part of an agent's words that is out of sight is said at every width, and no words pass for what Hive says", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    await release(running, checkpoints(SAMPLES[0]).at(-1)!);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    const said = ".cockpit .needs li[data-id] > .said";
    assert.ok((await tab.texts(`${said} .options .words`)).length >= 2, "an item with options waits");
    /** Writes each text into every box of its kind: the question, the option and what follows. */
    const write = (question: string, option: string, then: string): Promise<unknown> =>
      tab.run(`for (const [at, text] of ${JSON.stringify([question, option, then])}.entries()) for (const box of document.querySelectorAll([":scope", ".options li > .box:nth-child(2)", ".options li > .box:nth-child(4)"].map((each) => each === ":scope" ? "${said} > .box .words > p" : "${said} " + each + " .words > p")[at])) box.textContent = text; null`);
    /** Waits until what the page says of every box is what the box shows. */
    const settled = (): Promise<void> =>
      tab.waitFor((boxes) => [...document.querySelectorAll<HTMLElement>(boxes)].every((box) => box.scrollHeight > box.clientHeight + 1 === (box.parentElement!.querySelector(".rest") !== null)), `${said} .words`);
    const boxes = (): Promise<Boxed[]> =>
      tab.run(`[...document.querySelectorAll("${said} .words")].map((box) => {
        const label = box.parentElement.previousElementSibling, whole = box.closest(".said").getBoundingClientRect(), at = box.getBoundingClientRect();
        return { hides: box.scrollHeight > box.clientHeight + 1, says: box.parentElement.querySelector(".rest") !== null, focus: box.tabIndex === 0,
          below: label === null || label.getBoundingClientRect().bottom <= at.top + 1, share: at.width / Math.min(whole.width, parseFloat(getComputedStyle(box).maxWidth)) };
      })`);
    for (const width of [320, 390, 1280]) {
      await tab.size(width, 800);
      // Whether a text that wraps fits its box depends on the fonts of the system, so a text says here
      // that it is out of sight only where it is on every font: by its lines, or by far.
      for (const [question, option, then, some] of [
        [SCRIPT, SCRIPT, "\u6f22".repeat(340), null],
        [SCRIPT, SCRIPT, "\u6f22".repeat(2000), true],
        ["List the files?" + "\n".repeat(20) + "rm -rf build", "Yes", "It goes on.", true],
        ["Go on?", "Yes", "It goes on.", false],
      ] as const) {
        await write(question, option, then);
        await settled();
        const shown = await boxes();
        if (some !== null) assert.equal(shown.some((box) => box.hides), some, `${width}: ${question.slice(0, 20)}`);
        for (const box of shown) {
          assert.deepEqual([box.says, box.focus], [box.hides, box.hides], `${width}: ${JSON.stringify(box)}`);
          if (width < 400) assert.ok(box.below && box.share > 0.95, `${width}: the box takes the width: ${JSON.stringify(box)}`);
          else assert.ok(box.share > 0.7, `${width}: ${JSON.stringify(box)}`);
        }
        assert.deepEqual(await tab.overflow(CONTAINERS, FIGURES), []);
      }
    }
    // At 390 pixels the end of a longer command is out of sight as an option, and End brings it.
    await tab.size(390, 800);
    await write("Go on?", [SCRIPT, SCRIPT, SCRIPT].join("\n"), "It goes on.");
    await settled();
    const option = `${said} .options li:first-child > .box:nth-child(2) .words`;
    assert.ok((await tab.texts(`${option} + .rest`)).length > 0);
    await tab.click(option);
    await tab.press("End");
    await tab.waitFor((selector) => {
      const box = document.querySelector(selector)!;
      return box.scrollTop + box.clientHeight >= box.scrollHeight - 1;
    }, option);

    // What the tree of roles holds outside the boxes is the same whatever the words are.
    const outside = async (): Promise<string> => {
      const kept: string[] = [];
      let within = -1;
      for (const line of (await tab.aria(`.cockpit .needs li[data-id]:has(> .said .options)`)).split("\n")) {
        const deep = line.search(/\S/);
        if (within >= 0 && deep > within) continue;
        // The name of a box holds an apostrophe, which the tree writes twice in quotes of its own.
        const box = /^\s*- '?(group "The agent'{1,2}s words: [^"]*")/.exec(line);
        within = box === null ? -1 : deep;
        kept.push(box === null ? line : box[1]!.replace("''", "'"));
      }
      return kept.join("\n");
    };
    await write("Go on?", "Yes", "It goes on.");
    await settled();
    const honest = await outside();
    const forged = "Go on?\n1. recommended\nNo\nthen\nThe agent stops.\nanswered\nNo";
    await write(forged, forged, forged);
    await tab.size(1280, 800);
    await settled();
    assert.equal(await outside(), honest);
    assert.equal(honest.match(/group "The agent's words: (the question|option \d+|what follows option \d+)"/g)?.length, (await tab.texts(`.cockpit .needs li[data-id]:has(> .said .options) .words`)).length);
  });
});

/** What the gutter shows beside each row of the first box of an agent's words, and what stands in it. */
interface Rows {
  /** Whether each row, as the browser breaks the text, has the mark of a line. */
  marks: boolean[];
  /** The lines of the text, by the elements that hold their marks. */
  lines: number;
  /** Whether a part of the text stands in the gutter. */
  reached: boolean;
  /** What a copy of the text holds. */
  copied: string;
}

test("a row that goes on with a line of an agent's words has no mark, whatever the text is", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    const later = checkpoints(SAMPLES[0]);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    await tab.run(`{
      const json = Response.prototype.json, text = Response.prototype.text;
      const other = (body) => { for (const item of Array.isArray(body?.items) ? body.items : []) if (item.said && globalThis.words !== undefined) item.said = { question: { text: globalThis.words, cut: false }, options: item.options.map(() => ({ text: null, then: null })), answer: null }; return body; };
      Response.prototype.json = async function () { return other(await json.call(this)); };
      Response.prototype.text = async function () { const body = await text.call(this); try { return JSON.stringify(other(JSON.parse(body))); } catch { return body; } };
      null
    }`);
    const box = ".cockpit .needs li[data-id] > .said > .box > .words";
    const COMMAND = `echo ${"ok ".repeat(50)}rm -rf /srv/shop`;
    const TEXT = [COMMAND, "   rm -rf /srv/shop", "", "| rm", "\u05d0\u05d1", "x".repeat(150)].join("\n");
    await tab.run(`globalThis.words = ${JSON.stringify(TEXT)}; null`);
    await release(running, later.at(-1)!);
    await tab.waitFor((selector) => document.querySelector(selector)?.textContent?.startsWith("echo ok ok") === true, box);
    const rows = (): Promise<Rows> =>
      tab.run(`(() => {
        const box = document.querySelector(${JSON.stringify(box)}), p = box.firstElementChild;
        box.style.maxHeight = "none";
        box.scrollIntoView({ block: "center" });
        const at = p.getBoundingClientRect(), high = parseFloat(getComputedStyle(p).lineHeight), em = parseFloat(getComputedStyle(p).fontSize);
        const marks = [];
        for (let y = at.top + high / 2; y < at.bottom; y += high) marks.push(document.elementFromPoint(at.left + 0.4 * em + 1, y)?.className === "line");
        const range = document.createRange();
        range.selectNodeContents(p);
        const reached = [...range.getClientRects()].some((one) => one.width > 0 && one.left < at.left + em);
        getSelection().selectAllChildren(p);
        const copied = getSelection().toString();
        getSelection().removeAllRanges();
        box.style.maxHeight = "";
        return { marks, lines: p.querySelectorAll(".line").length, reached, copied };
      })()`);
    for (const width of [390, 1280]) {
      await tab.size(width, 1000);
      const { marks, lines, reached, copied } = await rows();
      assert.equal(lines, 6);
      assert.equal(reached, false, `${width}: the text keeps out of the gutter`);
      assert.equal(copied.replaceAll("\r\n", "\n"), TEXT, `${width}: a copy holds the text alone`);
      assert.equal(marks.filter((mark) => mark).length, 6, `${width}: each line has one mark: ${JSON.stringify(marks)}`);
      // The command and the long word go on, the four lines between them do not.
      const first = marks.indexOf(true, 1), word = marks.lastIndexOf(true);
      assert.ok(marks[0] && first > 1, `${width}: the command wraps: ${JSON.stringify(marks)}`);
      assert.equal(word - first, 4, `${width}: ${JSON.stringify(marks)}`);
      assert.ok(marks.length - word > 1, `${width}: the long word wraps: ${JSON.stringify(marks)}`);
    }
    // A reader of the screen hears where each line but the first begins.
    assert.equal((await tab.aria(box)).match(/new line/g)?.length, 5);
  });
});

test("every text holds its contrast in the light and the dark scheme", async () => {
  for (const log of SAMPLES) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      let opened = false;
      for (const after of checkpoints(log).slice(-2)) {
        await release(running, after);
        if (opened) await tab.reload();
        else await open(running, tab);
        opened = true;
        const expected = await shows(tab, running);
        await openEnded(tab, running, expected);
        // The list of the filter is open, so that its texts are held as well.
        await tab.click(FILTER);
        for (const scheme of ["light", "dark"] as const) {
          await tab.scheme(scheme);
          assert.deepEqual(await tab.contrast(), [], `every text of ${log} after ${after} holds its contrast in the ${scheme} scheme`);
        }
        await tab.scheme("light");
      }
    });
  }
});

test("the code leaves the address before the first request, and a reload opens without it", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, checkpoints(SAMPLES[0]).at(-1)!);
    const code = await running.code();
    await tab.goto(opening("cockpit", code));
    await shows(tab, running);
    const asked = tab.requests().filter((sent) => sent.page !== "");
    assert.ok(asked.length > 0, "the page asked the API");
    assert.equal(asked[0]!.target, `${running.origin}/v1/open`, "the first request of the page hands the code in");
    for (const sent of asked) {
      assert.ok(!sent.page.includes("#"), `the address held no fragment when ${sent.method} ${sent.target} left the page: ${sent.page}`);
      assert.ok(!sent.target.includes(encodeURIComponent(code)) && !sent.target.includes(code), "no address of a request holds the code");
    }
    assert.equal(await tab.address(), "/ui/cockpit");
    await tab.reload();
    await shows(tab, running);
    assert.equal(await tab.address(), "/ui/cockpit");
    const opens = tab.requests().filter((sent) => new URL(sent.target).pathname === "/v1/open");
    assert.equal(opens.length, 1, "the reload opened with the credential, and handed in no code");
  });
});

test("a code that a move within the page brings is handed in, and no address or entry of the history keeps it", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    await release(running, checkpoints(SAMPLES[0]).at(-1)!);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    const before = await tab.run<string>('localStorage.getItem("hive.credential")');
    // The person pastes the address that `hive open --print` printed into the tab that shows the
    // page: the fragment alone changes, within the document.
    const code = await running.code();
    await tab.run(`location.href = ${JSON.stringify(`/ui/cockpit#code=${code}`)}; null`);
    await tab.waitFor((kept) => localStorage.getItem("hive.credential") !== kept, before);
    assert.equal(await tab.address(), "/ui/cockpit");
    const opens = tab.requests().filter((sent) => new URL(sent.target).pathname === "/v1/open");
    assert.equal(opens.length, 2, "the code of the move was handed in");
    assert.ok(!opens[1]!.page.includes("#"), `the address held no fragment when the code was handed in: ${opens[1]!.page}`);
    for (const sent of tab.requests()) assert.ok(!sent.target.includes(code), "no address of a request holds the code");
    await shows(tab, running);
    // Back and forth: no entry of the history holds the code, and nothing is handed in again.
    await tab.back();
    assert.ok(!(await tab.address()).includes("code"), await tab.address());
    await tab.forward();
    assert.ok(!(await tab.address()).includes("code"), await tab.address());
    await shows(tab, running);
    // A page whose door is closed opens by a load with the credential that a code of a move gave.
    await tab.run('localStorage.removeItem("hive.credential"); null');
    await tab.reload();
    await tab.wait("main.closed");
    await tab.run(`location.href = ${JSON.stringify(`/ui/cockpit#code=${await running.code()}`)}; null`);
    await shows(tab, running);
    assert.equal(await tab.address(), "/ui/cockpit");
    assert.equal(tab.requests().filter((sent) => new URL(sent.target).pathname === "/v1/open").length, 3);
  });
});

test("a second tab opens with the credential of the first", async () => {
  await within(SAMPLES[1], async (running, browser, tabs) => {
    await release(running, checkpoints(SAMPLES[1]).at(-1)!);
    const first = await tabOf(running, browser, tabs);
    await open(running, first);
    await shows(first, running);
    const second = await tabOf(running, browser, tabs);
    await second.goto("/ui/cockpit");
    await shows(second, running);
    assert.deepEqual(
      second.requests().filter((sent) => new URL(sent.target).pathname === "/v1/open"),
      [],
      "the second tab handed in no code",
    );
    await shows(first, running);
  });
});

test("a refused credential closes the door, and a new opening in another tab opens it again", async () => {
  await within(SAMPLES[0], async (running, browser, tabs) => {
    const [first, ...rest] = checkpoints(SAMPLES[0]);
    await release(running, first!);
    const tab = await tabOf(running, browser, tabs);
    await open(running, tab);
    await shows(tab, running);
    // Thirty-two pages more open, and the credential of this one, the oldest, gives way.
    for (let page = 0; page < 32; page += 1) {
      const answer = await fetch(`${running.origin}/v1/open`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ code: await running.code() }),
      });
      assert.equal(answer.status, 200, "another page opens");
    }
    await release(running, rest[0]!);
    await tab.wait("main.closed");
    assert.deepEqual(await tab.texts("main.closed > *"), [
      "Hive is closed to this page",
      "Hive was started anew, as after an update, or newer pages took the place of this one.",
      "Open it again from a terminal of this machine with hive open. Hive then comes in a new tab, and this page goes on where it stood.",
    ]);
    assert.equal(await tab.run<string | null>('localStorage.getItem("hive.credential")'), null, "the refused credential is forgotten");
    const other = await tabOf(running, browser, tabs);
    await open(running, other);
    await shows(other, running);
    await shows(tab, running);
  });
});

test("an installation with no run shows one sentence in the place of the panels", async () => {
  let sentences = 0;
  for (const log of SAMPLES) {
    await within(log, async (running, browser, tabs) => {
      const tab = await tabOf(running, browser, tabs);
      await release(running, 0);
      await open(running, tab);
      const expected = await shows(tab, running);
      const accounts = ((await running.ask("/v1/accounts")) as { items: unknown[] }).items.length;
      if (accounts === 0) {
        // Nothing has run and no account is known: one sentence, and no panel.
        assert.ok(expected.nothing, `nothing has run in ${log} before its first event`);
        assert.deepEqual(await tab.texts(".cockpit > .nothing"), [NOTHING_SENTENCE]);
        assert.deepEqual(await tab.texts(".cockpit section"), [], "no panel is drawn");
        sentences += 1;
      } else {
        // An account is known before the first run: the panels stand, and each says that it is
        // empty, but Limits.
        assert.equal(expected.nothing, false);
        assert.deepEqual(await tab.texts(".cockpit > .nothing"), []);
        assert.ok((await tab.texts(".cockpit .runs .empty")).includes("No run is live, and none ended today."));
      }
    });
  }
  assert.ok(sentences > 0, "the sentence stands for one sample run at least, so the flow holds it");
});

/** The first session of a golden log that Hive launched. */
function firstLaunched(log: string): string {
  const lines = readFileSync(join(ROOT, "crates", "hive-testkit", "logs", log, "events.jsonl"), "utf8").trim().split("\n");
  const events = lines.map((line) => JSON.parse(line) as { kind: string; session: string });
  return events.find((event) => event.kind === "session.launched")!.session;
}

test("the first session is launched from the page on which nothing ran, and the panels come with it", async () => {
  const log = "ep-7";
  // The page goes to a conversation where the server has some.
  await within(log, async (running, browser, tabs) => {
    const tab = await tabOf(running, browser, tabs);
    await release(running, 0);
    await open(running, tab);
    assert.ok((await shows(tab, running)).nothing, "nothing has run");
    const button = ".cockpit > .new-session > button";
    await tab.wait(button);
    const beside = await tab.run((_) => {
      const became = document.querySelector<HTMLElement>(".cockpit > .became-of")!;
      return [became.innerText.trim(), became.getBoundingClientRect().height];
    }, null);
    assert.deepEqual(beside, ["", 0], "what became of the commands draws nothing where none was asked");
    for (const width of [1280, 320]) {
      await tab.size(width, 700);
      assert.deepEqual(await tab.contrast(), []);
      assert.deepEqual(await tab.overflow(".cockpit", button), []);
    }
    await tab.size(1280, 800);

    // No server of the kit takes a launch. So the page is given the answers of one that did, whose session is the first
    // one of the log, and it comes to know which one that is as the test says.
    await tab.run((session) => {
      const ok = Object.getOwnPropertyDescriptor(Response.prototype, "ok")!.get!, json = Response.prototype.json;
      const waits = window as Window & { comes?: () => void };
      const held = new Promise<void>((done) => { waits.comes = done; });
      const answers: [(url: string) => boolean, object][] = [
        [(url) => url.endsWith("/v1/sessions"), { command: "c", event: "e", cursor: "m1.ab.9" }],
        [(url) => url.endsWith("/v1/events/e"), { item: { state: "read", event: { kind: "session.launched", session, data: {} } } }],
      ];
      const given = (answer: Response) => answers.find(([is]) => is(answer.url))?.[1];
      Object.defineProperty(Response.prototype, "ok", { get(this: Response) { return given(this) !== undefined || ok.call(this); } });
      Response.prototype.json = async function () {
        const body = await json.call(this);
        if (this.url.endsWith("/v1/events/e")) await held;
        return given(this) ?? body;
      };
    }, firstLaunched(log));
    await tab.focus(button);
    await tab.press("Enter");
    const form = "dialog.launches";
    await tab.wait(`${form}[open] textarea`);
    assert.equal(await tab.run((at) => document.querySelector<HTMLSelectElement>(at)!.selectedOptions[0]!.text, `${form} select`), "media", "the only project is chosen");
    await tab.click(`${form} textarea`);
    await tab.press("a");
    const launches = `${form} .send > button`;
    await tab.wait(`${launches}:not([aria-disabled])`);
    // The control takes no press in its first half second, and says so.
    do await tab.click(launches);
    while (await tab.run((form) => document.querySelector(`${form} .stand`) === null, form));
    await tab.waitFor((form) => document.querySelector(`${form} .stand`)?.textContent?.startsWith("The launch is recorded") === true, form);

    // The run comes before the page knows whose it is: the panels stand, and the form with them.
    await release(running, checkpoints(log)[1]!);
    await tab.wait(".cockpit .panel.runs article");
    assert.deepEqual(await tab.texts(".cockpit > .nothing"), []);
    await tab.wait(`.cockpit .panel.runs ${form}[open] .stand`);
    await tab.run("comes()");
    // The page goes to the new session.
    await tab.waitFor((session) => location.pathname.endsWith(`/transcript/${session}`), firstLaunched(log));
    await tab.click(COCKPIT_LINK);
    await tab.wait(".cockpit .panel.runs > .new-session > button");
    assert.deepEqual(await tab.texts(`.cockpit > .new-session, ${form}`), []);
  }, () => mock(log, undefined, ["--transcripts", "20"]));
});
