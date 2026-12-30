// What the driver of the flows hands to a page (`./driver.ts`), in a real engine, run by
// `just ui-ends <engine>` on a page of a part alone.

import assert from "node:assert/strict";
import { test } from "node:test";

import { alone } from "./alone.ts";
import { engineOf, type Tab } from "./driver.ts";
import { launch } from "./playwright.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** Texts that would end or change a script that they were written into. */
const TEXTS = ['"', "'", "`${1 + 1}`", "\\", "a\nb\r\nc", "</script><script>globalThis.ran = true</script>", "a\u2028b\u2029c", '"); globalThis.ran = true; ("'];

/** What is no plain data is refused by the types, at any depth. Nothing calls this. */
export function refused(tab: Tab): void {
  // @ts-expect-error A function is no data.
  void tab.run((value) => value, () => 1);
  // @ts-expect-error Nor is an object that holds one.
  void tab.run((value) => value, { deep: [{ act: () => 1 }] });
  // @ts-expect-error Nor is a class.
  void tab.run((value) => value, { one: class {} });
  // @ts-expect-error JSON gives a date back as a text.
  void tab.run((value) => value, { at: new Date(0) });
  // @ts-expect-error JSON leaves it out.
  void tab.run((value) => value, { one: undefined });
}

test("a value reaches the function in the page as it was, whatever its texts hold, and none of them is run", async () => {
  const page = await alone("tests/shell/ends/send.page.ts");
  try {
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(page.origin);
      await tab.goto("/");
      const value = { texts: TEXTS, deep: { [TEXTS.join("")]: [1.5, -0, true, null] } };
      assert.deepEqual(await tab.run((value) => value, value), value);
      // By the codes that the page itself reads, so that no fault of the way there is undone on the way back.
      const codes = (texts: readonly string[]): number[][] => texts.map((text) => Array.from({ length: text.length }, (_, at) => text.charCodeAt(at)));
      assert.deepEqual(await tab.run((texts) => texts.map((text) => Array.from({ length: text.length }, (_, at) => text.charCodeAt(at))), TEXTS), codes(TEXTS));
      assert.equal(await tab.run(async (text) => (await Promise.resolve(text)).length, "four"), 4, "what a promise gives is waited for");
      assert.equal(await tab.run("typeof globalThis.ran"), "undefined", "no text of the value was run, and a script alone still runs");
      assert.deepEqual(tab.errors(), []);
      assert.deepEqual(tab.violations(), []);
    } finally {
      await browser.close();
    }
  } finally {
    await page.close();
  }
});
