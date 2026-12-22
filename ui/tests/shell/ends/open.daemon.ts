// The flow of `hive open`, in the engine that `HIVE_ENGINE` names, against a real daemon and the
// real command (`../../kit/ends/hive.ts`): the engine opens the page file that the command wrote, as
// a `file:` page, and the file sends it on to the web UI.
//
// The flows of the tabs start at the address of the page, as if a person had typed it, and the
// engine says of that request that no page made it. Of the step from the file it says that the
// request came from another site, and the daemon once refused that, in every engine, while the
// command ended well. So this flow starts at the file, and names no address of the daemon itself.
//
// It is no flow of the recipe `ui-ends`, which builds the mock alone: it needs the program `hive`,
// built after the page.
//
//   cargo build --package hive --bin hive
//   node --import ./tests/kit/setup.ts --test --test-isolation=none "tests/**/*.daemon.ts"

import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

import { type Browser, engineOf, type Tab } from "../../kit/ends/driver.ts";
import { type Hive, hive } from "../../kit/ends/hive.ts";
import { launch } from "../../kit/ends/playwright.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The tabs of the page, which stand only where the door opened. */
const TABS = 'nav[aria-label="Tabs"]';

/** Waits until `come`, and where it does not come says what the page shows instead, such as the
 * refusal of the daemon. */
async function shows(tab: Tab, what: string, come: Promise<void>): Promise<void> {
  try {
    await come;
  } catch (error) {
    const text = await tab.texts("body").catch(() => []);
    throw new Error(`${what} did not show. The page at ${(await tab.address()).split("#", 1)[0]} says: ${text.join(" ").slice(0, 400)}`, { cause: error });
  }
}

/** Runs a flow on a daemon and a browser of its own, and ends both. */
async function flow(run: (running: Hive, browser: Browser) => Promise<void>): Promise<void> {
  const running = await hive();
  try {
    const browser = await launch(ENGINE);
    try {
      await run(running, browser);
      assert.deepEqual(browser.leaks(), [], "nothing left the loopback");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

test(`the page file of hive open opens the web UI in ${ENGINE}`, async () => {
  await flow(async (running, browser) => {
    const opened = await running.open();
    const file = pathToFileURL(opened.file).href;
    const tab = await browser.tab(running.origin, file);
    await tab.goto(file);
    await shows(tab, "the web UI", tab.wait(TABS));
    await tab.waitAddress("/ui/cockpit");
    assert.deepEqual(await opened.ended, { status: 0, output: "Hive is open in the browser.\n", errors: "" });

    // Opening an address shows it and does nothing else: the one thing that the page sends is its
    // code, and whatever else it asks is a read.
    const sent = tab.requests().filter(({ method }) => method !== "GET");
    assert.deepEqual(
      sent.map(({ method, target }) => `${method} ${target}`),
      [`POST ${running.origin}/v1/open`],
    );

    // A reload is a request of elsewhere again in Chromium and Firefox, and the page keeps its
    // credential.
    await tab.reload();
    await shows(tab, "the web UI after a reload", tab.wait(TABS));
    const headers = tab.headers();
    assert.match(headers["content-security-policy"] ?? "", /frame-ancestors 'none'/, "nothing frames the page");
    assert.equal(headers["cross-origin-opener-policy"], "same-origin", "the page leaves whoever opened it");
    assert.deepEqual([tab.refused(), tab.errors(), tab.violations()], [[], [], []]);
  });
});

test("hive open ends with a failure where no browser opened its page, and the page opens later all the same", async () => {
  await flow(async (running, browser) => {
    const opened = await running.open();
    const { status, output, errors } = await opened.ended;
    assert.deepEqual([status, output], [1, ""], errors);
    assert.match(errors, /^hive open: No page of Hive opened within 10 seconds\. /);
    assert.ok(errors.includes(opened.file) && errors.includes("hive open --print"), `it names the file and what to run: ${errors}`);
    const file = pathToFileURL(opened.file).href;
    const tab = await browser.tab(running.origin, file);
    await tab.goto(file);
    await shows(tab, "the web UI", tab.wait(TABS));
  });
});

test(`a page of another site opens the web UI, and holds no handle to its window, in ${ENGINE}`, async () => {
  const folder = mkdtempSync(join(tmpdir(), "hive-ends-elsewhere-"));
  try {
    await flow(async (running, browser) => {
      const elsewhere = join(folder, "elsewhere.html");
      const target = `${running.origin}/ui/cockpit`;
      writeFileSync(
        elsewhere,
        `<!doctype html><title>Elsewhere</title><a href="${target}">a link</a> <button type="button" onclick="opened = window.open('${target}')">a window</button><script>var opened = null;</script>`,
      );
      const file = pathToFileURL(elsewhere).href;
      const tab = await browser.tab(running.origin, file);
      await tab.goto(file);
      await tab.click("button");
      await tab.waitFor(() => (window as unknown as { opened: Window | null }).opened?.closed === true, null);
      // The browser holds no credential of the page, so its door is closed: the page says so itself,
      // which the refusal of the daemon does not.
      await tab.click("a");
      await shows(tab, "the closed door of the web UI", tab.wait("main.closed"));
      assert.deepEqual(
        tab.requests().filter(({ method }) => method !== "GET"),
        [],
        "a link has the page send nothing",
      );
    });
  } finally {
    rmSync(folder, { recursive: true, force: true, maxRetries: 20 });
  }
});
