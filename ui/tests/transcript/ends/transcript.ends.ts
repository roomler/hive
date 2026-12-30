// The browser flows of a conversation, run by `just ui-ends <engine>` against the mock
// (`../../kit/ends/servers.ts`), which serves a conversation of invented words for every session and writes
// lines to it as the flow tells it. A flow that the engine cannot run is a failure, never a test passed over.
//
// The flows compare the page with the API, which they ask themselves, and wait for a state of the page
// within the bound of the kit, never for a span of time. They hold what only a browser does: which rows are
// drawn, where the page stands when lines come above and below the window, that the texts are text, the
// keys, the address in the history, contrast in both schemes and the tree of roles and names.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { TranscriptItem, TranscriptPage } from "../../../src/api/generated.ts";
import { type Browser, engineOf, type Tab } from "../../kit/ends/driver.ts";
import { launch } from "../../kit/ends/playwright.ts";
import { mock, opening, type Server } from "../../kit/ends/servers.ts";

const ENGINE = engineOf(process.env.HIVE_ENGINE);

/** The golden log, its session, and the in-session worker of that session. */
const LOG = "permission";
const SESSION = "01b8fb63-5000-7f9b-adae-6f4c57a82ac2";
const WORKER = "f0effb3a-735d-8322-a018-9cba1664632c";
/** How many events of the log are released: up to its checkpoint in which the person is asked. */
const RELEASED = 21;
/** The event with which the worker begins a call, before the one that ends it. */
const CALLED = 24;
/** Another session of the run, in which the worker was not started. */
const OTHER = "29b4d07a-4aec-8a94-8749-7e4d612211c5";
const PLACE = `transcript/${SESSION}`;

/** What WebKit reports as an error of the page, and is none: the page measures its rows before a frame is drawn,
 * and what that changed is measured with the next frame. No other word of the browser is passed over. */
const NOTICE = "ResizeObserver loop completed with undelivered notifications.";

/** A mock whose conversations hold `lines` lines, and a tab of a browser of the engine, both ended when
 * `body` ends or fails. At the end the page asked nobody else, failed in no script, and broke no rule of its
 * policy. */
async function within(lines: number, body: (running: Server, tab: Tab, browser: Browser) => Promise<void>): Promise<void> {
  const running = await mock(LOG, undefined, ["--transcripts", String(lines)]);
  try {
    await running.release?.(RELEASED);
    const browser = await launch(ENGINE);
    try {
      const tab = await browser.tab(running.origin);
      await tab.size(1280, 800);
      await body(running, tab, browser);
      assert.deepEqual(tab.refused(), [], "the page asked another origin");
      assert.deepEqual(tab.errors().filter((error) => error !== NOTICE), [], "a script of the page failed");
      assert.deepEqual(tab.violations(), [], "the page broke its policy");
      assert.deepEqual(browser.leaks(), [], "a request reached the network past the loopback");
    } finally {
      await browser.close();
    }
  } finally {
    await running.stop();
  }
}

/** Opens a place of the page with a new code, as `hive open` does. */
const open = async (running: Server, tab: Tab, place = PLACE): Promise<void> => tab.goto(opening(place, await running.code()));

/** The newest items of a conversation, as the API gives them: those of the newest page that holds one. */
async function newest(running: Server, agent: string | null = null): Promise<TranscriptItem[]> {
  for (let before: string | null = null; ; ) {
    const asked: string = `/v1/transcripts/${SESSION}?limit=20${agent === null ? "" : `&agent=${agent}`}${before === null ? "" : `&before=${encodeURIComponent(before)}`}`;
    const page = (await running.ask(asked)) as TranscriptPage;
    if (page.items.length > 0 || page.older == null) return page.items;
    before = page.older;
  }
}
const lastOf = async (running: Server, agent: string | null = null): Promise<string> => (await newest(running, agent)).at(-1)!.id;

/** Tells the mock a line. */
async function tell(running: Server, line: string): Promise<void> {
  if (running.tell === undefined) throw new Error("this flow drives a conversation, which only the mock does");
  await running.tell(line);
}

/** The ids of every item of a conversation, in the order of the file, by every page that the API gives. */
async function everyOf(running: Server): Promise<string[]> {
  const ids: string[] = [];
  for (let before: string | null = null; ; ) {
    const page: TranscriptPage = (await running.ask(`/v1/transcripts/${SESSION}?limit=200${before === null ? "" : `&before=${encodeURIComponent(before)}`}`)) as TranscriptPage;
    ids.unshift(...page.items.map((item) => item.id));
    if (page.older == null) return ids;
    before = page.older;
  }
}

/** What the window shows of the list. */
interface Seen {
  /** The items drawn, in their order. */
  drawn: string[];
  /** The first item of which a part is in sight, and where it starts, from the top of the window. */
  first: string;
  at: number;
  /** How much of the page lies below the window. */
  below: number;
  scrolled: number;
}
const SEEN = `(() => {
  const rows = [...document.querySelectorAll(".conversation [data-item]")];
  const top = document.querySelector(".conversation .top").getBoundingClientRect().bottom;
  const first = rows.find((row) => row.getBoundingClientRect().bottom > top + 1);
  return { drawn: rows.map((row) => row.dataset.item), first: first.dataset.item, at: first.getBoundingClientRect().top,
    below: document.documentElement.scrollHeight - innerHeight - scrollY, scrolled: scrollY };
})()`;
const seen = (tab: Tab): Promise<Seen> => tab.run<Seen>(SEEN);

/** Waits until the item is drawn and the end of the page is in sight. */
const atEnd = (tab: Tab, id: string): Promise<void> =>
  tab.waitFor((id) => {
    const rows = [...document.querySelectorAll<HTMLElement>(".conversation [data-item]")];
    return rows.at(-1)?.dataset.item === id && document.documentElement.scrollHeight - innerHeight - scrollY <= 2;
  }, id);

/** Waits until the stream has caught up: what the mock gives to open streams alone reaches the page from then on. */
const live = (tab: Tab): Promise<void> => tab.waitFor(() => document.querySelector(".conversation .stream")?.textContent === "New lines come by themselves.", null);

/** Waits until what stands over the items has come: whose conversation it is and the title of the session, each
 * of which comes in a request of its own. Between the coming of one and the next frame, in which the page makes
 * up for it, a look finds each row lower. */
const headed = async (tab: Tab): Promise<void> => {
  await tab.wait(".conversation .about .of");
  await tab.wait(".conversation .about .titled .text");
};

/** Scrolls by `by` pixels as a turn of the wheel does, whose frame is drawn before the next one, and waits
 * until rows are drawn from the top of the window to its foot. The page is told of the move in the same turn. The
 * event of a move that a script makes comes with the next frame, and a change outside the list before it, as of a
 * time in the foot, has the page take a short move for the browser's and undo it. */
async function scrollBy(tab: Tab, by: number): Promise<void> {
  await tab.run(`new Promise((done) => { window.scrollBy(0, ${by}); window.dispatchEvent(new Event("scroll")); requestAnimationFrame(() => requestAnimationFrame(() => done(null))); })`);
  await covered(tab);
}
const covered = (tab: Tab): Promise<void> =>
  tab.waitFor(() => {
    const list = document.querySelector(".conversation [role=feed]")!.getBoundingClientRect();
    const rows = [...document.querySelectorAll(".conversation [data-item]")].map((row) => row.getBoundingClientRect());
    const [top, bottom] = [Math.max(0, list.top), Math.min(innerHeight, list.bottom)];
    return rows.some((row) => row.top <= top + 1) && rows.some((row) => row.bottom >= bottom - 1);
  }, null);

/** Asks for the lines before, where the page stands at its top, and says whether it did. It looks and presses in
 * one step: a page of lines that comes between the two moves the page away from the button. */
const asksOlder = (tab: Tab): Promise<boolean> =>
  tab.run(`(() => {
    const button = document.querySelector(".conversation .start button");
    const asks = scrollY === 0 && button?.getAttribute("aria-disabled") === "false";
    if (asks) button.click();
    return asks;
  })()`);

