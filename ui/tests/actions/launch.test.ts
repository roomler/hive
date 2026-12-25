// The launch of a session from the Cockpit: what the form asks for, what the page sends for it, once, and where the
// launch stands until the daemon knows its session. The daemon is a fake that the test answers.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { ProjectView } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { isWhole, workspaceOf } from "../../src/tabs/cockpit/actions/launch/folder.ts";
import { type Draft, launchWaits, Launching, type Named, saidOfLaunch } from "../../src/tabs/cockpit/actions/launch/launching.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { drawn } from "./within.ts";

const SHOP = { path: "shop", project: { id: "p1", name: "shop", sealed: false } } as ProjectView;
const EXPORT = { path: "shop/export", project: { id: "p2", name: "export", parent: "p1", sealed: false } } as ProjectView;
const PROJECTS = [SHOP, EXPORT];
/** A node and the workspace of `/srv/shop` on it, as the tests of `hive-core` hold them (`id/derive.rs`). */
const NODE = "019af463-8f9b-7005-8203-040506070809";
const WORKSPACE = "e78f3c1a-e12b-8084-bbd6-d3a0a4ec3955";
const NONE: Named = { at: "none" };
const wrote = (change: Partial<Draft>): Draft => ({ project: "p2", folder: "", tier: null, brief: "x", ...change });

/** A page over a daemon that answers the launch, the event of it and the session as the test says. */
function page(answer: () => Promise<object>) {
  const clock = new HandClock();
  const sent: unknown[] = [];
  const daemon = { event: { state: "read", event: { session: "s9" } } as object | Error, known: false };
  const api = {
    command: async (press: Press, id: string, values: object, body: object) => {
      press.use();
      sent.push([id, values, body]);
      return answer();
    },
    get: async (id: string) => {
      if (id === "events.get") {
        if (daemon.event instanceof Error) throw daemon.event;
        return { item: daemon.event };
      }
      assert.equal(id, "sessions.get");
      if (!daemon.known) throw new Refused(404, { error: "not_found", message: "No session.", parameter: null, cursor: null }, false);
      return { item: { session: { id: "s9" }, state: "running" } };
    },
  };
  const launching = new Launching({ api, clock, live: { subscribe: () => () => undefined } } as never, () => NODE);
  const moved = async (ms: number): Promise<void> => {
    clock.move(ms);
    for (let turn = 0; turn < 6; turn += 1) await new Promise((done) => setImmediate(done));
  };
  return { launching, sent, daemon, moved, says: () => (launching.stand.value === null ? null : saidOfLaunch(launching.stand.value)) };
}
const press = (): Press => new Press("a control of a test");
const taken = async (): Promise<object> => ({ command: "c1", event: "e1", cursor: "m1.ab.9" });
const refusal = (status: number, message: string) => async (): Promise<object> => {
  throw new Refused(status, { error: "command_refused", message, parameter: null, cursor: null }, false);
};

test("a launch waits for a project that Hive knows and for a brief that fits", () => {
  const waits = (project: string | null, brief: string): string | null => launchWaits(wrote({ project, brief }), PROJECTS, null, NONE);
  assert.equal(waits(null, "x"), "Choose the project in whose folder the session runs.");
  assert.equal(waits("p7", "x"), "Choose the project in whose folder the session runs.");
  assert.equal(waits("p2", " \n"), "Write what the session is to do.");
  assert.match(waits("p2", "x".repeat(15 * 1024))!, /^The brief is longer than 15 KiB/);
  assert.equal(waits("p2", "x"), null);
  assert.match(launchWaits(wrote({}), [], null, NONE)!, /^Hive knows no project/);
});

test("a launch goes out once with its project and its brief, and leads to its session as soon as the daemon knows it", async () => {
  const { launching, sent, daemon, moved, says } = page(taken);
  launching.opens("p2");
  launching.writes({ brief: "Count the invoices.\nSay which one is late." });
  const both = [launching.send(press(), PROJECTS), launching.send(press(), PROJECTS)];
  assert.equal(says(), "Sending the launch.");
  await Promise.all(both);
  assert.deepEqual(sent, [["sessions.launch", {}, { project: "p2", brief: "Count the invoices.\nSay which one is late." }]]);
  assert.equal(says(), "The launch is recorded, and the daemon now starts the session.");
  assert.deepEqual(launching.draft.value, wrote({ brief: "" }), "the project stands for the next one");
  await moved(0);
  assert.deepEqual(launching.stand.value, { at: "recorded", session: "s9" }, "the event names a session that the daemon does not know yet");
  daemon.known = true;
  await moved(AGAIN_MS);
  assert.deepEqual(launching.stand.value, { at: "there", session: "s9" });
});

test("a launch that is refused or has no answer keeps the brief and says why", async () => {
  const off = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";
  for (const [answer, words] of [
    [refusal(422, off), `Not launched. ${off}`],
    [refusal(500, "It broke."), "It is not known whether the session was launched. It broke. Look at the list of sessions before you launch it again."],
    [async () => { throw new Unreached("no"); }, "It is not known whether the session was launched. The daemon did not answer. Look at the list of sessions before you launch it again."],
  ] as [() => Promise<object>, string][]) {
    const { launching, says } = page(answer);
    launching.opens("p1");
    launching.writes({ brief: "Count" });
    await launching.send(press(), PROJECTS);
    assert.equal(says(), words);
    assert.equal(launching.draft.value.brief, "Count");
    launching.closes();
    launching.opens("p2");
    assert.deepEqual([launching.draft.value.project, says()], ["p1", words], "the choice and the reason stand for the person who comes back");
  }
});

