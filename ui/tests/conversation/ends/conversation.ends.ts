// The browser flow of the way from the Cockpit to a conversation and back, run by `just ui-ends <engine>`
// against the mock with conversations of invented words and without them. What the view shows is held by its
// own flows (`../../transcript/ends/`).

import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import type { InboxItemViewPage, SessionViewPage } from "../../../src/api/generated.ts";
import { engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log, and its checkpoint at which an in-session worker asks the person. */
const LOG = "permission";
const WAITS = 21;

/** A copy of the log in which the worker asks in the session of its host, as a harness gives it whose workers
 * have no session of their own. In the golden log the worker has one. Gives the host's session. */
function shared(folder: string): string {
  cpSync(new URL(`../../../../crates/hive-testkit/logs/${LOG}/`, import.meta.url), folder, { recursive: true });
  const file = join(folder, "events.jsonl");
  const events = readFileSync(file, "utf8").trimEnd().split("\n").map((line) => JSON.parse(line) as { kind: string; agent: string | null; session: string | null });
  const asks = events.find((event) => event.kind === "needs_you.raised")!;
  const host = events.find((event) => event.session !== null && event.agent !== null && event.agent !== asks.agent)!.session!;
  asks.session = host;
  writeFileSync(file, events.map((event) => `${JSON.stringify(event)}\n`).join(""));
  return host;
}

async function within(more: string[], body: (running: Server, tab: Tab) => Promise<void>): Promise<void> {
  const running = await mock(LOG, undefined, more);
  try {
    const browser = await launch(ENGINE);
    try {
      await running.release?.(WAITS);
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 800);
      await tab.goto(opening("cockpit", await running.code()));
      await tab.wait(".panel.runs tbody tr");
      await body(running, tab);
      assert.deepEqual([tab.refused(), tab.errors(), tab.violations(), browser.leaks()], [[], [], [], []]);
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

test("the row of an agent and an item that needs the person open the conversation of the session, and the way back leads to the Cockpit", async () => {
  const folder = mkdtempSync(join(tmpdir(), "hive-ends-log-"));
  try {
    const session = shared(folder);
    // The mock serves the log that it is told of last.
    await within(["--transcripts", "40", "--log", folder], (running, tab) => leads(running, tab, session));
  } finally {
    rmSync(folder, { recursive: true, force: true, maxRetries: 20 });
  }
});

/** Follows both links and comes back. `session` is that of the host. */
async function leads(running: Server, tab: Tab, session: string): Promise<void> {
  const sessions = ((await running.ask("/v1/sessions?limit=50")) as SessionViewPage).items;
  const asks = ((await running.ask("/v1/inbox")) as InboxItemViewPage).items[0]!;
  assert.equal(asks.session, session);
  const host = sessions.find((view) => view.session.id === session)!;
  assert.notEqual(asks.agent, host.session.agent, "a worker asks, in the session of its host");
  // The row of the item, and the row of the host: a session that waits with no item, and the worker, have a link too.
  const item = `.panel.needs li[data-id="${asks.item}"]`;
  const name = (await tab.texts(`${item} > .who`))[0]!;
  const ways = [
    { link: `${item} .to-conversation`, how: "click", to: `/ui/transcript/${session}/${asks.agent}`, heading: name },
    { link: `.panel.runs tr[data-id="${host.session.agent}"] .to-conversation`, how: "key", to: `/ui/transcript/${session}`, heading: null },
  ] as const;
  for (const { link, how, to, heading } of ways) {
    const href = (await tab.attribute(link, "href"))!;
    assert.equal(href, to);
    if (how === "click") await tab.click(link);
    else {
      await tab.focus(link);
      await tab.press("Enter");
    }
    await tab.waitAddress(href);
    await tab.wait(".conversation [data-item]");
    if (heading !== null) {
      await tab.wait(".conversation h2");
      assert.ok((await tab.texts(".conversation h2"))[0]!.includes(heading), "the conversation of the worker that the row names");
    }
    await tab.click(".conversation .back");
    await tab.waitAddress("/ui/cockpit");
    await tab.wait(link);
  }
  for (const scheme of ["light", "dark"] as const) {
    await tab.scheme(scheme);
    assert.deepEqual(await tab.contrast(), []);
  }
}

test("a daemon that serves no conversations gives no link to one", async () => {
  await within([], async (_running, tab) => {
    assert.deepEqual(await tab.texts(".to-conversation"), []);
  });
});