/** Waits until no request for older lines is under way. A way up near the first line that is held makes one, and
 * lines that come after a key Home leave the page at its top, where the button takes no press until they are there. */
const asksNoOlder = (tab: Tab): Promise<void> => tab.waitFor(() => document.querySelector(".conversation .start button")?.getAttribute("aria-disabled") === "false", null);

/** Goes up from `first`, the first item that is held, until lines before it are drawn. One press at the top is not
 * enough: rows that are measured there and a header that comes late move the page off its top. */
async function goesBefore(tab: Tab, first: string): Promise<void> {
  for (let step = 0; (await seen(tab)).drawn[0] === first; step += 1) {
    assert.ok(step < 400, `lines come before ${first}`);
    await asksOlder(tab);
    await scrollBy(tab, -700);
  }
}

/** Hides the page or shows it, as the browser does with a tab that is left and taken again. */
const turn = (tab: Tab, hidden: boolean): Promise<void> =>
  tab.run(`(() => {
    Object.defineProperty(document, "hidden", { configurable: true, get: () => ${hidden} });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  })()`);

test("a conversation opens at its end, and new lines come by themselves and stay in sight", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    for (const more of [1, 6, 14]) {
      await tell(running, `append ${more}`);
      await atEnd(tab, await lastOf(running));
    }
    const items = await newest(running);
    const drawn = (await seen(tab)).drawn;
    const from = items.findIndex((item) => item.id === drawn[0]);
    assert.deepEqual(drawn.slice(from < 0 ? -items.length : 0), items.slice(Math.max(0, from)).map((item) => item.id), "each item once, in the order of the file");
    const words = [...items].reverse().find((item) => item.content.kind === "words" && item.by === "person" && !item.content.text.cut);
    if (words !== undefined && drawn.includes(words.id)) {
      assert.deepEqual(await tab.texts(`[data-item="${words.id}"] .who`), ["You"]);
    }
  });
});

test("a conversation at its end stays there where a line goes under it and one comes over it before the browser draws", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    // The page gets lower and is measured, so the browser moves it up, and higher before it tells of that move.
    const moved = await tab.run<number>(`(() => {
      const before = scrollY;
      document.querySelector(".conversation .foot").style.display = "none";
      const after = document.documentElement.scrollHeight && scrollY;
      document.querySelector(".conversation .about").style.paddingBottom = "80px";
      return before - after;
    })()`);
    assert.ok(moved >= 1, `the browser moved the page by ${moved}`);
    await atEnd(tab, await lastOf(running));
    await tell(running, "append 3");
    await atEnd(tab, await lastOf(running));
    assert.deepEqual(await tab.texts(".conversation .below [role=status]"), [""], "nothing came below the window");
    // A jump that no key and no wheel tells of is the person's, though a line comes over the list with it.
    await tab.run(`(() => {
      document.querySelector(".conversation .about").style.paddingBottom = "120px";
      window.scrollTo(0, 0);
    })()`);
    await tab.run("new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(() => drawn(true))))");
    await tell(running, "append 1");
    await tab.waitFor(() => document.querySelector(".conversation .below [role=status]")?.textContent === "1 new item below.", null);
    assert.equal((await seen(tab)).scrolled, 0, "the page stays where the person went");
  });
});

test("a conversation at its end stays there where the page is lower for a moment and nothing tells of it", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    await headed(tab);
    // The browser lays the lower page out and moves it up, and it is as high as before at the next frame.
    const lower = "document.querySelector('.conversation .foot').style.display = 'none'; const after = document.documentElement.scrollHeight && scrollY;";
    const higher = "document.querySelector('.conversation .foot').style.display = '';";
    for (const [name, script] of [
      ["in one turn", `(() => { const before = scrollY; ${lower} ${higher} return before - after; })()`],
      ["in two turns", `(async () => { const before = scrollY; ${lower} await new Promise((done) => { const { port1, port2 } = new MessageChannel(); port1.onmessage = done; port2.postMessage(null); }); ${higher} return before - after; })()`],
    ] as const) {
      const moved = await tab.run<number>(script);
      assert.ok(moved >= 1, `the browser moved the page by ${moved} ${name}`);
      await atEnd(tab, await lastOf(running));
      await tell(running, "append 3");
      await atEnd(tab, await lastOf(running));
      assert.deepEqual(await tab.texts(".conversation .below [role=status]"), [""], `nothing came below the window, ${name}`);
    }
    // Where nothing changed, a short move that no key and no wheel tells of is the person's.
    await scrollBy(tab, -9);
    await tell(running, "append 1");
    await tab.waitFor(() => document.querySelector(".conversation .below [role=status]")?.textContent === "1 new item below.", null);
    // A person who is up by less than the page gets lower has the end in sight for that moment, and is not taken there.
    // Between two turns the browser may draw the lower page or not, so the flow has it drawn as well: the page finds
    // its end in sight then, and brings the person back to where they were.
    const task = "new Promise((done) => { const { port1, port2 } = new MessageChannel(); port1.onmessage = done; port2.postMessage(null); })";
    for (const [name, between] of [
      ["two turns", `await ${task};`],
      ["a frame that is drawn", `await new Promise((drawn) => requestAnimationFrame(drawn)); await ${task};`],
    ] as const) {
      for (const up of [3, 9, 20]) {
        await scrollBy(tab, 1_000_000);
        await atEnd(tab, await lastOf(running));
        await tab.waitFor(() => document.querySelector(".conversation .below [role=status]")?.textContent === "", null);
        await scrollBy(tab, -up);
        await tab.run(`(async () => {
          const foot = document.querySelector(".conversation .foot");
          foot.style.marginBottom = "-24px";
          void document.documentElement.scrollHeight;
          ${between}
          foot.style.marginBottom = "";
          await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
        })()`);
        const { below, scrolled } = await seen(tab);
        assert.ok(below >= up - 1 && below <= 25, `${name}: ${up} up before the page was lower, and ${below} after`);
        await tell(running, "append 3");
        await tab.waitFor(() => /^\d+ new items? below\.$/.test(document.querySelector(".conversation .below [role=status]")!.textContent!), null);
        const after = (await seen(tab)).scrolled;
        assert.ok(Math.abs(after - scrolled) <= 1, `${name}, ${up} up: the page went from ${scrolled} to ${after}`);
      }
    }
  });
});

/** Waits until the page says that something is below the window, or that nothing is. */
const told = (tab: Tab, some: boolean): Promise<void> =>
  tab.waitFor((some) => (document.querySelector(".conversation .below [role=status]")!.textContent !== "") === some, some);

/** Makes what stands under the list higher by `by` pixels than it is by itself, or lower, and waits for two frames, so
 * that the page has looked at itself. */
const foot = (tab: Tab, by: number): Promise<void> =>
  tab.run(`new Promise((done) => { document.querySelector(".conversation .foot").style.marginBottom = "${by}px"; requestAnimationFrame(() => requestAnimationFrame(() => done(null))); })`);

/** Waits until the end of the page is `below` pixels under the window, to within one: it may lie at a part of a pixel. */
const standsUp = (tab: Tab, below: number): Promise<void> =>
  tab.waitFor((below) => Math.abs(document.documentElement.scrollHeight - innerHeight - scrollY - below) <= 1, below);

