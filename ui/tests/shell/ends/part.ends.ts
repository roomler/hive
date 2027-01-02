// The browser flows of a part of the page that does not load, against the mock with a door of the flow's own before the
// page (`./gone.ts`): its file went with the build that the page is of, it did not come once, or nobody answers. They hold
// what only an engine does: whether a file that did not come is asked for again, and what a press of the button means.

import assert from "node:assert/strict";
import { test } from "node:test";

import { engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { opening } from "../../kit/ends/servers.ts";
import { behind, Between, LATER } from "./gone.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

const link = (tab: string): string => `nav.tabs a[href^="/ui/${tab}"]`;
const LACKS = "main .lacks";
const WORDS = `${LACKS} > p`;
const BUTTON = `${LACKS} > button`;
/** What the graph draws once it is there, and the Cockpit. */
const GRAPH = "main > .picker";
const COCKPIT = "main > .cockpit";

const AWAY = "The daemon of Hive does not answer, so this part of the page did not load.";
const OTHER = "Hive was updated while this page was open, so this part of the page is gone. Copy what you wrote here and did not send before you load the page again.";
const BROKEN = "This part of the page did not load.";

/** The Cockpit open in a tab, whose files and whose server `between` holds. */
async function within(body: (between: Between, tab: Tab) => Promise<void>): Promise<void> {
  const between = new Between();
  const running = await behind("permission", between);
  try {
    await running.release?.(21);
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 800);
      await tab.goto(opening("cockpit", await running.code()));
      await tab.wait(COCKPIT);
      // A word of the document that goes as the page is loaded again.
      await tab.run("document.documentElement.dataset.stayed = 'yes'");
      await body(between, tab);
      assert.deepEqual([tab.errors(), tab.violations(), tab.refused(), browser.leaks()], [[], [], [], []]);
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

/** Whether the document is the one that the flow opened. */
const stayed = async (tab: Tab): Promise<boolean> => (await tab.attribute("html", "data-stayed")) === "yes";

/** Waits until what stands in the place of the part says `words`, over a button of this text. */
async function says(tab: Tab, words: string, button: string): Promise<void> {
  await tab.waitFor(([at, words]) => document.querySelector(at)?.textContent === words, [WORDS, words] as const);
  assert.deepEqual(await tab.texts(BUTTON), [button]);
}

/** Waits until the button stood there for longer than it takes no press. */
async function stood(tab: Tab): Promise<void> {
  const since = await tab.run<number>("performance.now()");
  await tab.waitFor((since) => performance.now() - since > 600, since);
}

test("a part whose file went with the build of the page says so, and a press loads the page of the build that runs", async () => {
  await within(async (between, tab) => {
    between.gone = () => true;
    between.document = LATER;
    await tab.click(link("graph"));
    await says(tab, OTHER, "Load the page again");
    assert.equal((await tab.focused()).name, "Execution graph", "the focus stays at the title of the view");
    assert.deepEqual(await tab.contrast(), []);
    // What is loaded already goes on.
    await tab.click(link("cockpit"));
    await tab.wait(COCKPIT);
    await tab.click(link("graph"));
    await says(tab, OTHER, "Load the page again");
    assert.ok(await stayed(tab), "the page is not loaded again by itself");
    // The page that the daemon hands out now is whole.
    between.gone = () => false;
    between.document = (html) => html;
    await stood(tab);
    await tab.click(BUTTON);
    await tab.wait(GRAPH);
    assert.ok(!(await stayed(tab)), "the page was loaded again");
    assert.match(await tab.address(), /^\/ui\/graph/);
  });
});

test("a part that did not come once comes at a press, and where the person opens it anew", async () => {
  for (const [what, file] of [["its script", /^Graph-.*\.js$/], ["its style", /^Graph-.*\.css$/]] as const) {
    for (const anew of [false, true]) {
      await within(async (between, tab) => {
        between.gone = (asked) => file.test(asked);
        await tab.click(link("graph"));
        await says(tab, BROKEN, "Try again");
        between.gone = () => false;
        if (anew) {
          await tab.click(link("cockpit"));
          await tab.wait(COCKPIT);
          await tab.click(link("graph"));
        } else {
          await stood(tab);
          await tab.click(BUTTON);
        }
        await tab.wait(GRAPH);
        assert.deepEqual(await tab.texts(LACKS), [], what);
        assert.ok(await tab.run('[...document.querySelectorAll("link[rel=stylesheet]")].every((one) => (one.sheet?.cssRules.length ?? 0) > 0)'), `${what}: the part has its style`);
        if (!anew) assert.equal((await tab.focused()).name, "Execution graph", "the focus goes from the button back to the title");
        assert.ok(await stayed(tab));
      });
    }
  }
});

test("while the daemon is away a part says that nobody answers, and comes at a press once it is back", async () => {
  await within(async (between, tab) => {
    between.goes();
    await tab.click(link("graph"));
    await says(tab, AWAY, "Try again");
    // A press while it is away changes nothing but to ask once more.
    await stood(tab);
    await tab.click(BUTTON);
    await tab.wait(`${BUTTON}[aria-disabled=false]`);
    await says(tab, AWAY, "Try again");
    between.comes();
    await stood(tab);
    assert.deepEqual(await tab.texts(GRAPH), [], "nothing opens by itself");
    await tab.click(BUTTON);
    await tab.wait(GRAPH);
    assert.ok(await stayed(tab));
  });
});

test("where the daemon comes back with another build, the press that tries again says so and loads nothing", async () => {
  await within(async (between, tab) => {
    between.goes();
    await tab.click(link("graph"));
    await says(tab, AWAY, "Try again");
    between.gone = () => true;
    between.document = LATER;
    between.comes();
    await stood(tab);
    // The second press of a double click finds another button in its place.
    await tab.run((at) => {
      const watch = new MutationObserver(() => {
        const button = document.querySelector<HTMLElement>(at)!;
        if (button.textContent === "Load the page again") button.click();
      });
      watch.observe(document.body, { subtree: true, childList: true, characterData: true });
    }, BUTTON);
    await tab.click(BUTTON);
    await says(tab, OTHER, "Load the page again");
    await stood(tab);
    assert.ok(await stayed(tab), "a press that was meant for what stood there before loads no page");
  });
});

test("what the person wrote stands while a part beside it does not load", async () => {
  await within(async (between, tab) => {
    const opens = ".cockpit .new-session > button";
    const field = "dialog.launches[open] textarea";
    await tab.click(opens);
    await tab.click(field);
    for (const key of ["a", "b"]) await tab.press(key);
    await tab.press("Escape");
    between.gone = () => true;
    between.document = LATER;
    await tab.click(link("graph"));
    // What the words say of the brief is held by the flows of what goes on over a load of the page.
    await tab.wait(BUTTON);
    assert.deepEqual(await tab.texts(BUTTON), ["Load the page again"]);
    await tab.click(link("cockpit"));
    await tab.click(opens);
    await tab.wait(field);
    assert.equal(await tab.run((at) => document.querySelector<HTMLTextAreaElement>(at)!.value, field), "ab");
  });
});
