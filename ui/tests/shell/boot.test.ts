// The start of the page in a window of the test's own, on a clock that the test moves by hand and
// against answers that the test writes: what the page asks, what its address holds, and what it
// says, as it starts and as the window tells it of a move or of a page hidden.

import assert from "node:assert/strict";
import { test } from "node:test";

import { watch } from "vue";

import { toProjects } from "../../src/shell/address.ts";
import { CHOSEN_KEY, KEY } from "../../src/shell/door/credential.ts";
import { boot, type Page } from "../../src/shell/boot.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { RETRY_MS } from "../../src/shell/live/store.ts";
import { HandClock } from "../kit/clock.ts";

/** Lets every promise that waits on an answer settle, without waiting for any time. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
}

function answer(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

const AT = { cursor: "c.1", at: "2030-01-04T22:14:00.000Z", narrowed: null, next: null };
const INSTALLATION = { zone: "UTC", serves: [] };
const TREE = {
  ...AT,
  items: [
    { project: { id: "p-shop", name: "shop", parent: null, sealed: false }, path: "shop" },
    { project: { id: "p-media", name: "media", parent: null, sealed: false }, path: "media" },
  ],
};

/** A request that the page made. */
interface Asked {
  method: string;
  target: string;
  token: string | null;
  body: string | null;
}

/** What the page needs of a window: its storage, its address and history, its fetch, the
 * visibility of its document, and its events, each as the test sets it. */
class Window {
  readonly localStorage = new Map<string, string>() as Map<string, string> & {
    getItem(key: string): string | null;
    setItem(key: string, value: string): void;
    removeItem(key: string): void;
  };
  readonly document = { hidden: false };
  readonly asked: Asked[] = [];
  /** Every address of the history, and where the page stands in it. */
  readonly entries: string[];
  /** Each request and each change of the history, in their order. */
  readonly log: string[] = [];
  at = 0;
  reloads = 0;
  /** The answer to a request: the test sets it. */
  reply: (asked: Asked) => Response | Promise<Response> = (asked) => answerOf(asked);
  readonly #listeners = new Map<string, Set<(event: object) => void>>();
  readonly location: { pathname: string; search: string; hash: string; href: string; reload(): void };
  readonly history: { pushState(data: unknown, unused: string, url: string): void; replaceState(data: unknown, unused: string, url: string): void; readonly length: number };

  constructor(address: string) {
    this.localStorage.getItem = (key) => this.localStorage.get(key) ?? null;
    this.localStorage.setItem = (key, value) => void this.localStorage.set(key, value);
    this.localStorage.removeItem = (key) => void this.localStorage.delete(key);
    this.entries = [address];
    const place = this;
    /** The path, the query and the fragment of the entry where the page stands. */
    const parts = (): { pathname: string; search: string; hash: string } => {
      const entry = place.entries[place.at] ?? "/";
      const [rest = "", ...fragment] = entry.split("#");
      const [pathname = "", ...query] = rest.split("?");
      return { pathname, search: query.length === 0 ? "" : `?${query.join("?")}`, hash: fragment.length === 0 ? "" : `#${fragment.join("#")}` };
    };
    this.location = {
      get pathname() {
        return parts().pathname;
      },
      get search() {
        return parts().search;
      },
      get hash() {
        return parts().hash;
      },
      get href() {
        const url = parts();
        return url.pathname + url.search + url.hash;
      },
      reload() {
        place.reloads += 1;
      },
    };
    this.history = {
      pushState(_data, _unused, url) {
        place.log.push(`push ${url}`);
        place.entries.splice(place.at + 1, Infinity, url);
        place.at += 1;
      },
      replaceState(_data, _unused, url) {
        place.log.push(`replace ${url}`);
        place.entries[place.at] = url;
      },
      get length() {
        return place.entries.length;
      },
    };
  }

  /** The address that the page shows. */
  get address(): string {
    return this.location.href;
  }

  async fetch(target: string, init: RequestInit): Promise<Response> {
    const token = new Headers(init.headers).get("Authorization");
    const asked = { method: init.method ?? "GET", target, token: token?.replace(/^Bearer /, "") ?? null, body: typeof init.body === "string" ? init.body : null };
    this.asked.push(asked);
    this.log.push(`${asked.method} ${target}`);
    return this.reply(asked);
  }