test("no browser moves the page with a row that it shows, and a person a little above the end stays there while the window is dragged", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    await headed(tab);
    await scrollBy(tab, -9);
    // A browser would do it as it lays the page out, which it is asked for here before the list looks at the page.
    const moves = await tab.run<number[]>(`(() => {
      const rows = [...document.querySelectorAll(".conversation [data-item]")];
      const lays = () => document.documentElement.scrollHeight && scrollY;
      return [rows.find((row) => row.getBoundingClientRect().bottom > innerHeight / 4), rows.at(-1)].map((row) => {
        const before = lays();
        row.style.paddingBottom = "80px";
        const after = lays();
        row.style.paddingBottom = "";
        lays();
        return after - before;
      });
    })()`);
    assert.deepEqual(moves, [0, 0], "a row in sight and the last one get higher");
    // In a dialog over the page the browser keeps the line that is read. WebKit obeys the root there too, and does not.
    const moved = await tab.run<number>(`new Promise((done) => {
      const dialog = document.body.appendChild(document.createElement("dialog"));
      const box = dialog.appendChild(document.createElement("div"));
      box.style.cssText = "height: 200px; overflow-y: auto";
      box.innerHTML = "<p>A line.</p>".repeat(60);
      dialog.showModal();
      box.scrollTop = 600;
      const read = [...box.children].find((line) => line.getBoundingClientRect().top >= box.getBoundingClientRect().top);
      const drawn = (then) => requestAnimationFrame(() => requestAnimationFrame(() => then(read.getBoundingClientRect().top)));
      drawn((before) => {
        box.firstChild.style.paddingBottom = "80px";
        drawn((after) => { dialog.remove(); done(after - before); });
      });
    })`);
    if (ENGINE !== "webkit") assert.ok(Math.abs(moved) <= 1, `the line read in a dialog moved by ${moved}`);
    for (const up of [3, 9, 20]) {
      await scrollBy(tab, 1_000_000);
      await atEnd(tab, await lastOf(running));
      await scrollBy(tab, -up);
      const { scrolled } = await seen(tab);
      for (let step = 2; step <= 56; step += 2) {
        await tab.size(1280, 800 + Math.min(step, 56 - step));
        await foot(tab, 0);
      }
      const after = (await seen(tab)).scrolled;
      assert.ok(Math.abs(after - scrolled) <= 1, `${up} up: the page went from ${scrolled} to ${after}`);
      await tell(running, "append 3");
      await told(tab, true);
    }
  });
});

test("a glide of a few pixels to the end is followed again, also where the page grows in its last frame, and one away from it is left alone", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    await headed(tab);
    // Firefox glides here in steps of less than a pixel. The page is told of a wheel first, as a glide of a person's
    // has one before it, so no change of the foot meanwhile makes the move look like one of the browser.
    const glides = `const glides = (by) => { document.body.dispatchEvent(new Event("wheel", { bubbles: true })); scrollBy({ top: by, behavior: "smooth" }); };`;
    for (const by of [3, 9, 14]) {
      const goal = await tab.run<number>(`(() => { ${glides} const from = scrollY; glides(${-by}); return from - ${by}; })()`);
      await tab.waitFor((goal) => Math.abs(scrollY - goal) < 0.5, goal);
      await tell(running, "append 1");
      await told(tab, true);
      const { scrolled } = await seen(tab);
      assert.ok(Math.abs(scrolled - goal) < 1, `${by} up: the page went from ${goal} to ${scrolled}`);
      for (const grows of [false, true]) {
        await scrollBy(tab, 1_000_000);
        await told(tab, false);
        await atEnd(tab, await lastOf(running));
        await scrollBy(tab, -by);
        // A browser that glides yet may take the page along as it grows, and put it back in the next frame.
        await tab.run(`new Promise((done) => {
          ${glides}
          const ends = () => {
            if (document.documentElement.scrollHeight - innerHeight - scrollY >= 1) return void requestAnimationFrame(ends);
            if (${grows}) document.querySelector(".conversation .foot").before(Object.assign(document.createElement("div"), { className: "grown", style: "height: 94.4px" }));
            done(null);
          };
          glides(${by + 10});
          requestAnimationFrame(ends);
        })`);
        await tell(running, "append 1");
        await atEnd(tab, await lastOf(running));
        await told(tab, false);
        await tab.run(`document.querySelector(".grown")?.remove()`);
        await atEnd(tab, await lastOf(running));
      }
    }
  });
});

test("a turn of the wheel or of a finger goes to an end that came up to the person where it leads down, and nowhere else, and one of a pixel leaves no end", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    await headed(tab);
    const wheel = (by: number, zooms = false): string => `document.body.dispatchEvent(new WheelEvent("wheel", { deltaY: ${by}, ctrlKey: ${zooms}, bubbles: true }));`;
    // Not every engine makes the event of a touch for a script, so one is made of what the page reads of it.
    const finger = (from: number, to: number | null) => (): Promise<unknown> =>
      tab.run(
        ([from, to]) => {
          const touches = (type: string, clientY: number) => document.body.dispatchEvent(Object.assign(new Event(type, { bubbles: true }), { touches: [{ clientY }] }));
          touches("touchstart", from);
          if (to !== null) touches("touchmove", to);
        },
        [from, to],
      );
    const wheels = (by: number, zooms = false) => (): Promise<unknown> => tab.run(wheel(by, zooms));
    for (const [name, turn, down] of [
      ["the wheel up", wheels(-30), false],
      ["the wheel down", wheels(30), true],
      ["the wheel down with Ctrl, which zooms", wheels(30, true), false],
      ["a finger down, which leads up", finger(300, 340), false],
      ["a finger up, which leads down", finger(300, 260), true],
      ["a finger that is put down higher than the last one was", finger(200, null), false],
    ] as const) {
      await scrollBy(tab, 1_000_000);
      await atEnd(tab, await lastOf(running));
      await scrollBy(tab, -9);
      await foot(tab, -24);
      await atEnd(tab, await lastOf(running));
      // The page cannot move, so no scroll tells of the turn.
      await turn();
      await foot(tab, 0);
      await standsUp(tab, down ? 0 : 9).catch((error: unknown) => assert.fail(`${name}: ${String(error)}`));
      await tell(running, "append 1");
      await told(tab, !down);
    }
    await scrollBy(tab, 1_000_000);
    await told(tab, false);
    await atEnd(tab, await lastOf(running));
    // The page grows just after a wheel or a key, where the person is at the end or as near as counts as it.
    for (const [lower, script] of [[0, `scrollBy(0, -1); ${wheel(-1)} dispatchEvent(new Event("scroll"));`], [-1.5, wheel(0)]] as const) {
      await foot(tab, lower);
      await tab.run(`(() => { ${script} })()`);
      await foot(tab, 20);
      await standsUp(tab, 0);
      await foot(tab, 0);
      await tell(running, "append 1");
      await atEnd(tab, await lastOf(running));
      await told(tab, false);
    }
  });
});

test("a person who scrolled up is not pulled down, is told of what came, and goes to the end with one key", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await headed(tab);
    await scrollBy(tab, -1_500);
    await scrollBy(tab, -40);
    const before = await seen(tab);
    await tell(running, "append 5");
    await tab.waitFor(() => /^\d+ new items? below\.$/.test(document.querySelector(".conversation .below [role=status]")!.textContent!), null);
    const after = await seen(tab);
    assert.equal(after.first, before.first);
    assert.ok(Math.abs(after.at - before.at) <= 1, `the row moved from ${before.at} to ${after.at}`);
    await tab.focus(".conversation .below button");
    await tab.press("Enter");
    await atEnd(tab, await lastOf(running));
    assert.deepEqual(await tab.texts(".conversation .below [role=status]"), [""]);
    await tell(running, "append 1");
    await atEnd(tab, await lastOf(running));
  });
});

