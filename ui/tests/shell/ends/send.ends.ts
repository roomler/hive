// The browser flow of the control that sends a command, on a page of its own (`./send.page.ts`), run
// by `just ui-ends <engine>`. It holds what only an engine says: which events a click, a key that is
// held and a pointer under which the page moves make, and in which order. The rules themselves are
// held on the guard alone (`../guard.test.ts`).

import assert from "node:assert/strict";
import { test } from "node:test";

import { alone } from "../../kit/ends/alone.ts";
import { engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";

/** The engine of this run. */
const ENGINE = engineOf(process.env.HIVE_ENGINE);

const EARLY = "Not sent: that was too soon. Press again.";
const AGAIN = "Sent once: the press that followed sent nothing more.";

/** A button that sends nothing. */
const NONE = 'button[data-item="none"]';
/** The control of an item. */
const of = (item: string): string => `button[data-item="${item}"]`;
/** The commands that the page sent, and what it says of a press that sent none. */
const sent = (tab: Tab): Promise<string[]> => tab.texts("ol li");
const said = (tab: Tab): Promise<string[]> => tab.texts('[role="alert"]');
/** What the page says of a press that sent its command and came again. */
const again = (tab: Tab): Promise<string[]> => tab.texts('[role="status"]');
const target = (item: string): string => `/v1/sessions/${item}/stop`;

/** Runs `flow` on a fresh page of the control. */
async function on(flow: (tab: Tab) => Promise<void>): Promise<void> {
  const page = await alone("tests/shell/ends/send.page.ts");
  try {
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(page.origin);
      await tab.goto("/");
      await tab.wait(of("one"));
      // One engine says that the window came to the front at its first click and no sooner, so the
      // flow begins with one that sends nothing. The clock stands still meanwhile.
      await tab.click(NONE);
      await flow(tab);
      assert.deepEqual(tab.errors(), []);
      assert.deepEqual(tab.violations(), []);
    } finally {
      await browser.close();
    }
  } finally {
    await page.close();
  }
}

const move = (tab: Tab, ms: number): Promise<unknown> => tab.run(`flow.move(${ms})`);
/** Presses the pointer where it stands. */
async function press(tab: Tab): Promise<void> {
  await tab.pointer("down");
  await tab.pointer("up");
}
/** The page comes to the front, as after a window over it closed. */
const comes = (tab: Tab): Promise<unknown> => tab.run(`window.dispatchEvent(new Event("focus"))`);
/** Changes what the controls are about, with which goes what they said. */
async function ask(tab: Tab, question: string): Promise<void> {
  await tab.run(`flow.ask(${JSON.stringify(question)})`);
  await tab.waitFor(() => document.querySelector('[role="alert"], [role="status"]') === null, null);
}

test("a click on a page that came up just now sends nothing and says so, and the next one sends one command", () =>
  on(async (tab) => {
    await move(tab, 499);
    await tab.click(of("one"));
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    await move(tab, 1);
    await tab.click(of("one"));
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
    // The window comes to the front, as after a window over it closed.
    await move(tab, 5_000);
    await tab.run(`window.dispatchEvent(new Event("focus"))`);
    await tab.click(of("two"));
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], [EARLY]]);
  }));

test("a click counts from the press of the pointer, and a double click sends one command", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.point(of("one"));
    await tab.pointer("down");
    await tab.run(`flow.ask("another question")`);
    await move(tab, 2_000);
    await tab.pointer("up");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the question changed under the press");
    await ask(tab, "a third question");
    await move(tab, 500);
    await tab.click(of("one"));
    await tab.click(of("one"));
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab), await again(tab)], [[target("one")], [], [AGAIN]]);
  }));

test("an item that moved takes no press for the half second, whether or not the pointer moves with it", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.point(of("two"));
    await tab.point(of("one"));
    await tab.run("flow.first()");
    await tab.waitFor((item) => document.querySelector(`button[data-item="${item}"]`) === null, "one");
    await move(tab, 499);
    await tab.pointer("down");
    await tab.pointer("up");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the second item stands where the first one stood");
    await tab.point(of("three"));
    await press(tab);
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the third item moved as well, and the pointer moved onto it");
    await move(tab, 1);
    await tab.click(of("three"));
    await tab.wait("ol li");
    assert.deepEqual(await sent(tab), [target("three")]);
  }));