test("a launch with no answer in time is not known, and one whose session does not come says so", async () => {
  const silent = page(() => new Promise(() => undefined));
  silent.launching.opens("p1");
  silent.launching.writes({ brief: "Count" });
  const by = press();
  void silent.launching.send(by, PROJECTS);
  await silent.moved(SEND_MS);
  assert.equal(silent.launching.stand.value?.at, "unknown");
  assert.ok(by.givenUp, "the client sends it no second time");

  const { launching, daemon, moved, says } = page(taken);
  daemon.event = new Error("no");
  launching.opens("p1");
  launching.writes({ brief: "Count" });
  await launching.send(press(), PROJECTS);
  for (let minute = 0; minute <= FOLLOW_MINUTES; minute += 1) await moved(60_000);
  assert.match(says()!, /^The launch was recorded, and Hive knows no session of it after/);
  launching.putAway();
  assert.equal(says(), null);
});

test("a folder goes as the id of its workspace, which the page makes as the daemon does, and a tier goes as it is", async () => {
  assert.equal(await workspaceOf(NODE, "/srv/shop"), WORKSPACE);
  assert.notEqual(await workspaceOf(NODE, "/srv/shop/"), WORKSPACE, "each spelling has its own");
  assert.deepEqual(["/srv", "C:\\work", "d:/work", "\\\\shelf.example\\work", "work", "C:work", "~/work", "", "/a\0"].map(isWhole), [true, true, true, true, false, false, false, false, false]);

  const { launching, sent, moved } = page(taken);
  launching.opens("p1");
  launching.writes({ brief: "Count", folder: "shop", tier: "fast" });
  const waits = (): string | null => launchWaits(launching.draft.value, PROJECTS, launching.stand.value, launching.named.value);
  assert.match(waits()!, /^The folder is not a whole path/);
  await launching.send(press(), PROJECTS);
  // The id of a path that was written over is not that of the one that stands.
  launching.writes({ folder: "/srv/other" });
  launching.writes({ folder: " /srv/shop " });
  assert.equal(waits(), "Reading the folder.");
  await launching.send(press(), PROJECTS);
  assert.deepEqual(sent, [], "neither a folder that is none nor one without its id goes out");
  while (waits() !== null) await moved(0);
  await launching.send(press(), PROJECTS);
  assert.deepEqual(sent, [["sessions.launch", {}, { project: "p1", brief: "Count", workspace: WORKSPACE, tier: "fast" }]]);
  assert.deepEqual(launching.draft.value, { project: "p1", folder: " /srv/shop ", tier: null, brief: "" }, "the tier is chosen anew");
  launching.writes({ folder: "" });
  assert.deepEqual(launching.named.value, NONE);
});

test("the id of a path that was written over comes late and names nothing", async () => {
  const digest = crypto.subtle.digest.bind(crypto.subtle);
  let late = (): void => undefined;
  const held = new Promise<void>((done) => (late = done));
  let first = true;
  const slow = async (name: string, bytes: Uint8Array<ArrayBuffer>): Promise<ArrayBuffer> => {
    if (first) {
      first = false;
      await held;
    }
    return digest(name, bytes);
  };
  Object.defineProperty(crypto.subtle, "digest", { configurable: true, value: slow });
  try {
    const { launching, moved } = page(taken);
    launching.writes({ folder: "/srv/other" });
    launching.writes({ folder: "/srv/shop" });
    while (launching.named.value.at === "making") await moved(0);
    late();
    for (let turn = 0; turn < 10; turn += 1) await moved(0);
    assert.deepEqual(launching.named.value, { at: "named", workspace: WORKSPACE });
  } finally {
    Reflect.deleteProperty(crypto.subtle, "digest");
  }
});

test("a browser that makes no digest names no folder, and launches without one", async () => {
  Object.defineProperty(crypto.subtle, "digest", { configurable: true, value: async () => { throw new Error("no"); } });
  try {
    const { launching, moved } = page(taken);
    launching.opens("p1");
    launching.writes({ brief: "Count", folder: "/srv/shop" });
    await moved(0);
    const waits = (): string | null => launchWaits(launching.draft.value, PROJECTS, null, launching.named.value);
    assert.match(waits()!, /Leave the folder empty\.$/);
    launching.writes({ folder: "" });
    assert.equal(waits(), null);
  } finally {
    Reflect.deleteProperty(crypto.subtle, "digest");
  }
});

let renderer: Renderer;
before(async () => void (renderer = await Renderer.start()));
after(() => renderer.close());

test("the form names each project by its path as text, and holds the brief while a launch is on its way", async () => {
  const FORM = "/src/tabs/cockpit/actions/launch/Form.vue";
  const given = { draft: wrote({ brief: "</textarea><b>x", folder: '/"><b>y' }), named: NONE, stand: null, projects: [SHOP, { ...EXPORT, path: "shop/<i>export" }] };
  const html = await drawn(renderer, FORM, given);
  assert.ok(html.includes(">shop</option>") && html.includes("shop/&lt;i&gt;export</option>") && html.includes("&lt;/textarea&gt;&lt;b&gt;x") && !html.includes("<b>y") && html.includes('value="/&quot;'), html);
  assert.deepEqual([...html.matchAll(/<option value="([a-z]*)"[^>]*>([^<]*)</g)].map((option) => option[2]).slice(-6), ["As the rules of the project say", "deep", "standard", "fast", "bulk", "max"]);
  assert.match(html, /<button type="button">Launch<\/button>/);
  const goes = await drawn(renderer, FORM, { ...given, stand: { at: "sending" } });
  assert.match(goes, /<select[^>]* disabled/);
  assert.match(goes, /<textarea[^>]* readonly/);
  assert.match(goes, /aria-disabled="true">Launch<\/button>/);
});