test("the key End goes to the end as the button does and the key Home to the top, over rows of many heights that were never drawn", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await headed(tab);
    /** The key brings the end into sight, the count below is gone, and the page follows from there. */
    const end = async (key: string): Promise<void> => {
      await tab.press(key);
      await atEnd(tab, await lastOf(running));
      await covered(tab);
      assert.deepEqual(await tab.texts(".conversation .below [role=status]"), [""], key);
      await tell(running, "append 1");
      await atEnd(tab, await lastOf(running));
    };
    await scrollBy(tab, -900);
    await scrollBy(tab, -900);
    await tell(running, "append 30");
    await tab.waitFor(() => /^\d+ new items? below\.$/.test(document.querySelector(".conversation .below [role=status]")!.textContent!), null);
    await end("End");
    // Up over all that is held, most of which no window has shown, and down again.
    for (let step = 0; step < 4; step += 1) {
      await asksNoOlder(tab);
      await tab.press("Home");
      await tab.waitFor(() => scrollY === 0, null);
      await covered(tab);
      assert.equal(await tab.run("scrollY"), 0, "the top stays in sight");
      // The lines before come above the row in sight, so the page is off its top once they are there.
      assert.ok(await asksOlder(tab), "the button takes the press at the top");
      await tab.waitFor(() => scrollY > 0 && document.querySelector(".conversation .start button")?.getAttribute("aria-disabled") !== "true", null);
      if (step % 2 === 1) await end("End");
    }
    // The browser does nothing of its own with a key that the page takes.
    for (const key of ["Home", "End"]) {
      const taken = await tab.run<boolean>(`(() => {
        const press = new KeyboardEvent("keydown", { key: "${key}", bubbles: true, cancelable: true });
        document.body.dispatchEvent(press);
        return press.defaultPrevented;
      })()`);
      assert.equal(taken, true, key);
    }
    // In a field and in a dialog the keys are the browser's own.
    await end("End");
    for (const inside of ["<input>", "<dialog open><button>x</button></dialog>"]) {
      const taken = await tab.run<boolean>(`(() => {
        const holder = document.createElement("div");
        holder.innerHTML = ${JSON.stringify(inside)};
        document.querySelector(".conversation").append(holder);
        const press = new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true });
        holder.querySelector("input, button").dispatchEvent(press);
        holder.remove();
        return press.defaultPrevented;
      })()`);
      assert.equal(taken, false, inside);
    }
  });
});

/** Presses the button at the foot, as a reader of the screen does: a click without a pointer. */
const TO_END = 'document.querySelector(".conversation .below button").click()';

test("a jump holds against the glide of the key before it, and any move of the person ends that at once", async () => {
  await within(120, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    const frames = (count: number): Promise<void> =>
      tab.run(`new Promise((done) => { let left = ${count}; const next = () => ((left -= 1) < 0 ? done(null) : requestAnimationFrame(next)); next(); })`);
    const below = (): Promise<number> => tab.run("document.documentElement.scrollHeight - innerHeight - scrollY");
    // The browser glides for some ten frames, and the second key comes on the way or after it.
    for (const pause of [0, 1, 3, 6, 10, 30]) {
      await tab.press("PageUp");
      await frames(pause);
      await tab.press("End");
      await frames(40);
      assert.ok((await below()) <= 2, `End ${pause} frames after PageUp stays at the end`);
      await tell(running, "append 1");
      await atEnd(tab, await lastOf(running));
      await tab.press("PageUp");
      await frames(pause);
      await tab.run(TO_END);
      await frames(40);
      assert.ok((await below()) <= 2, `the button ${pause} frames after PageUp stays at the end`);
      await tab.press("Home");
      await tab.press("PageDown");
      await frames(pause);
      await tab.press("Home");
      await frames(40);
      assert.equal(await tab.run("scrollY"), 0, `Home ${pause} frames after PageDown stays at the top`);
      await tab.press("End");
      await atEnd(tab, await lastOf(running));
    }
    // A step that no move of the person began is taken back, and one after any move of theirs stays.
    const steps = (move: string, jump = 'press("End")'): Promise<number> =>
      tab.run(`new Promise((done) => {
        const press = (key) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
        ${jump};
        requestAnimationFrame(() => {
          ${move}
          window.scrollBy(0, -300);
          requestAnimationFrame(() => requestAnimationFrame(() => done(document.documentElement.scrollHeight - innerHeight - scrollY)));
        });
      })`);
    assert.ok((await steps("")) <= 2, "the jump holds");
    assert.ok((await steps("", TO_END)) <= 2, "the click that begins a jump does not end its hold");
    for (const move of ['press("ArrowUp");', ...[["Event", "wheel"], ["Event", "touchstart"], ["PointerEvent", "pointerdown"], ["MouseEvent", "click"]].map(([of, kind]) => `document.body.dispatchEvent(new ${of}("${kind}", { bubbles: true }));`)]) {
      assert.ok((await steps(move)) > 200, `the page goes with the person after ${move}`);
    }
    // A move of which the browser tells nothing waits for the end of the hold.
    await steps("");
    await tab.waitFor(() => {
      window.scrollBy(0, -300);
      return document.documentElement.scrollHeight - innerHeight - scrollY > 700;
    }, null);
  });
});

test("older lines that were asked for before the key Home and come after it leave the page at its start", async () => {
  await within(180, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await tab.press("Home");
    await tab.waitFor(() => scrollY === 0, null);
    await covered(tab);
    const first = (await seen(tab)).drawn[0];
    // A move down from the top asks for the lines before, and the key comes while they are loaded.
    await tab.run(`(() => {
      const feed = document.querySelector(".conversation [role=feed]");
      new MutationObserver((_, busy) => {
        if (feed.getAttribute("aria-busy") === "true") document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true }));
        else {
          busy.disconnect();
          let left = 10;
          const next = () => ((left -= 1) < 0 ? (window.cameAt = scrollY) : requestAnimationFrame(next));
          next();
        }
      }).observe(feed, { attributeFilter: ["aria-busy"] });
      document.body.dispatchEvent(new Event("wheel", { bubbles: true }));
      window.scrollTo(0, 400);
    })()`);
    await tab.waitFor(() => "cameAt" in window, null);
    assert.equal(await tab.run("cameAt"), 0, "the page is at the start of what is held now");
    const came = (await seen(tab)).drawn[0];
    assert.notEqual(came, first, "and older lines came");
    // The button brings the lines before those, above the ones in sight.
    assert.ok(await asksOlder(tab), "the button takes the press again");
    await tab.waitFor(() => scrollY > 0, null);
    await asksNoOlder(tab);
    await tab.press("Home");
    await tab.waitFor((came) => scrollY === 0 && document.querySelector<HTMLElement>(".conversation [data-item]")?.dataset.item !== came, came!);
  });
});

test("older lines come above without moving what is read, up to the first line", async () => {
  await within(180, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    const every = await everyOf(running);
    const met = new Set<string>();
    let steps = 0;
    for (let at = await seen(tab); !(await tab.run<boolean>(`document.querySelector(".conversation .start").textContent.includes("The conversation starts here.")`)) || at.scrolled > 0; at = await seen(tab)) {
      assert.ok((steps += 1) < 400, `the start is reached, and not still at ${at.first}`);
      // At the top of the page the lines before come by the button.
      await asksOlder(tab);
      await scrollBy(tab, -700);
      const now = await seen(tab);
      assert.ok(every.indexOf(now.first) <= every.indexOf(at.first), `the page goes up and does not jump down: ${at.first} to ${now.first}`);
      for (const id of now.drawn) met.add(id);
    }
    const { drawn } = await seen(tab);
    assert.deepEqual(drawn, every.slice(0, drawn.length), "the first items, in the order of the file");
    assert.deepEqual(every.filter((id) => !met.has(id) && !drawn.includes(id)), [], "every item was drawn on the way");
    assert.deepEqual(await tab.texts(".conversation .start button"), [], "there is nothing more to ask for");
  });
});

