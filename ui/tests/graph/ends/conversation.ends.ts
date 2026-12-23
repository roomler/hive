// The browser flow of the way from the open card of an agent to a conversation and back, run by
// `just ui-ends <engine>` against the mock with conversations of invented words. What the view shows is held
// by its own flows (`../../transcript/ends/`), and that a daemon without conversations gives no link by
// `../conversation.test.ts` and by the flows of the graph, whose mock serves none.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { RunTreeOne } from "../../../src/api/generated.ts";
import { engineOf } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log, a checkpoint of it, its run and the agent whose card is opened. */
const LOG = "permission";
const AFTER = 21;
const RUN = "01b8fb63-5000-7099-ac6c-d7363ca585e7";
const LEAD = "01b8fb63-5000-7476-8f8a-4baa5dc087b3";

test("the open card and the row of a session open the conversation, and the way back leads to the open card", async () => {
  const running = await mock(LOG, undefined, ["--transcripts", "40"]);
  try {
    const browser = await launch(ENGINE);
    try {
      await running.release?.(AFTER);
      const tree = (await running.ask(`/v1/runs/${RUN}/tree`)) as RunTreeOne;
      const session = tree.item.sessions.find((view) => view.session.agent === LEAD)!.session.id;
      const tab = await browser.tab(running.origin);
      await tab.size(1440, 900);
      await tab.goto(opening(`graph/${RUN}/${LEAD}`, await running.code()));
      for (const link of [".inside-card .opening .to-conversation", ".inside-card .timeline tbody .to-conversation"]) {
        await tab.wait(link);
        assert.equal(await tab.attribute(link, "href"), `/ui/transcript/${session}`);
        await tab.focus(link);
        await tab.press("Enter");
        await tab.waitAddress(`/ui/transcript/${session}`);
        await tab.wait(".conversation [data-item]");
        await tab.click(".conversation .back");
        await tab.waitAddress(`/ui/graph/${RUN}/${LEAD}`);
      }
      await tab.wait(".inside-card .to-conversation");
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), []);
      }
      assert.deepEqual([tab.refused(), tab.errors(), tab.violations(), browser.leaks()], [[], [], [], []]);
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
});
