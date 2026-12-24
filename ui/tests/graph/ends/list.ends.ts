// The browser flow of the buttons of the list of runs, run by `just ui-ends <engine>` against the mock
// of `ep-7` at a checkpoint at which its run is live. No golden log holds an empty run, in which
// nothing was asked, or more ended runs than a page, so the front of `./front.ts` changes the two
// lists of the runs on their way to the page: asked with `empty=false`, they left out the run of the
// log and say how many they left out, and the first page of the ended runs says that more ended.
//
// The flow holds what only a browser shows: each button is pressed by the keyboard and leaves the page
// with what it brought, and the focus goes to the heading of that and not to the top of the page, so
// that the next key goes on from there; and a line with the role of a status says that the empty runs
// are shown.

import assert from "node:assert/strict";
import { test } from "node:test";

import { engineOf } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening } from "../../kit/ends/servers.ts";
import { type Change, fronted } from "./front.ts";

/** A checkpoint of `ep-7` at which its run is live, and the name of that run. */
const AFTER = 6386;
const RUN = "ep-7";

/** The buttons, and the line that says that the empty runs are shown. */
const MORE = ".picker > button";
const WHOLE = ".picker .more button";
const SAID = ".picker [role=status]";

/** The lists of the runs as the header of this file says. */
const lists: Change = (path, query) => {
  if (path !== "/v1/runs") return null;
  const sifted = query.get("empty") === "false";
  if (query.get("ended") === "false") return (answer) => (sifted ? { ...(answer as object), items: [], left_out: 1 } : answer);
  const next = query.get("limit") === "50" ? "the-next-page" : null;
  return (answer) => ({ ...(answer as object), items: [], next, ...(sifted ? { left_out: 139 } : {}) });
};

test("each button of the list of runs, pressed by the keyboard, gives the focus to the heading of what it brought, and the page says that the empty runs are shown", async () => {
  const running = await mock("ep-7", fronted(lists));
  try {
    await running.release!(AFTER);
    const browser = await launch(engineOf(process.env.HIVE_ENGINE));
    try {
      const tab = await browser.tab(running.origin);
      await tab.goto(opening("graph", await running.code()));
      await tab.wait(WHOLE);
      assert.deepEqual(await tab.texts(SAID), [""]);
      const focused = async (): Promise<string[]> => {
        const { role, name } = await tab.focused();
        return [role, name];
      };
      const gone = (button: string): Promise<void> => tab.waitFor((selector) => document.querySelector(selector) === null, button);

      // The last page of the ended runs takes its button away. The next key goes on below the heading.
      await tab.focus(MORE);
      await tab.press("Enter");
      await gone(MORE);
      assert.deepEqual(await focused(), ["heading", "Ended runs"]);
      await tab.press("Tab");
      assert.deepEqual(await focused(), ["button", "Show them too"]);

      // The empty runs come into both lists, above the button that asked for them.
      await tab.press("Enter");
      await gone(WHOLE);
      assert.deepEqual(await focused(), ["heading", "Live runs"]);
      assert.deepEqual(await tab.texts(SAID), ["The runs in which nothing was asked are shown too."]);
      await tab.press("Tab");
      assert.deepEqual(await focused(), ["link", RUN]);
      assert.deepEqual(tab.errors(), [], "a script of the page failed");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
});