test("an item that comes under a pointer that drifts takes no press for the half second", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.point(of("one"), -8);
    for (let across = -7; across <= -3; across += 1) await tab.point(of("one"), across);
    await tab.run("flow.first()");
    for (let across = -2; across <= 3; across += 1) {
      await tab.point(of("two"), across);
      await move(tab, 40);
    }
    await tab.pointer("down");
    await tab.pointer("up");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the first item went as the pointer moved over it");
    await move(tab, 260);
    await tab.pointer("down");
    await tab.pointer("up");
    await tab.wait("ol li");
    assert.deepEqual(await sent(tab), [target("two")]);
  }));

test("a control on which the pointer comes into the window takes no press, and one that the pointer moves onto does at once", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.click(of("one"));
    await tab.wait("ol li");
    assert.deepEqual(await sent(tab), [target("one")]);
    await move(tab, 5_000);
    await tab.away();
    await tab.click(of("one"));
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], [EARLY]], "the pointer comes back right on the control");
    await move(tab, 500);
    await tab.away();
    await tab.point(NONE);
    await tab.click(of("one"));
    await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, 2);
    assert.deepEqual(await sent(tab), [target("one"), target("one")], "it comes back over the page and then onto the control");
  }));

test("a finger counts from the moment it touches, though its click comes after it went up", () =>
  on(async (tab) => {
    // What an engine says of a finger, by hand: it comes over the control as it touches, and its
    // click comes in a turn of its own.
    const touch = (down: boolean): Promise<unknown> =>
      tab.run(`{
        const button = document.querySelector('${of("one")}');
          const { left, top } = button.getBoundingClientRect();
        const say = (type) => button.dispatchEvent(new PointerEvent(type, { clientX: left + 5, clientY: top + 5, bubbles: type !== "pointerenter" && type !== "pointerleave", pointerType: "touch" }));
        ${down ? `["pointerover", "pointerenter", "pointerdown"]` : `["pointerup", "pointerout", "pointerleave"]`}.forEach(say);
      }`);
    const tap = async (held: number, after: number): Promise<void> => {
      await touch(true);
      await move(tab, held);
      await touch(false);
      await move(tab, after);
      await tab.run(`document.querySelector('${of("one")}').dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }))`);
    };
    // No mouse is in the window, as on a telephone.
    await tab.away();
    await move(tab, 411);
    await tap(60, 77);
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the finger touched at 411 ms, and the click came at 548 ms");
    await tap(60, 77);
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
  }));

test("a page that changes all the time takes a press where the control stays under the pointer", () =>
  on(async (tab) => {
    await tab.run("flow.run(20)");
    // The list grows, and the page keeps it at its end: the control is moved and back in each frame.
    await tab.point(of("log"));
    await tab.run("flow.run(20)");
    await tab.pointer("down");
    await tab.pointer("up");
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("log")], []]);
    // The words before the control are longer and shorter, and its middle stays inside it.
    await tab.run("flow.run(20)");
    await tab.point(of("words"));
    await tab.run("flow.run(20)");
    await tab.pointer("down");
    await tab.pointer("up");
    await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, 2);
    assert.deepEqual([await sent(tab), await said(tab)], [[target("log"), target("words")], []]);
  }));

test("a control takes a press as others are drawn in a list that is kept at its end", () =>
  on(async (tab) => {
    for (const [round, every] of [1, 4].entries()) {
      // A command that was sent stands above the list, and moved it.
      await tab.run("flow.run(20)");
      await tab.point(of("log"));
      await tab.run(`flow.run(20, ${every})`);
      await press(tab);
      await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, round + 1);
      assert.deepEqual([await sent(tab), await said(tab)], [Array.from({ length: round + 1 }, () => target("log")), []], `one with every change that ${every} divides`);
    }
  }));

test("a page that changes in each frame hides no other thing that stood at the pointer, and takes a press after it", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.run("flow.turn()");
    await tab.point(of("one"));
    await tab.run("flow.frames(12)");
    await tab.run("flow.above(12)");
    await press(tab);
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "something else stood there until just now");
    await tab.run("flow.frames(12)");
    await move(tab, 500);
    await press(tab);
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
  }));

test("a control that a style hid takes no press for the half second after it is visible", () =>
  on(async (tab) => {
    await tab.point(of("one"));
    await tab.run("flow.hide(true)");
    await move(tab, 5_000);
    await tab.run("flow.hide(false)");
    await move(tab, 499);
    await press(tab);
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    await move(tab, 1);
    await press(tab);
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
  }));