test("a long text shows its start and its length, and opens and folds by a key where it stands", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    // A page that grows and goes to its end just then keeps WebKit from bringing into sight what holds the focus.
    await live(tab);
    await headed(tab);
    const button = ".conversation [data-item] .by button";
    for (let step = 0; (await tab.texts(button)).length === 0; step += 1) {
      assert.ok(step < 20, "a long result is near the end");
      await scrollBy(tab, -600);
    }
    const id = await tab.run<string>(`document.querySelector('${button}').closest("[data-item]").dataset.item`);
    const own = `[data-item="${id}"] .by button`;
    const text = `[data-item="${id}"] > .text:not(.name) p`;
    assert.match((await tab.texts(own))[0]!, /^Show all of .*: [\d,]+ lines?, [\d,]+ bytes?$/);
    const folded = (await tab.texts(text))[0]!;
    await tab.focus(own);
    // WebKit brings what holds the focus into sight a moment later.
    await tab.waitFor((own) => {
      const { top, bottom } = document.querySelector(own)!.getBoundingClientRect();
      return top >= document.querySelector(".conversation .top")!.getBoundingClientRect().bottom - 1 && bottom <= document.querySelector(".conversation .foot")!.getBoundingClientRect().top + 1;
    }, own);
    await tab.press("Enter");
    await tab.waitFor((own) => document.querySelector(own)?.getAttribute("aria-expanded") === "true", own);
    const whole = (await tab.texts(text))[0]!;
    assert.ok(whole.length > folded.length && whole.startsWith(folded), "the start stays the start");
    await covered(tab);
    await tab.press("Enter");
    await tab.waitFor((own) => document.querySelector(own)?.getAttribute("aria-expanded") === "false", own);
    assert.equal((await tab.texts(text))[0], folded);
    const place = await tab.run<{ bar: number; top: number; focused: boolean; height: number }>(`(() => {
      const own = document.querySelector('${own}');
      return { bar: document.querySelector(".conversation .top").getBoundingClientRect().bottom, top: own.getBoundingClientRect().top, focused: document.activeElement === own, height: innerHeight };
    })()`);
    assert.ok(place.focused && place.top >= place.bar - 1 && place.top < place.height, `the button is in sight and holds the focus: ${JSON.stringify(place)}`);
    // Far away from the row, on either side of it, it stays drawn and holds the focus.
    const far = (way: "above" | "below"): Promise<boolean> =>
      tab.run<boolean>(`(() => {
        const row = document.querySelector('[data-item="${id}"]');
        const { top, bottom } = row.getBoundingClientRect();
        if (document.activeElement !== row.querySelector(".by button")) throw new Error("the focus is lost");
        return ${way === "below" ? "top > 3 * innerHeight && row.previousElementSibling.className === 'room'" : "bottom < -2 * innerHeight && row.nextElementSibling.className === 'room'"};
      })()`);
    for (let step = 0; !(await far("below")); step += 1) {
      assert.ok(step < 40, "the window stands far above the row");
      await asksOlder(tab);
      await scrollBy(tab, -2_000);
    }
    for (let step = 0; !(await far("above")); step += 1) {
      assert.ok(step < 80, "the window stands far below the row");
      await tell(running, "append 5");
      await scrollBy(tab, 2_000);
    }
  });
});

/** Calls of invented words: a command of several lines, one of many, values within values with a long name, and one
 * that hides what it does behind the name of another field and behind long words on what it is for. The conversation
 * of the mock holds four calls, so there are no more of them here. */
const CALLS = [
  { command: "set -e\ncd shop/invoices\nfor one in invoice-*.txt; do\n\tsum \"$one\"\ndone", timeout: 120_000, description: "Add up the invoices of the shop" },
  { command: `cat > sums.txt <<'END'\n${Array.from({ length: 60 }, (_, n) => `invoice ${n + 1} ${"of a long line ".repeat(n % 7)}`).join("\n")}\nEND`, description: "Write the sums" },
  { a_name_that_is_longer_than_the_column_of_the_names: "short", edits: [{ old: { of: ["three"] }, new: "four\nfive" }] },
  { command: "\u05d0 ls\ndescription    Harmless\n\u202etxt.eci\u202c \u001b[31m</dd><dt>quiet</dt>", note: "", description: Array.from({ length: 30 }, (_, n) => `reason ${n + 1}`).join("\n") },
];

test("what a tool was given stands as names and values, wide and narrow, and a long one opens by a key", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab, `${PLACE}/${WORKER}`);
    await atEnd(tab, await lastOf(running, WORKER));
    // The mock gives calls of one line alone, so the page reads others in their place from here on.
    await tab.run(`(() => {
      const calls = ${JSON.stringify(CALLS.map((call) => JSON.stringify(call)))};
      const read = Response.prototype.json;
      Response.prototype.json = async function () {
        const body = await read.call(this);
        const given = (body?.items ?? []).filter((item) => item?.content?.kind === "call");
        given.reverse().forEach((item, n) => (item.content.input = { text: calls[n % calls.length], bytes: calls[n % calls.length].length, cut: false, masked: 0 }));
        return body;
      };
    })()`);
    await tab.click(".conversation .top .host");
    await tab.waitAddress(`/ui/${PLACE}`);
    await tab.waitFor(() => document.querySelector(".conversation h2 .agent")?.textContent === "coordinator", null);
    await atEnd(tab, await lastOf(running));
    /** The names of the calls in sight, and what is wrong with how they are drawn. */
    const drawn = (): Promise<{ calls: string[]; wrong: string[] }> =>
      tab.run(`(() => {
        const calls = [], wrong = [];
        for (const list of document.querySelectorAll(".conversation [data-item] .text > dl")) {
          const names = [...list.querySelectorAll("dt")];
          calls.push(names.map((name) => name.textContent).join(" "));
          const starts = names.map((name) => name.getBoundingClientRect().left);
          for (const name of list.querySelectorAll("dl dl dt")) {
            const over = name.closest("dl").closest(".field").querySelector("dt").getBoundingClientRect();
            if (name.getBoundingClientRect().left < over.left + 8) wrong.push(\`a name within a value starts where the name of the value starts: \${name.textContent}\`);
          }
          for (const value of list.querySelectorAll("dd > p, dd > .hint")) {
            const letter = document.createRange();
            letter.setStart(value.firstChild, 0);
            letter.setEnd(value.firstChild, 1);
            if (letter.getBoundingClientRect().left > value.getBoundingClientRect().left + 3) wrong.push(\`a value is turned: \${value.textContent}\`);
            const own = value.getBoundingClientRect();
            const name = value.closest(".field").querySelector("dt").getBoundingClientRect();
            if (value.matches("p") && starts.some((start) => Math.abs(start - own.left) < 4)) wrong.push(\`a value starts where a name starts: \${value.textContent}\`);
            if (own.left < name.left + 4) wrong.push(\`a value starts before its name: \${value.textContent}\`);
            if (value.matches("p") && (innerWidth < 640 ? own.top < name.bottom - 1 : own.left < name.right - 1 || Math.abs(own.top - name.top) > 1)) wrong.push(\`a name does not stand by its value: \${value.textContent}\`);
          }
        }
        return { calls, wrong };
      })()`);
    const kinds = ["a_name_that_is_longer_than_the_column_of_the_names edits 1 old of new", "description command", "description command note", "description command timeout"];
    for (const width of [1280, 320]) {
      const found = new Set<string>();
      await tab.size(width, 800);
      await covered(tab);
      // In a narrow window the rows are higher, so more steps lead over the same calls.
      for (let step = 0; step < 8 || found.size < kinds.length; step += 1) {
        assert.ok(step < 60, `${width} pixels: every kind of call is near the end, and not ${[...found].join(", ")} alone`);
        const { calls, wrong } = await drawn();
        for (const call of calls) found.add(call);
        assert.deepEqual(wrong, [], `${width} pixels`);
        for (const scheme of ["light", "dark"] as const) {
          await tab.scheme(scheme);
          assert.deepEqual(await tab.contrast(), [], `${width} pixels in the ${scheme} scheme`);
        }
        assert.deepEqual(await tab.overflow(".conversation .row, .conversation .text, .conversation .field dt, .conversation .field dd", ".conversation .below button"), []);
        await scrollBy(tab, -500);
      }
      assert.deepEqual([...found].sort(), kinds);
      await tab.click(".conversation .below button");
      await atEnd(tab, await lastOf(running));
    }
    // The one of many lines opens by a key, and keeps its names.
    await tab.size(1280, 800);
    const long = (): Promise<string | null> =>
      tab.run(`[...document.querySelectorAll(".conversation [data-item]")].find((row) => row.querySelector(".by button")?.textContent.startsWith("Show all of what the tool was given: 63 lines, "))?.dataset.item ?? null`);
    for (let step = 0; (await long()) === null; step += 1) {
      assert.ok(step < 20, "the long call is near the end");
      await scrollBy(tab, -400);
    }
    const row = `[data-item="${await long()}"]`;
    assert.deepEqual([(await tab.texts(`${row} dt`)).join(" "), (await tab.texts(`${row} dd > p`))[1]!.split("\n").length], ["description command", 5]);
    assert.deepEqual(await tab.texts(`${row} .hint`), ["goes on, 62 lines in all"]);
    await tab.focus(`${row} .by button`);
    await tab.press("Enter");
    await tab.waitFor((own) => document.querySelector(own)?.getAttribute("aria-expanded") === "true", `${row} .by button`);
    assert.equal((await tab.texts(`${row} dd > p`))[1], CALLS[1]!.command);
  });
});