  addEventListener(type: string, listener: (event: object) => void): void {
    const listeners = this.#listeners.get(type) ?? new Set();
    listeners.add(listener);
    this.#listeners.set(type, listeners);
  }

  removeEventListener(type: string, listener: (event: object) => void): void {
    this.#listeners.get(type)?.delete(listener);
  }

  /** Tells the page of `type`, with what `event` holds, as the window does. */
  fire(type: string, event: object = {}): void {
    for (const listener of [...(this.#listeners.get(type) ?? [])]) listener(event);
  }

  /** The person goes to `address` within the page, as by typing it or by a link: a new entry of
   * the history, and the events of a move. A change of the fragment alone keeps the document. */
  visit(address: string): void {
    this.history.pushState(null, "", address);
    this.fire("popstate");
    this.fire("hashchange");
  }

  /** The person goes back or forth in the history. */
  go(delta: number): void {
    this.at += delta;
    this.fire("popstate");
    this.fire("hashchange");
  }
}

/** The answers of a daemon that opens the door to the credential `t-1`, which the code `c-1`
 * gives. */
function answerOf(asked: Asked): Response {
  if (asked.target === "/v1/open") {
    const code = JSON.parse(asked.body ?? "{}").code;
    return code === "c-1" || code === "c-2" ? answer(200, { token: code === "c-1" ? "t-1" : "t-2" }) : answer(401, { error: "code_refused", message: "the code is used" });
  }
  if (asked.token !== "t-1" && asked.token !== "t-2") return answer(401, { error: "token_refused", message: "the credential is refused" });
  if (asked.target === "/v1/installation") return answer(200, INSTALLATION);
  if (asked.target === "/v1/projects") return answer(200, TREE);
  return answer(404, { error: "not_found", message: `no answer to ${asked.target}` });
}

/** A page started in a window at `address` that keeps the credential `stored`. */
async function started(address: string, stored: string | null = "t-1", set: (window: Window) => void = () => {}) {
  const window = new Window(address);
  if (stored !== null) window.localStorage.setItem(KEY, stored);
  set(window);
  const clock = new HandClock();
  const page: Page = boot(window as unknown as globalThis.Window, clock);
  await settle();
  return { window, clock, page };
}

/** The shell of an open page. */
function shellOf(page: Page) {
  const booted = page.booted.value;
  assert.ok(booted.state === "open", `the door is open, not ${booted.state}`);
  return booted.shell;
}

test("a page that starts hidden holds no stream until it is shown, and then loads everything", async () => {
  const { window, page } = await started("/ui/cockpit", "t-1", (window) => {
    window.document.hidden = true;
  });
  const shell = shellOf(page);
  const marks: boolean[] = [];
  shell.live.subscribe((mark) => marks.push(mark.all));
  shell.live.start("c.1", null);
  await settle();
  assert.equal(shell.live.state.value, "paused");
  assert.ok(!window.asked.some((asked) => asked.target.startsWith("/v1/events/live")), "a tab opened in the background takes no place of the daemon");
  window.document.hidden = false;
  window.fire("visibilitychange");
  assert.equal(shell.live.state.value, "idle");
  assert.deepEqual(marks, [true], "the page shown loads every view");
  shell.live.start("c.2", null);
  await settle();
  assert.deepEqual(
    window.asked.filter((asked) => asked.target.startsWith("/v1/events/live")).map((asked) => asked.target),
    ["/v1/events/live?after=c.2"],
  );
  shell.live.stop();
});

test("a code that a move within an open page brings leaves the address first, is handed in, and the page goes on with its credential", async () => {
  const { window, page } = await started("/ui/cockpit");
  shellOf(page);
  window.log.length = 0;
  // The person pastes the address that `hive open --print` printed into the tab: the fragment alone
  // changes, within the document.
  window.visit("/ui/cockpit#code=c-2");
  await settle();
  assert.deepEqual(window.log, ["push /ui/cockpit#code=c-2", "replace /ui/cockpit", "POST /v1/open", "GET /v1/installation"], "the code leaves the address before the first request");
  assert.equal(JSON.parse(window.asked.find((asked) => asked.target === "/v1/open")?.body ?? "{}").code, "c-2");
  assert.equal(window.address, "/ui/cockpit");
  assert.ok(window.entries.every((entry) => !entry.includes("code")), `no entry of the history keeps the code: ${window.entries.join(" ")}`);
  assert.equal(window.localStorage.getItem(KEY), "t-2", "the page goes on with the credential that the code gave");
  assert.equal(window.reloads, 0);
  assert.equal(page.booted.value.state, "open");
  // Back and forth: no entry holds a code, and nothing is handed in again.
  window.log.length = 0;
  window.go(-1);
  window.go(1);
  await settle();
  assert.deepEqual(window.log, []);
  shellOf(page).live.stop();
});

test("a code that a move brings to a page whose door is closed opens it by a load with the new credential", async () => {
  const { window, page } = await started("/ui/cockpit", null);
  assert.deepEqual(page.booted.value, { state: "closed", why: "no_credential" });
  window.visit("/ui/cockpit#code=c-1");
  await settle();
  assert.equal(window.address, "/ui/cockpit");
  assert.equal(window.localStorage.getItem(KEY), "t-1");
  assert.equal(window.reloads, 1, "the page loads again, and opens with the credential that it keeps");
  // A code that is refused leaves the door closed, and says why.
  const refused = await started("/ui/cockpit", null);
  refused.window.visit("/ui/cockpit#code=c-9");
  await settle();
  assert.deepEqual(refused.page.booted.value, { state: "closed", why: "code_refused" });
  assert.equal(refused.window.address, "/ui/cockpit");
  assert.equal(refused.window.reloads, 0);
  assert.ok(refused.window.entries.every((entry) => !entry.includes("code")));
});

test("a code that is refused on a move closes an open page only where its own credential ended too", async () => {
  const { window, page } = await started("/ui/cockpit");
  window.visit("/ui/cockpit#code=c-9");
  await settle();
  assert.equal(page.booted.value.state, "open", "a used code leaves an open page as it is");
  window.reply = (asked) => (asked.target === "/v1/open" ? answerOf(asked) : answer(401, { error: "token_refused", message: "the credential is refused" }));
  window.visit("/ui/cockpit#code=c-9");
  await settle();
  assert.deepEqual(page.booted.value, { state: "closed", why: "code_refused" });
  assert.equal(window.localStorage.getItem(KEY), null);
});

/** The answer of a daemon that refuses the credential of a request. */
const REFUSED = (): Response => answer(401, { error: "token_refused", message: "the credential is refused" });

/** Another tab of the origin opens with a new code: the storage holds its credential, and the
 * window tells this tab. */
function anotherTab(window: Window): void {
  const oldValue = window.localStorage.getItem(KEY);
  window.localStorage.setItem(KEY, "t-2");
  window.fire("storage", { key: KEY, oldValue, newValue: "t-2" });
}

/** A page open with `t-1` whose ask of the tree waits for the test: the first ask at the start does
 * not reach the daemon, and the one after `RETRY_MS` is held until the test answers it. */
async function holding() {
  let held: (answer: Response) => void = () => {};
  let asks = 0;
  const opened = await started("/ui/cockpit", "t-1", (window) => {
    window.reply = (asked) => {
      if (asked.target !== "/v1/projects") return answerOf(asked);
      asks += 1;
      if (asks === 1) throw new TypeError("the connection was reset");
      return new Promise<Response>((done) => (held = done));
    };
  });
  shellOf(opened.page);
  opened.clock.move(RETRY_MS);
  await settle();
  assert.equal(asks, 2, "the tree is asked again, and the answer waits");
  return { ...opened, late: (reply: Response) => held(reply) };
}

test("a tab whose credential ended opens again with the one that another tab kept, whatever the order of the events", async () => {
  // The door closes first, the other tab keeps its credential, and an answer to a request of the
  // old credential comes after both: the flow of the two tabs, where the answer was late.
  {
    const { window, page, late } = await holding();
    const shell = shellOf(page);
    window.reply = (asked) => (asked.token === "t-1" ? REFUSED() : answerOf(asked));
    await assert.rejects(shell.api.get("installation.get"));
    shell.live.stop(true);
    await settle();
    assert.deepEqual(page.booted.value, { state: "closed", why: "ended" });
    assert.equal(window.localStorage.getItem(KEY), null, "the refused credential is forgotten");
    anotherTab(window);
    assert.equal(window.reloads, 1, "the closed page loads again with the credential of the other tab");
    late(REFUSED());
    await settle();
    assert.equal(window.localStorage.getItem(KEY), "t-2", "a late refusal of the old credential does not forget the new one");
    assert.equal(window.reloads, 2, "the late refusal closes the page again, and it loads again with the credential that it holds");
    const reloaded = await started("/ui/cockpit", window.localStorage.getItem(KEY));
    assert.equal(reloaded.page.booted.value.state, "open", "the page loaded again opens");
    shellOf(reloaded.page).live.stop();
  }
  // The other tab keeps its credential while this page is open, and the refusal of the old one comes
  // after: the page loads again with the new one.
  {
    const { window, page, late } = await holding();
    anotherTab(window);
    assert.equal(page.booted.value.state, "open");
    assert.equal(window.reloads, 0, "an open page goes on with the credential that another tab kept");
    late(REFUSED());
    await settle();
    assert.equal(window.localStorage.getItem(KEY), "t-2");
    assert.equal(window.reloads, 1, "the page loads again with the credential that it holds");
  }
  // The other tab keeps its credential while this page goes through the door with the old one,
  // which the daemon refuses.
  {
    let held: (answer: Response) => void = () => {};
    const { window, page } = await started("/ui/cockpit", "t-1", (window) => {
      window.reply = (asked) => (asked.target === "/v1/installation" ? new Promise<Response>((done) => (held = done)) : answerOf(asked));
    });
    assert.equal(page.booted.value.state, "opening");
    anotherTab(window);
    assert.equal(window.reloads, 0);
    held(REFUSED());
    await settle();
    assert.deepEqual(page.booted.value, { state: "closed", why: "ended" });
    assert.equal(window.localStorage.getItem(KEY), "t-2");
    assert.equal(window.reloads, 1, "the closed page loads again with the credential that another tab kept");
  }
});

test("once a tab is told that another tab found a credential refused, it never sends it: the page drops it and its door closes, and a page that holds another keeps it", async () => {
  // Another tab is refused `t-1`, the credential of this page too, and empties the storage of it,
  // while a load of the tree runs and another waits for it.
  {
    const { window, clock, page } = await started("/ui/cockpit", "t-1", (window) => {
      window.document.hidden = true;
    });
    const shell = shellOf(page);
    let held: (answer: Response) => void = () => {};
    window.reply = (asked) => (asked.target === "/v1/projects" ? new Promise<Response>((done) => (held = done)) : answerOf(asked));
    const trees = (): number => window.asked.filter((asked) => asked.target === "/v1/projects").length;
    // The page is shown: every view is stale, and the tree loads.
    shell.live.start("c.1", null);
    window.document.hidden = false;
    window.fire("visibilitychange");
    clock.move(0);
    await settle();
    assert.equal(trees(), 2, "the tree loads again");
    // A second mark while that load runs: the next load waits for it.
    window.document.hidden = true;
    window.fire("visibilitychange");
    shell.live.start("c.2", null);
    window.document.hidden = false;
    window.fire("visibilitychange");
    const before = window.asked.length;
    window.localStorage.removeItem(KEY);
    window.fire("storage", { key: KEY, oldValue: "t-1", newValue: null });
    assert.deepEqual(page.booted.value, { state: "closed", why: "ended" }, "the door closes as a refusal closes it");
    assert.equal(window.reloads, 0, "the page holds no credential to load again with");
    // The load that ran is answered: the load that waited does not start.
    held(answer(200, TREE));
    await settle();
    clock.move(10 * RELOAD_GAP_MS);
    await settle();
    assert.equal(trees(), 2, "a closed page asks for no tree");
    await assert.rejects(shell.api.get("installation.get"));
    assert.ok(window.asked.slice(before).every((asked) => asked.token !== "t-1"), "no request sends the refused credential");
    assert.deepEqual(page.booted.value, { state: "closed", why: "ended" });
    assert.equal(window.reloads, 0);
  }
  // This page holds `t-2`. Another tab kept `t-1`, and a third tab, refused it, emptied the
  // storage before this page was told of either change.
  {
    const { window, page } = await started("/ui/cockpit", "t-2");
    const shell = shellOf(page);
    window.localStorage.setItem(KEY, "t-1");
    window.localStorage.removeItem(KEY);
    window.fire("storage", { key: KEY, oldValue: "t-2", newValue: "t-1" });
    window.fire("storage", { key: KEY, oldValue: "t-1", newValue: null });
    assert.equal(page.booted.value.state, "open", "a page that holds another credential keeps it");
    assert.equal(window.reloads, 0);
    await shell.api.get("installation.get");
    assert.equal(window.asked.at(-1)?.token, "t-2", "it asks with the credential that it holds");
    shell.live.stop();
  }
});

test("a page that another tab closed while a code went through its door loads again with the credential that the code gave", async () => {
  // The page opens with the code `c-2` while the storage holds `t-1`. Another tab is refused `t-1`
  // and empties the storage of it before the code gives `t-2`.
  let held: (answer: Response) => void = () => {};
  const { window, page } = await started("/ui/cockpit#code=c-2", "t-1", (window) => {
    window.reply = (asked) => (asked.target === "/v1/open" ? new Promise<Response>((done) => (held = done)) : answerOf(asked));
  });
  assert.equal(page.booted.value.state, "opening");
  window.localStorage.removeItem(KEY);
  window.fire("storage", { key: KEY, oldValue: "t-1", newValue: null });
  assert.deepEqual(page.booted.value, { state: "closed", why: "ended" });
  assert.equal(window.reloads, 0, "the page holds no credential yet");
  held(answer(200, { token: "t-2" }));
  await settle();
  assert.equal(window.localStorage.getItem(KEY), "t-2");
  assert.equal(window.reloads, 1, "the page loads again with the credential that the code gave");
  assert.ok(!window.asked.some((asked) => asked.target === "/v1/projects"), "the closed page asks for no tree");
});

test("a page whose door closed asks nothing more: a load of the tree that waited does not start", async () => {
  const { window, clock, page } = await started("/ui/cockpit", "t-1", (window) => {
    window.document.hidden = true;
  });
  const shell = shellOf(page);
  let held: (answer: Response) => void = () => {};
  window.reply = (asked) => (asked.target === "/v1/projects" ? new Promise<Response>((done) => (held = done)) : answerOf(asked));
  const trees = (): number => window.asked.filter((asked) => asked.target === "/v1/projects").length;
  // The page is shown: every view is stale, and the tree loads.
  shell.live.start("c.1", null);
  window.document.hidden = false;
  window.fire("visibilitychange");
  clock.move(0);
  await settle();
  assert.equal(trees(), 2, "the tree loads again");
  // A second mark while that load runs: the next load waits for it.
  window.document.hidden = true;
  window.fire("visibilitychange");
  shell.live.start("c.2", null);
  window.document.hidden = false;
  window.fire("visibilitychange");
  // The load that runs is refused: the door closes, and the load that waited does not start.
  held(REFUSED());
  await settle();
  assert.deepEqual(page.booted.value, { state: "closed", why: "ended" });
  clock.move(10 * RELOAD_GAP_MS);
  await settle();
  assert.equal(trees(), 2, "a closed page asks for no tree");
  assert.equal(window.reloads, 0);
});

test("the choice of the address waits for a tree of projects: nothing is said and nothing is taken out until one came", async () => {
  let fail = true;
  const { window, clock, page } = await started("/ui/cockpit?project=p-shop,p-gone", "t-1", (window) => {
    window.reply = (asked) => {
      if (asked.target === "/v1/projects" && fail) throw new TypeError("the connection was reset");
      return answerOf(asked);
    };
  });
  const shell = shellOf(page);
  assert.equal(window.address, "/ui/cockpit?project=p-shop,p-gone", "the address stays as it is");
  assert.equal(page.notice.value, "", "nothing is said of a project before a tree came");
  assert.equal(shell.chosen.value, null, "every project is shown meanwhile");
  const asked = (): number => window.asked.filter((one) => one.target === "/v1/projects").length;
  assert.equal(asked(), 1);
  clock.move(RETRY_MS - 1);
  await settle();
  assert.equal(asked(), 1);
  clock.move(1);
  await settle();
  assert.equal(asked(), 2, "the tree is asked again");
  assert.equal(window.address, "/ui/cockpit?project=p-shop,p-gone");
  fail = false;
  clock.move(RETRY_MS);
  await settle();
  assert.equal(asked(), 3);
  assert.deepEqual(shell.chosen.value, ["p-shop"]);
  assert.equal(window.address, "/ui/cockpit?project=p-shop", "the id that the tree does not hold leaves the address once a tree came");
  assert.equal(page.notice.value, "The address named a project that this installation does not hold, left out of the choice: p-gone");
  clock.move(10 * RETRY_MS);
  await settle();
  assert.equal(asked(), 3, "a tree that came is not asked again but on a mark of the stream");
  shell.live.stop();
});

test("an opening by a code restores the last choice on the first tree that comes, and keeps it while none came", async () => {
  let fail = true;
  const { window, clock, page } = await started("/ui/cockpit#code=c-1", null, (window) => {
    window.localStorage.setItem(CHOSEN_KEY, JSON.stringify(["p-media"]));
    window.reply = (asked) => {
      if (asked.target === "/v1/projects" && fail) throw new TypeError("the connection was reset");
      return answerOf(asked);
    };
  });
  const shell = shellOf(page);
  assert.equal(shell.chosen.value, null);
  assert.equal(window.address, "/ui/cockpit");
  assert.equal(window.localStorage.getItem(CHOSEN_KEY), JSON.stringify(["p-media"]), "the last choice is kept while no tree came");
  fail = false;
  clock.move(RETRY_MS);
  await settle();
  assert.deepEqual(shell.chosen.value, ["p-media"]);
  assert.equal(window.address, "/ui/cockpit?project=p-media");
  assert.equal(page.notice.value, "Opened with the projects that this page chose last, projects: media");
  shell.live.stop();
});

test("an opening by a code keeps where within the tab the address is, through the choice that the tree settles and the restore of the last one", async () => {
  const { window, page } = await started("/ui/graph/r%201/a1?project=p-shop,p-gone#code=c-1", null);
  const shell = shellOf(page);
  assert.equal(window.address, "/ui/graph/r%201/a1?project=p-shop", "the code and the project that the tree does not hold leave, and the path stays");
  assert.deepEqual(shell.within.value, ["r 1", "a1"]);
  assert.ok(window.entries.every((entry) => !entry.includes("code")), `no entry of the history keeps the code: ${window.entries.join(" ")}`);
  shell.live.stop();
  const restored = await started("/ui/graph/r1#code=c-1", null, (window) => window.localStorage.setItem(CHOSEN_KEY, JSON.stringify(["p-media"])));
  assert.equal(restored.window.address, "/ui/graph/r1?project=p-media");
  assert.deepEqual(shellOf(restored.page).within.value, ["r1"]);
  shellOf(restored.page).live.stop();
});

test("the shell goes within the tab as an entry of the history or in its place, keeps it through a change of projects and a code, and Back and a reload find it again", async () => {
  const { window, page } = await started("/ui/graph/r1?project=p-shop");
  const shell = shellOf(page);
  const seen: (readonly string[])[] = [];
  const stop = watch(shell.within, (now) => void seen.push(now), { flush: "sync" });
  assert.deepEqual(shell.within.value, ["r1"]);
  shell.goWithin(["r1", "a 1"]);
  shell.goWithin(["r1", "a2"], true);
  assert.deepEqual(window.entries, ["/ui/graph/r1?project=p-shop", "/ui/graph/r1/a2?project=p-shop"]);
  // A change of projects, as the filter makes it, and a code that a move brings keep where within
  // the tab, as the same value: a watch of it does not run.
  const kept = shell.within.value;
  page.router.go(toProjects(page.router.address.value, ["p-media"]));
  await settle();
  window.visit("/ui/graph/r1/a2?project=p-media#code=c-2");
  await settle();
  assert.equal(window.address, "/ui/graph/r1/a2?project=p-media");
  assert.equal(shell.within.value, kept);
  window.go(-2);
  await settle();
  assert.equal(window.address, "/ui/graph/r1/a2?project=p-shop");
  assert.equal(shell.within.value, kept, "Back to the choice before keeps where within the tab");
  window.go(-1);
  await settle();
  assert.deepEqual(shell.within.value, ["r1"]);
  assert.deepEqual(seen, [["r1", "a 1"], ["r1", "a2"], ["r1"]]);
  stop();
  window.go(3);
  const reloaded = await started(window.address);
  assert.equal(reloaded.window.address, "/ui/graph/r1/a2?project=p-media");
  assert.deepEqual(shellOf(reloaded.page).within.value, ["r1", "a2"], "a reload opens where within the tab the address was");
  shell.live.stop();
  shellOf(reloaded.page).live.stop();
});

test("a move within the tab, and Back and Forward within it, with projects chosen, leave the choice the same value: a watch of it does not run", async () => {
  const { window, page } = await started("/ui/graph/r1?project=p-shop");
  const shell = shellOf(page);
  const kept = shell.chosen.value;
  assert.deepEqual(kept, ["p-shop"]);
  const seen: unknown[] = [];
  const stop = watch(shell.chosen, (now) => void seen.push(now), { flush: "sync" });
  shell.goWithin(["r1", "a1"]);
  await settle();
  shell.goWithin(["r1", "a2"], true);
  await settle();
  window.go(-1);
  await settle();
  assert.equal(window.address, "/ui/graph/r1?project=p-shop");
  window.go(1);
  await settle();
  assert.equal(window.address, "/ui/graph/r1/a2?project=p-shop");
  assert.equal(shell.chosen.value, kept, "the choice is the same value");
  assert.deepEqual(seen, [], "no watch of the choice runs");
  // A change of projects is one: the watch runs.
  page.router.go(toProjects(page.router.address.value, ["p-media"]));
  await settle();
  assert.deepEqual(seen, [["p-media"]]);
  stop();
  shell.live.stop();
});

test("a tree of projects loaded again with the same ids leaves the choice the same value, and one that drops a chosen project changes it once", async () => {
  let tree = TREE;
  const { window, clock, page } = await started("/ui/graph/r1?project=p-shop", "t-1", (window) => {
    window.document.hidden = true;
    window.reply = (asked) => (asked.target === "/v1/projects" ? answer(200, tree) : answerOf(asked));
  });
  const shell = shellOf(page);
  const kept = shell.chosen.value;
  assert.deepEqual(kept, ["p-shop"]);
  const seen: unknown[] = [];
  const stop = watch(shell.chosen, (now) => void seen.push(now), { flush: "sync" });
  const written: string[] = [];
  const setItem = window.localStorage.setItem;
  window.localStorage.setItem = (key, value) => {
    written.push(`${key}=${value}`);
    setItem(key, value);
  };
  const asked = (): number => window.asked.filter((one) => one.target === "/v1/projects").length;
  // The page is shown after a pause: every view is stale, and the shell loads the tree again, as it
  // does on every mark of the lists.
  const shown = async (): Promise<void> => {
    window.document.hidden = false;
    window.fire("visibilitychange");
    clock.move(RELOAD_GAP_MS);
    await settle();
  };
  shell.live.start("c.1", ["p-shop"]);
  await shown();
  assert.equal(asked(), 2, "the tree is loaded again");
  assert.equal(shell.chosen.value, kept, "the choice is the same value");
  assert.deepEqual(seen, [], "no watch of the choice runs");
  assert.deepEqual(written, [], "nothing is written to the storage");
  // A tree that no longer holds the chosen project is a change of the choice: the watch runs once.
  tree = { ...TREE, items: TREE.items.filter((item) => item.project.id !== "p-shop") };
  window.document.hidden = true;
  window.fire("visibilitychange");
  shell.live.start("c.2", ["p-shop"]);
  await shown();
  assert.equal(asked(), 3);
  assert.deepEqual(seen, [null]);
  assert.equal(window.address, "/ui/graph/r1", "the project leaves the address, and where within the tab stays");
  assert.equal(page.notice.value, "The address named a project that this installation does not hold, left out of the choice: p-shop");
  stop();
  shell.live.stop();
});