test("what is said of a press moves nothing in the page, and keeps nobody from what it lies over", () =>
  on(async (tab) => {
    const places = (): Promise<string[]> => tab.run("flow.places()");
    /** Where the words stand, and the button of `item`. */
    const words = (item: string): Promise<{ words: DOMRect; button: DOMRect; width: number; height: number }> =>
      tab.run(`{
        const button = document.querySelector('${of(item)}');
        ({ words: button.parentElement.querySelector("[role]").getBoundingClientRect().toJSON(), button: button.getBoundingClientRect().toJSON(), width: innerWidth, height: innerHeight });
      }`);
    const beside = async (item: string, what: string): Promise<void> => {
      const { words: at, button, width, height } = await words(item);
      // An engine rounds a place to a part of a pixel.
      assert.ok(at.left > -1 && at.right < width + 1 && at.top > -1 && at.bottom < height + 1, `${what}: the words are in the window, at ${JSON.stringify(at)}`);
      assert.ok(at.width > Math.min(280, width / 2 - 1), `${what}: they have the side with more room, ${at.width} pixels`);
      const apart = Math.max(at.top - button.bottom, button.top - at.bottom);
      assert.ok(apart > 0 && apart < 10 && at.left < button.right && at.right > button.left, `${what}: they stand right under the control or above it`);
    };
    const silent = (): Promise<void> => tab.waitFor(() => document.querySelector('[role="alert"], [role="status"]') === null, null);
    for (const width of [1_280, 320]) {
      await tab.size(width, 700);
      for (const item of ["one", "state", "right", "log"]) {
        await tab.point(of(item));
        await move(tab, 5_000);
        await comes(tab);
        const before = await places();
        await press(tab);
        const what = `${item} at ${width}`;
        assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], what);
        assert.deepEqual(await places(), before, what);
        await beside(item, what);
        await move(tab, 6_000);
        await silent();
      }
    }
    // The page is scrolled, and the words go six seconds after the last press.
    await tab.size(1_280, 200);
    await tab.run(`document.querySelector('${of("log")}').scrollIntoView({ block: "center" })`);
    assert.notEqual(await tab.run("scrollY"), 0);
    await tab.point(of("log"));
    await move(tab, 5_000);
    await comes(tab);
    await press(tab);
    await beside("log", "in a page that is scrolled");
    await move(tab, 400);
    await press(tab);
    await move(tab, 5_999);
    assert.deepEqual(await said(tab), [EARLY]);
    await move(tab, 1);
    await silent();
    await tab.size(1_280, 700);
    await tab.run("scrollTo(0, 0)");
    // The pointer moves onto the words, which go, and what was under them takes the press at once.
    await tab.point(of("one"));
    await move(tab, 5_000);
    await comes(tab);
    await press(tab);
    await move(tab, 500);
    const covered = (): Promise<boolean> =>
      tab.run(`{ const { left, top, width, height } = document.querySelector('${of("two")}').getBoundingClientRect(); document.elementFromPoint(left + width / 2, top + height / 2).matches('[role="alert"]'); }`);
    assert.equal(await covered(), true, "the words lie over the next control");
    await tab.point(of("two"));
    await silent();
    await press(tab);
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("two")], []]);
    // The words of a double click, and the control moves after it.
    const before = await places();
    await press(tab);
    assert.deepEqual(await again(tab), [AGAIN]);
    assert.deepEqual(await places(), before);
    await tab.run("flow.push()");
    await tab.run("flow.frames(12)");
    assert.notDeepEqual(await places(), before);
    await beside("two", "after the control moved");
  }));

test("a control that shifts by a few pixels under the pointer takes the press at once", () =>
  on(async (tab) => {
    await tab.point(of("state"));
    await move(tab, 5_000);
    const left = (): Promise<number> => tab.run(`document.querySelector('${of("state")}').getBoundingClientRect().left`) as Promise<number>;
    const before = await left();
    await tab.run(`flow.ran("1h00m")`);
    await move(tab, 0);
    assert.ok((await left()) - before > 2, "the state is longer by some pixels");
    await tab.pointer("down");
    await tab.pointer("up");
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("state")], []]);
  }));