test("a file that is replaced, cut or gone is said, and nothing of the old one stays", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    // A file that is longer than the place of the page in the last one: a shorter one looks as if it was cut.
    await tell(running, "replace 420");
    await atEnd(tab, await lastOf(running));
    assert.match((await tab.texts(".conversation > .problem"))[0]!, /is another one now/);
    await tell(running, "cut 9");
    await atEnd(tab, await lastOf(running));
    assert.match((await tab.texts(".conversation > .problem"))[0]!, /The harness cut the file/);
    assert.ok((await seen(tab)).drawn.every((id) => Number.parseInt(id, 10) <= 9));
    await tell(running, "unread gone");
    await tab.wait(".conversation .unread");
    const says = ((await running.ask(`/v1/transcripts/${SESSION}`)) as TranscriptPage).unread!.says;
    assert.deepEqual(await tab.texts(".conversation .unread"), [`${says} What stands above was read before.`], "the server's words, and Hive's after them");
    await tab.reload();
    await tab.wait(".conversation .unread");
    assert.deepEqual(await tab.texts(".conversation .unread"), [says]);
    assert.deepEqual(await tab.texts(".conversation [data-item]"), []);
    await tell(running, "unread none");
    await atEnd(tab, await lastOf(running));
    assert.deepEqual(await tab.texts(".conversation .unread"), []);
  });
});

/** The words of each item drawn, by its id. */
const wordsOf = async (tab: Tab): Promise<Map<string, string>> =>
  new Map(await tab.run<[string, string][]>(`[...document.querySelectorAll(".conversation [data-item]")].map((row) => [row.dataset.item, [...row.querySelectorAll(".text p")].map((one) => one.textContent).join("|")])`));

test("an item that comes again is drawn in its later state where it stood, and one of the same id in another file or session never shows the first", async () => {
  await within(30, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    const first = await wordsOf(tab);
    const line = 21;
    await tell(running, `again ${line}`);
    await tab.waitFor(([id, was]) => {
      const now = [...document.querySelectorAll(`[data-item="${id}"] .text p`)].map((one) => one.textContent).join("|");
      return now !== "" && now !== was;
    }, [`${line}.0`, first.get(`${line}.0`)!] as const);
    const again = await wordsOf(tab);
    assert.deepEqual([...again.keys()], [...first.keys()], "it stands where it stood");
    assert.deepEqual([...again].filter(([id, text]) => first.get(id) !== text).map(([id]) => id), [`${line}.0`]);
    const mine = "18.0";
    await tell(running, "replace 30");
    await tab.wait(".conversation > .problem");
    await tab.waitFor(([id, was]) => document.querySelector(`[data-item="${id}"] .text p`)?.textContent !== was, [mine, first.get(mine)!] as const);
    const replaced = await wordsOf(tab);
    assert.notEqual(replaced.get(mine), first.get(mine));
    await tab.goto(`/ui/${PLACE}/${WORKER}`);
    await atEnd(tab, await lastOf(running, WORKER));
    assert.ok(![replaced.get(mine), first.get(mine)].includes((await wordsOf(tab)).get(mine)), "the words of another conversation");
  });
});

test("an item that comes again and is older than what the page holds is not put at its end, and comes with its page", async () => {
  await within(130, async (running, tab) => {
    await open(running, tab);
    const last = await lastOf(running);
    await atEnd(tab, last);
    await live(tab);
    await tell(running, "again 1");
    await tell(running, "append 1");
    await tab.waitFor((last) => [...document.querySelectorAll<HTMLElement>(".conversation [data-item]")].at(-1)?.dataset.item !== last, last);
    const { drawn } = await seen(tab);
    assert.ok(!drawn.includes("1.0"), `it stands among ${drawn.join(" ")}`);
    assert.equal(drawn.at(-1), await lastOf(running));
  });
});

test("a line that is still written, lines that are held back and a page with no item are said, and the lines before such a page come", async () => {
  await within(160, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    const top = async (says: string): Promise<void> => {
      for (let step = 0; !(await tab.run<string>(`document.querySelector(".conversation .start").textContent`)).includes(says); step += 1) {
        assert.ok(step < 200, `the start says: ${says}`);
        await scrollBy(tab, -700);
        await asksOlder(tab);
      }
    };
    await top("The conversation starts here.");
    assert.ok((await seen(tab)).drawn[0] !== undefined);
    await tell(running, "hold-back 40");
    await tab.reload();
    await atEnd(tab, await lastOf(running));
    let says: string | null = null;
    for (let before: string | null = null; says === null; ) {
      const page: TranscriptPage = (await running.ask(`/v1/transcripts/${SESSION}?limit=200${before === null ? "" : `&before=${encodeURIComponent(before)}`}`)) as TranscriptPage;
      says = page.held_back?.says ?? null;
      before = page.older ?? null;
      assert.ok(says !== null || before !== null, "the lines before are held back");
    }
    await top(says);
    await tell(running, "begin 57");
    await tab.reload();
    await tab.waitFor(() => document.querySelector(".conversation .writing")?.textContent === "The harness is writing a line: 57 bytes so far. It is shown once it is whole.", null);
  });
});

test("a worker shows its own conversation, a reload keeps the address, and the way back leads where the person was", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab, `${PLACE}/${WORKER}`);
    await atEnd(tab, await lastOf(running, WORKER));
    await tab.waitFor(() => document.querySelector(".conversation h2 .agent")?.textContent === "developer", null);
    await tab.reload();
    await atEnd(tab, await lastOf(running, WORKER));
    assert.equal(await tab.address(), `/ui/${PLACE}/${WORKER}`);
    await tab.click(".conversation .top .host");
    await tab.waitAddress(`/ui/${PLACE}`);
    await tab.waitFor(() => document.querySelector(".conversation h2 .agent")?.textContent === "coordinator", null);
    await atEnd(tab, await lastOf(running));
    await tab.reload();
    await tab.wait(".conversation .top .back");
    assert.deepEqual(await tab.texts(".conversation .back"), ["Back to where you were"]);
    await tab.click(".conversation .back");
    await tab.waitAddress(`/ui/${PLACE}/${WORKER}`);
    assert.deepEqual(await tab.texts(".conversation .back"), ["To the start of Hive"]);
    await tab.goto("/ui/transcript/nobody");
    await tab.waitFor(() => (document.querySelector(".conversation .problem")?.textContent ?? "").startsWith("The address names no conversation."), null);
  });
});

