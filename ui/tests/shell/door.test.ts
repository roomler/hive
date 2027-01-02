// The door of the page, against a client whose answers the test writes.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { Api, type Send } from "../../src/api/client.ts";
import { CHOSEN_KEY, Credential, KEY, type Store } from "../../src/shell/door/credential.ts";
import { type Closed, codeOf, enter } from "../../src/shell/door/open.ts";
import { Renderer } from "../kit/render.ts";

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(() => renderer.close());

class MapStore implements Store {
  readonly map = new Map<string, string>();
  getItem(key: string): string | null {
    return this.map.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.map.set(key, value);
  }
  removeItem(key: string): void {
    this.map.delete(key);
  }
}

function answer(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

const INSTALLATION = { zone: "UTC", serves: [] };

/** The door of a page whose storage holds `stored`, opened with `hash`, against `reply`: what it
 * decided, every request and the clearing of the address in their order, and the storage. */
async function opened(stored: string | null, hash: string, reply: (target: string, token: string | null) => Response) {
  const order: string[] = [];
  const store = new MapStore();
  if (stored !== null) store.setItem(KEY, stored);
  const credential = new Credential(store);
  const send: Send = async (target, init) => {
    order.push(target);
    const header = new Headers(init.headers).get("Authorization");
    return reply(target, header === null ? null : header.replace(/^Bearer /, ""));
  };
  const door = await enter({ api: new Api(send, credential), credential, hash, clearHash: () => order.push("clear") });
  return { door, order, stored: store.getItem(KEY), credential };
}

test("the code is taken out of the address before the first request", async () => {
  const { door, order, stored } = await opened(null, "#code=c1", (target) =>
    target === "/v1/open" ? answer(200, { token: "t1" }) : answer(200, INSTALLATION),
  );
  assert.equal(door.open, true);
  assert.deepEqual(order, ["clear", "/v1/open", "/v1/installation"]);
  assert.equal(stored, "t1");
});

test("a refused credential is forgotten and the door says that it ended", async () => {
  for (const error of ["token_refused", "token_missing"]) {
    const { door, order, stored, credential } = await opened("old", "", () => answer(401, { error, message: "refused" }));
    assert.deepEqual(door, { open: false, why: "ended" }, error);
    assert.deepEqual(order, ["/v1/installation"], "no address is cleared where it held no code");
    assert.equal(stored, null, error);
    assert.equal(credential.token(), null, error);
  }
});

test("a page with no code and no credential asks nothing", async () => {
  const { door, order } = await opened(null, "", () => assert.fail("no request"));
  assert.deepEqual(door, { open: false, why: "no_credential" });
  assert.deepEqual(order, []);
});

test("a code that is refused leaves the credential that the page keeps, and closes where there is none", async () => {
  const reply = (target: string, token: string | null) =>
    target === "/v1/open" ? answer(401, { error: "code_refused", message: "used" }) : token === "kept" ? answer(200, INSTALLATION) : answer(401, { error: "token_refused", message: "refused" });
  const kept = await opened("kept", "#code=c1", reply);
  assert.equal(kept.door.open, true, "a reload of a page whose code was used opens with what it keeps");
  assert.deepEqual(kept.order, ["clear", "/v1/open", "/v1/installation"]);
  assert.equal(kept.stored, "kept");
  const none = await opened(null, "#code=c1", reply);
  assert.deepEqual(none.door, { open: false, why: "code_refused" });
  assert.deepEqual(none.order, ["clear", "/v1/open"]);
  const ended = await opened("old", "#code=c1", reply);
  assert.deepEqual(ended.door, { open: false, why: "code_refused" }, "the refused code is the reason that the page names");
  assert.equal(ended.stored, null);
});

/** What the daemon says of a page that a session opened. */
const SAID = "The request for a page comes from a process of a session: <the process 41>. Run hive open in a terminal that no session started.";

test("a page that the daemon lays to a session says what the daemon said, and no code that was used", async () => {
  const reply = (target: string, token: string | null) =>
    target === "/v1/open" ? answer(403, { error: "origin_refused", message: SAID }) : token === "kept" ? answer(200, INSTALLATION) : answer(401, { error: "token_refused", message: "refused" });
  const none = await opened(null, "#code=c1", reply);
  assert.deepEqual(none.door, { open: false, why: { said: SAID } });
  assert.deepEqual(none.order, ["clear", "/v1/open"]);
  const ended = await opened("old", "#code=c1", reply);
  assert.deepEqual(ended.door, { open: false, why: { said: SAID } }, "the refusal is the reason that the page names");
  const kept = await opened("kept", "#code=c1", reply);
  assert.equal(kept.door.open, true, "a page that keeps a credential stays open");
  // Any other refusal, and one whose body does not read, is of the code.
  for (const [status, body] of [[403, { error: "host_refused", message: SAID }], [403, "no problem"], [401, { error: "code_refused", message: SAID }]] as const) {
    const { door } = await opened(null, "#code=c1", () => answer(status, body));
    assert.deepEqual(door, { open: false, why: "code_refused" }, JSON.stringify(body));
  }
});

test("a closed page names the command that opens it again, but where the daemon lays it to a session", async () => {
  const shown = async (why: Closed) => await renderer.render("src/shell/door/Closed.vue", { why });
  const ofASession = await shown({ said: SAID });
  assert.ok(ofASession.includes(SAID.replaceAll("<", "&lt;").replaceAll(">", "&gt;")), `the sentence of the daemon as text: ${ofASession}`);
  assert.ok(!ofASession.includes("Open it again") && !ofASession.includes("older than a minute"), ofASession);
  for (const [why, says] of [["no_credential", "has not been opened with a code, or Hive was started anew since"], ["code_refused", "older than a minute"], ["ended", "Hive was started anew, as after an update, or newer pages"]] as const) {
    const page = await shown(why);
    assert.ok(page.includes(says) && page.includes("Open it again from a terminal of this machine with <code>hive open</code>."), page);
  }
});

test("a new code takes the place of a credential that the page kept", async () => {
  const { door, stored } = await opened("old", "#code=c2", (target, token) =>
    target === "/v1/open" ? answer(200, { token: "new" }) : token === "new" ? answer(200, INSTALLATION) : answer(401, { error: "token_refused", message: "refused" }),
  );
  assert.equal(door.open, true);
  assert.equal(stored, "new");
});

test("a fragment names its code as the server made it", () => {
  // The cases of `the_address_carries_the_code_in_its_fragment_alone` of `crates/hive/src/cli/open`:
  // a code, and the text of it that `hive open` writes into the fragment.
  const CODES: [string, string][] = [
    ["abc_DEF-123", "abc_DEF-123"],
    ["a+b/c=", "a%2Bb%2Fc%3D"],
    ["x&y#z%", "x%26y%23z%25"],
    ["é ~.", "%C3%A9%20~."],
  ];
  for (const [code, fragment] of CODES) assert.equal(codeOf(`#code=${fragment}`), code, fragment);
  assert.equal(codeOf(""), null);
  assert.equal(codeOf("#tab"), null, "the fragment of the skip link names no code");
  assert.equal(codeOf("#code="), null);
});

test("a credential that a request finds refused is forgotten and closes the door once", () => {
  const store = new MapStore();
  const credential = new Credential(store);
  credential.keep("t1");
  let ended = 0;
  const stop = credential.onEnded(() => (ended += 1));
  credential.refused("t0");
  assert.equal(ended, 0, "a credential that the page no longer holds ends nothing");
  credential.refused("t1");
  credential.refused("t1");
  assert.equal(ended, 1);
  assert.equal(credential.token(), null);
  assert.equal(store.getItem(KEY), null);
  stop();
  credential.keep("t2");
  credential.refused("t2");
  assert.equal(ended, 1, "a listener that stopped is not told");
});

test("a tab takes the credential that another tab kept, and keeps a newer one when an older is refused", () => {
  const store = new MapStore();
  const first = new Credential(store);
  const second = new Credential(store);
  first.keep("t1");
  assert.equal(second.token(), null);
  assert.equal(second.adopt({ key: KEY, oldValue: null, newValue: "t1" }), "taken", "the event storage brings the credential of the other tab");
  assert.equal(second.token(), "t1");
  assert.equal(second.adopt({ key: KEY, oldValue: null, newValue: "t1" }), null, "what it holds is no news");
  second.keep("t2");
  first.forget("t1");
  assert.equal(store.getItem(KEY), "t2", "a refusal of the old credential leaves the newer one in the storage");
});

test("a tab drops the credential that another tab found refused and emptied the storage of, and a tab that holds another keeps it", () => {
  const store = new MapStore();
  store.setItem(KEY, "t2");
  const other = new Credential(store);
  store.setItem(KEY, "t1");
  const first = new Credential(store);
  const second = new Credential(store);
  let ended = 0;
  second.onEnded(() => (ended += 1));
  first.refused("t1");
  assert.equal(store.getItem(KEY), null, "the tab that the daemon refused empties the storage");
  const emptied = { key: KEY, oldValue: "t1", newValue: null };
  assert.equal(second.adopt({ key: CHOSEN_KEY, oldValue: "t1", newValue: null }), null, "a change of another key ends nothing");
  assert.equal(second.adopt({ key: null, oldValue: null, newValue: null }), null, "a storage cleared names no credential");
  assert.equal(second.token(), "t1");
  assert.equal(second.adopt(emptied), "dropped", "a tab drops the credential that another tab found refused");
  assert.equal(second.token(), null);
  assert.equal(ended, 1, "its end is told as a refusal is");
  assert.equal(second.adopt(emptied), null, "a credential that the tab no longer holds ends nothing");
  assert.equal(ended, 1);
  assert.equal(other.adopt({ key: KEY, oldValue: "t2", newValue: "t1" }), null, "a change that did not empty the storage drops nothing");
  assert.equal(other.adopt(emptied), null, "a tab that holds another credential keeps it");
  assert.equal(other.token(), "t2");
});