test("a control that is drawn after the pointer last moved takes a press half a second after it was drawn", () =>
  on(async (tab) => {
    await tab.run(`flow.only("none")`);
    await tab.waitFor((one) => document.querySelector(one) === null, of("one"));
    await tab.click(NONE);
    await tab.run(`flow.only("question")`);
    await tab.wait(of("question"));
    await move(tab, 499);
    // The pointer lands on it in one move.
    await tab.click(of("question"));
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    await tab.run(`flow.only("none")`);
    await tab.waitFor((one) => document.querySelector(one) === null, of("question"));
    await tab.click(NONE);
    await tab.run(`flow.only("question")`);
    await tab.wait(of("question"));
    await move(tab, 500);
    await tab.click(of("question"));
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("question")], []]);
    // Where the pointer was in another window meanwhile, it comes into this one right on the control.
    await tab.run(`flow.only("none")`);
    await tab.waitFor((one) => document.querySelector(one) === null, of("question"));
    await tab.away();
    await tab.run(`flow.only("question")`);
    await tab.wait(of("question"));
    await move(tab, 5_000);
    await tab.click(of("question"));
    assert.deepEqual([await sent(tab), await said(tab)], [[target("question")], [EARLY]]);
  }));

test("a control takes no press for the half second after a layer over it closed", () =>
  on(async (tab) => {
    await tab.run("flow.layer()");
    await tab.wait("#layer");
    await tab.point(of("one"));
    await move(tab, 5_000);
    // A double click, of which the first one closes the layer.
    for (const _ of [1, 2]) {
      await tab.pointer("down");
      await tab.pointer("up");
      await tab.waitFor(() => document.querySelector("#layer") === null, null);
    }
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    await move(tab, 500);
    await tab.pointer("down");
    await tab.pointer("up");
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
  }));

test("a reader of the screen moves the focus to the control and presses it in one moment, and a key does not", () =>
  on(async (tab) => {
    const reads = (item: string): Promise<unknown> => tab.run(`{ const button = document.querySelector('${of(item)}'); button.focus(); button.click(); }`);
    await reads("one");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]], "the page came up just now");
    await move(tab, 5_000);
    await reads("one");
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], []]);
    await move(tab, 5_000);
    // A key went down here and up in another window.
    await tab.focus(NONE);
    await tab.key("down", "Enter");
    await tab.run(`window.dispatchEvent(new Event("blur"))`);
    await reads("two");
    await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, 2);
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one"), target("two")], []]);
    await tab.key("up", "Enter");
    await move(tab, 5_000);
    for (const key of ["Enter", "Space"]) {
      await tab.focus(NONE);
      await tab.focus(of("three"));
      await tab.press(key);
      assert.deepEqual([await sent(tab), await said(tab)], [[target("one"), target("two")], [EARLY]], key);
    }
  }));

test("a reader's key that is held sends one command, however the items go, and none where it was held before", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.run("flow.goes()");
    await tab.run(`flow.reads("li button", 60, 30)`);
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], [EARLY]], "the next item stands where the first one stood");
    await move(tab, 500);
    await tab.run(`flow.reads("li button", 20, 90)`);
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one"), target("two")], [EARLY]]);
    // The key went down on another button, and the page draws a control in its place.
    await move(tab, 5_000);
    await tab.run(`flow.reads('${NONE}', 1, 90)`);
    await tab.run(`flow.reads("li button", 20, 90)`);
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one"), target("two")], [EARLY]]);
  }));