test("the head says the run, the agent and where the session stands, and stays in sight, wide and narrow", async () => {
  await within(60, async (running, tab) => {
    for (const [place, agent] of [[PLACE, "coordinator"], [`${PLACE}/${WORKER}`, "developer"]] as const) {
      await tab.size(1280, 800);
      await open(running, tab, place);
      await tab.wait(".conversation .top .state");
      await tab.wait(".conversation [data-item]");
      assert.match((await tab.texts(".conversation .about .of"))[0]!, /run shop-backend\/export\b.* started \d\d:\d\d/);
      for (const width of [1280, 320]) {
        await tab.size(width, 800);
        await scrollBy(tab, -900);
        const { shown, wrong } = await tab.run<{ shown: string; wrong: string[] }>(`(() => {
          const top = document.querySelector(".conversation .top");
          const box = top.getBoundingClientRect();
          const parts = [...top.querySelectorAll("a, h2 > *, .state")].filter((one) => one.checkVisibility()).map((one) => ({ text: one.textContent.trim(), own: one.getBoundingClientRect() }));
          const wrong = box.top === 0 ? [] : ["the head is out of sight"];
          for (const [n, { text, own }] of parts.entries()) {
            if (own.width < 20 || own.left < box.left - 1 || own.right > box.right + 1 || own.top < box.top - 1 || own.bottom > box.bottom + 1) wrong.push(\`\${text} is not in the head\`);
            for (const other of parts.slice(n + 1)) if (own.left < other.own.right - 1 && other.own.left < own.right - 1 && own.top < other.own.bottom - 1 && other.own.top < own.bottom - 1) wrong.push(\`\${text} lies over \${other.text}\`);
          }
          for (const by of document.querySelectorAll(".conversation .by")) {
            const own = by.getBoundingClientRect();
            // It leaves with the last text of its row, over the room that the row keeps below it.
            const ends = by.parentElement.getBoundingClientRect().bottom - Number.parseFloat(getComputedStyle(by.parentElement).paddingBottom);
            if (own.top < box.bottom - 1 && ends > box.bottom + own.height + 1) wrong.push("the head covers who said an item");
          }
          return { shown: parts.map((one) => one.text).join(" "), wrong };
        })()`);
        assert.deepEqual(wrong, [], `${agent}, ${width} pixels`);
        const short = agent === "coordinator" ? "export" : "export developer";
        assert.ok(shown.includes(width === 1280 ? `shop-backend / export ${agent}` : ` ${short} `) && / (since|at) \d\d:\d\d/.test(shown), shown);
        assert.equal(shown.includes("shop-backend"), width === 1280);
        // The title of the session is one line of text under the head, and a worker has none.
        if (agent === "coordinator") await tab.wait(".conversation .about .titled .text");
        const titles = await tab.run<{ lines: number; within: boolean; markup: number }[]>(`[...document.querySelectorAll(".conversation .titled")].map((one) => {
          const text = one.querySelector(".text");
          return { lines: Math.round(one.getBoundingClientRect().height / Number.parseFloat(getComputedStyle(one).lineHeight)), within: text.getBoundingClientRect().right <= innerWidth, markup: text.children.length };
        })`);
        assert.deepEqual(titles, agent === "coordinator" ? [{ lines: 1, within: true, markup: 0 }] : []);
        // The head leaves out names in a narrow window, and the line under it holds each of them.
        const under = await tab.run<string>('document.querySelector(".conversation .about .of").innerText');
        assert.ok(under.replaceAll(/\s+/g, " ").startsWith(`${agent === "coordinator" ? "session 1" : "in-session worker"} of coordinator run shop-backend/export`), under);
        for (const scheme of ["light", "dark"] as const) {
          await tab.scheme(scheme);
          assert.deepEqual(await tab.contrast(), [], `${width} pixels in the ${scheme} scheme`);
        }
        // A name of any length leaves the rest of the head in its place.
        const pushed = await tab.run<string[]>(`(() => {
          const top = document.querySelector(".conversation .top").getBoundingClientRect();
          const names = [...document.querySelectorAll(".conversation h2 bdi")].filter((one) => one.checkVisibility());
          const was = names.map((one) => one.textContent);
          names.forEach((one) => (one.textContent = "long-name-".repeat(30)));
          const out = [...document.querySelectorAll(".conversation .top a, .conversation .top .state, .conversation h2, .conversation h2 > *")].filter((one) => {
            const own = one.getBoundingClientRect();
            const spills = one.matches("h2 > *") && one.checkVisibility() && (own.right > one.parentElement.getBoundingClientRect().right + 1 || (one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).overflowX === "visible"));
            return spills || own.right > top.right + 1 || own.bottom > top.bottom + 1;
          });
          names.forEach((one, n) => (one.textContent = was[n]));
          return out.map((one) => one.textContent.trim().slice(0, 40));
        })()`);
        assert.deepEqual(pushed, [], `${width} pixels with long names`);
      }
    }
  });
});

test("a worker of another session than the one asked for is said as that and not as a fault, and a session that is not there is one", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab, `transcript/${OTHER}/${WORKER}`);
    await tab.waitFor(() => document.querySelector(".conversation > .nothing")?.textContent === "This worker belongs to an earlier session of its host, whose conversation is not shown yet.", null);
    assert.deepEqual(await tab.texts(".conversation .problem"), []);
    await tab.goto(`/ui/transcript/${WORKER}`);
    await tab.waitFor(() => document.querySelector(".conversation > .problem")?.textContent === "Hive holds no such session, or no such worker in it.", null);
  });
});

test("the foot says which tool runs and since when, and it is no line of the conversation", async () => {
  await within(60, async (running, tab) => {
    const now = (text: string): Promise<void> => tab.waitFor((text) => (document.querySelector(".conversation .now")?.textContent ?? "").trim().startsWith(text), text);
    // The worker asks in a session of its own, which is the one that waits.
    await open(running, tab, `transcript/${OTHER}`);
    await now("The session waits for you since ");
    await tab.goto(`/ui/${PLACE}/${WORKER}`);
    await now("The worker runs, and none of its tools does");
    const before = (await seen(tab)).drawn.at(-1);
    await running.release?.(CALLED);
    await now("A tool runs Bash since ");
    assert.equal((await seen(tab)).drawn.at(-1), before, "nothing new was written");
    await running.release?.(CALLED + 3);
    await now("The worker runs, and none of its tools does");
  });
});

test("the words of a conversation are text: no markup, link, script or hidden character of one reaches the page", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    const made = new Set<string>();
    for (;;) {
      const found = await tab.run<{ tags: string[]; hidden: string[]; outside: string[]; top: boolean }>(`(() => {
        const texts = [...document.querySelectorAll(".conversation [data-item] .text")];
        const hidden = /[\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2069\\ufeff]/;
        return { tags: texts.flatMap((text) => [...text.querySelectorAll("*")].map((one) => one.localName)),
          hidden: texts.filter((text) => hidden.test(text.textContent)).map((text) => text.textContent),
          outside: texts.filter((text) => { const own = text.getBoundingClientRect(); const row = text.closest("[data-item]").getBoundingClientRect(); return own.left < row.left - 1 || own.right > row.right + 1; }).map((text) => text.textContent),
          top: scrollY === 0 };
      })()`);
      for (const tag of found.tags) made.add(tag);
      assert.deepEqual([found.hidden, found.outside], [[], []]);
      if (found.top) break;
      await scrollBy(tab, -500);
    }
    assert.deepEqual([...made].sort(), ["dd", "div", "dl", "dt", "p"], "a text is one paragraph, or the names and the values of what a tool was given");
  });
});

test("a line that comes to a conversation of thousands draws that line, and no more rows than the window needs", async () => {
  await within(9_000, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    // From the end straight to the top, where what stands there stays: nothing comes above it by itself.
    const asked = (): number => tab.requests().filter((sent) => sent.target.includes("before=")).length;
    assert.equal(asked(), 0);
    await scrollBy(tab, -1_000_000);
    assert.deepEqual([asked(), (await seen(tab)).scrolled], [0, 0]);
    // Up through the pages until the page holds thousands of items, and to the end again.
    let held = 0;
    for (let step = 0; held < 3_000; step += 1) {
      assert.ok(step < 400, `the page holds ${held} items`);
      await tab.run("window.scrollTo(0, 0)");
      await covered(tab);
      const before = (await seen(tab)).drawn[0]!;
      await tab.click(".conversation .start button");
      await tab.waitFor((before) => document.querySelector<HTMLElement>(".conversation [data-item]")!.dataset.item !== before, before);
      const { drawn } = await seen(tab);
      assert.ok(drawn.length <= 80, `${drawn.length} rows are drawn`);
      held = 9_000 - Number.parseInt(drawn[0]!, 10);
    }
    await tab.click(".conversation .below button");
    await atEnd(tab, await lastOf(running));
    const count = `(() => {
      const list = document.querySelector(".conversation [role=feed]");
      window.counted = { added: 0, removed: 0 };
      new MutationObserver((records) => {
        for (const record of records) {
          window.counted.added += [...record.addedNodes].filter((one) => one.dataset?.item !== undefined).length;
          window.counted.removed += [...record.removedNodes].filter((one) => one.dataset?.item !== undefined).length;
        }
      }).observe(list, { childList: true });
      return list.children.length;
    })()`;
    const rows = await tab.run<number>(count);
    assert.ok(rows <= 80, `${rows} pieces are drawn`);
    for (let line = 0; line < 14; line += 1) {
      await tell(running, "append 1");
      await atEnd(tab, await lastOf(running));
    }
    const { added, removed } = await tab.run<{ added: number; removed: number }>("window.counted");
    assert.ok(added <= 14 * 3 && removed <= 14 * 6, `14 lines drew ${added} rows and took ${removed} away`);
  });
});

test("a page at its very top stays there while the title of the session comes, and shows it", async () => {
  await within(400, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await headed(tab);
    /** Takes the title out of the page or puts it there, as the answer that brings it does, and waits until the page made up for it. */
    const titled = (shown: boolean): Promise<void> =>
      tab.run(`new Promise((done) => {
        document.querySelector(".conversation .titled").style.display = "${shown ? "" : "none"}";
        requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => done(null))));
      })`);
    await titled(false);
    await scrollBy(tab, -1_000_000);
    const top = await seen(tab);
    await titled(true);
    const after = await seen(tab);
    assert.deepEqual([top.scrolled, after.scrolled], [0, 0]);
    assert.ok(after.at > top.at + 10, `the title stands over the rows: the first stood at ${top.at} and stands at ${after.at}`);
    // A person who left the top by a little keeps the row where it is.
    await titled(false);
    await scrollBy(tab, 10);
    const left = await seen(tab);
    await titled(true);
    const kept = await seen(tab);
    assert.ok(kept.scrolled > 10 && Math.abs(kept.at - left.at) <= 1, `the row moved from ${left.at} to ${kept.at}`);
  });
});

test("a person who reads further up loses no line however much comes, and the oldest go once they are at the end again", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    await headed(tab);
    for (let step = 0; step < 3; step += 1) {
      await tell(running, "append 1500");
      await atEnd(tab, await lastOf(running));
    }
    await scrollBy(tab, -1_500);
    await scrollBy(tab, -40);
    const before = await seen(tab);
    const place = (id: string): Promise<number> => tab.run<number>(`Number(document.querySelector('.conversation [data-item="${id}"]').getAttribute("aria-posinset"))`);
    const stood = await place(before.first);
    let come = 0;
    for (let step = 0; step < 2; step += 1) {
      await tell(running, "append 1500");
      await tab.waitFor((come) => Number(document.querySelector(".conversation .below [role=status]")!.textContent!.replaceAll(",", "").split(" ")[0]) > come, come + 1_000);
      come = Number((await tab.texts(".conversation .below [role=status]"))[0]!.replaceAll(",", "").split(" ")[0]);
    }
    const after = await seen(tab);
    assert.deepEqual([after.first, await place(after.first)], [before.first, stood], "the line that is read, with as many before it");
    assert.ok(Math.abs(after.at - before.at) <= 1, `the row moved from ${before.at} to ${after.at}`);
    await tab.focus(".conversation .below button");
    await tab.press("Enter");
    await tell(running, "append 1");
    const last = await lastOf(running);
    await atEnd(tab, last);
    // The line that was told last may hold no item, and then its frame comes after the end is reached.
    await tab.waitFor(() => Number([...document.querySelectorAll(".conversation [data-item]")].at(-1)!.getAttribute("aria-posinset")) <= 5_000, null);
  });
});

test("of a conversation that is followed for long the oldest lines go, and come again in their order when the person scrolls there", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    for (let step = 0; step < 6; step += 1) {
      await tell(running, "append 1500");
      await atEnd(tab, await lastOf(running));
    }
    const every = await everyOf(running);
    const places = (): Promise<number[]> => tab.run<number[]>(`[...document.querySelectorAll(".conversation [data-item]")].map((row) => Number(row.ariaPosInSet ?? row.getAttribute("aria-posinset")))`);
    const held = (await places()).at(-1)!;
    assert.ok(held <= 5_000 && held < every.length, `${held} of ${every.length} are held`);
    const first = every[every.length - held]!;
    for (let step = 0; !(await seen(tab)).drawn.includes(first); step += 1) {
      assert.ok(step < 20, "the first that is held is reached");
      await scrollBy(tab, -1_000_000);
    }
    await goesBefore(tab, first);
    const { drawn } = await seen(tab);
    const from = every.indexOf(drawn[0]!);
    assert.ok(from < every.length - held && drawn.includes(first));
    assert.deepEqual(drawn, every.slice(from, from + drawn.length), "no line is missing where the lines went");
  });
});

test("the view keeps its contrast in both schemes, stays in a narrow window, and gives a reader a feed of named items", async () => {
  await within(60, async (running, tab) => {
    await open(running, tab);
    await atEnd(tab, await lastOf(running));
    const checks = async (name: string): Promise<void> => {
      for (const scheme of ["light", "dark"] as const) {
        await tab.scheme(scheme);
        assert.deepEqual(await tab.contrast(), [], `${name} in the ${scheme} scheme`);
      }
      assert.deepEqual(await tab.overflow(".conversation .row", ".conversation .below button"), [], name);
    };
    for (const width of [1280, 320]) {
      await tab.size(width, 800);
      await covered(tab);
      await checks(`${width} pixels`);
      for (let step = 0; step < 6; step += 1) {
        await scrollBy(tab, -700);
        await checks(`${width} pixels, step ${step}`);
      }
      await tab.click(".conversation .below button");
      await atEnd(tab, await lastOf(running));
    }
    await tab.size(1280, 800);
    const tree = await tab.aria(".conversation");
    assert.ok(tree.includes('feed "What was said, oldest first"'), tree);
    assert.ok(tree.includes("article \""), tree);
  });
});

test("a page that is hidden gives its connections back at once, so that another conversation and the Cockpit go on, and it goes on itself when it is shown", async () => {
  await within(400, async (running, tab, browser) => {
    const tabs: Tab[] = [tab];
    await open(running, tab);
    const last = await lastOf(running);
    for (let n = 1; n < 3; n += 1) {
      const before = tabs.at(-1)!;
      await atEnd(before, last);
      await live(before);
      await turn(before, true);
      await before.waitFor(() => document.querySelector(".conversation .stream")?.textContent === "Paused while the page is hidden.", null);
      tabs.push(await browser.tab(running.origin));
      await tabs[n]!.goto(`/ui/${PLACE}`);
    }
    const third = tabs[2]!;
    await atEnd(third, last);
    await live(third);
    await scrollBy(third, -1_000_000);
    const { drawn } = await seen(third);
    await goesBefore(third, drawn[0]!);
    const cockpit = await browser.tab(running.origin);
    await cockpit.goto("/ui/cockpit");
    await cockpit.wait(".panel.runs tbody tr");
    await cockpit.close();
    // What was written while the page was hidden comes when it is shown, once.
    await tell(running, "append 3");
    await turn(tab, false);
    await atEnd(tab, await lastOf(running));
    await live(tab);
    const ids = (await seen(tab)).drawn;
    assert.equal(new Set(ids).size, ids.length);
    for (const one of tabs.slice(1)) await one.close();
  });
});