test("each press that came too soon is said anew, and a press is used at once or not at all", () =>
  on(async (tab) => {
    await tab.click(of("one"));
    await tab.run(`window.first = document.querySelector('[role="alert"]')`);
    await tab.click(of("one"));
    assert.deepEqual(await said(tab), [EARLY]);
    assert.equal(await tab.run(`window.first !== document.querySelector('[role="alert"]') && !window.first.isConnected`), true, "a reader hears of an element that is new");
    await tab.focus(of("one"));
    await tab.key("down", "Enter");
    await tab.run(`window.first = document.querySelector('[role="alert"]')`);
    for (let repeat = 0; repeat < 3; repeat += 1) await tab.key("down", "Enter");
    await tab.key("up", "Enter");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    assert.equal(await tab.run(`window.first.isConnected`), true, "the repeats of a key leave what is said of it");
    // The clicks of a reader, and those that follow the one that sent the command.
    const anew = async (role: string, words: string, again: () => Promise<unknown>): Promise<void> => {
      await tab.run(`window.first = document.querySelector('[role="${role}"]')`);
      await again();
      assert.deepEqual(await tab.texts('[role="alert"], [role="status"]'), [words]);
      assert.equal(await tab.run(`window.first !== null && !window.first.isConnected`), true, `${role}: a refusal while the words of another one stand`);
    };
    const reads = (): Promise<unknown> => tab.run(`flow.reads('${of("one")}', 1, 100)`);
    await anew("alert", EARLY, reads);
    await anew("alert", EARLY, reads);
    await move(tab, 5_000);
    await tab.point(of("one"));
    for (const _ of [1, 2]) await press(tab);
    await anew("status", AGAIN, () => press(tab));
    await anew("status", AGAIN, () => tab.click(of("one")));
    assert.deepEqual(await sent(tab), [target("one")]);
    await move(tab, 5_000);
    await tab.run("flow.late(true)");
    await tab.click(of("one"));
    await tab.wait("p");
    assert.deepEqual([await sent(tab), await tab.texts("p")], [[target("one")], ['the press on "one" sent a command before, or its turn is over: each command takes a press of its own, at once']]);
  }));

test("Enter pressed again after the page moved the focus to the next item sends nothing, and Tab and Enter send at once", () =>
  on(async (tab) => {
    await move(tab, 5_000);
    await tab.focus(NONE);
    await tab.press("Tab");
    await tab.press("Enter");
    await tab.wait("ol li");
    assert.deepEqual(await sent(tab), [target("one")]);
    await tab.focus(of("two"));
    await move(tab, 499);
    await tab.press("Enter");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("one")], [EARLY]]);
    await move(tab, 1);
    await tab.press("Enter");
    await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, 2);
    assert.deepEqual(await sent(tab), [target("one"), target("two")]);
  }));

test("a key sends one command however long it is held, and none where it was held before", () =>
  on(async (tab) => {
    for (const key of ["Enter", "Space"]) {
      const before = await sent(tab);
      await move(tab, 5_000);
      await tab.focus(of("one"));
      await move(tab, 500);
      await tab.key("down", key);
      for (let repeat = 0; repeat < 5; repeat += 1) await tab.key("down", key);
      await tab.key("up", key);
      await tab.waitFor((count) => document.querySelectorAll("ol li").length === count, before.length + 1);
      assert.deepEqual([await sent(tab), await said(tab), await again(tab)], [[...before, target("one")], [], key === "Enter" ? [AGAIN] : []], `${key} is held on the control`);
      await move(tab, 5_000);
      // The key goes down where no control is, and the focus comes to one while it is held.
      await tab.focus(NONE);
      await tab.key("down", key);
      await tab.focus(of("two"));
      for (let repeat = 0; repeat < 5; repeat += 1) await tab.key("down", key);
      await tab.key("up", key);
      assert.deepEqual([await sent(tab), await said(tab)], [[...before, target("one")], [EARLY]], `${key} was held before`);
      await ask(tab, `${key} on the control`);
      // The same where the focus comes to a field, in which a held Enter presses the button of the form.
      await tab.focus(NONE);
      await tab.key("down", key);
      await tab.focus("input");
      await move(tab, 5_000);
      for (let repeat = 0; repeat < 5; repeat += 1) await tab.key("down", key);
      await tab.key("up", key);
      assert.deepEqual([await sent(tab), await said(tab)], [[...before, target("one")], key === "Enter" ? [EARLY] : []], `${key} was held before the focus came to the field`);
      await ask(tab, `${key} in the field`);
    }
  }));

test("Enter in a field presses the control of its form, and a control that waits sends nothing", () =>
  on(async (tab) => {
    await tab.focus("input");
    for (const letter of ["n", "o"]) await tab.press(letter);
    await tab.press("Enter");
    assert.deepEqual([await sent(tab), await said(tab)], [[], [EARLY]]);
    await move(tab, 5_000);
    await tab.press("Enter");
    await tab.wait("ol li");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("no")], []]);
    assert.equal(await tab.address(), "/", "the form itself is never sent");
    await tab.run("flow.wait(true)");
    await tab.wait(`${of("one")}[aria-disabled="true"]`);
    await tab.point(of("one"));
    await tab.pointer("down");
    await tab.pointer("up");
    assert.deepEqual([await sent(tab), await said(tab)], [[target("no")], []]);
  }));
