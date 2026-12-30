// The launch of a session from the Cockpit: what the form asks for, what the page sends for it, once, and where the
// launch stands until the daemon knows its session. The daemon is a fake that the test answers.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { EventPage, ProjectView } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { isWhole, workspaceOf } from "../../src/tabs/cockpit/actions/launch/folder.ts";
import { loweredIn, loweredOf, notTold } from "../../src/tabs/cockpit/actions/launch/became.ts";
import { type Draft, launchable, launchWaits, Launching, type Named, onlyOne, saidOfLaunch, UNFILED } from "../../src/tabs/cockpit/actions/launch/launching.ts";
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
  const daemon = { event: { state: "read", event: { session: "s9" } } as object | Error, known: false, decided: [] as object[] | Error };
  const asked: unknown[] = [];
  const api = {
    command: async (press: Press, id: string, values: object, body: object) => {
      press.use();
      sent.push([id, values, body]);
      return answer();
    },
    get: async (id: string, ask: object) => {
      if (id === "events.get") {
        if (daemon.event instanceof Error) throw daemon.event;
        return { item: daemon.event };
      }
      if (id === "events.list") {
        asked.push(ask);
        if (daemon.decided instanceof Error) throw daemon.decided;
        return { items: daemon.decided, next: null };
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
  const line = (): string | null => loweredIn({ api, clock } as never).lines.value.get("s9") ?? null;
  return { launching, sent, daemon, asked, line, moved, says: () => (launching.stand.value === null ? null : saidOfLaunch(launching.stand.value)) };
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
  assert.match(launchWaits(wrote({}), [], null, NONE)!, /^Hive knows no project yet, .*projects\/<name>\/project\.toml in the home of Hive .*\[\[workspace\]\].*hive check/);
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

/** The decision of the router on a session that was asked for as `deep`. */
const decided = (from: string | null, more: object = {}, level = "advise"): object => ({
  state: "read",
  event: { kind: "placement.decided", data: { level, placement: { tier: "standard", model: "middle", effort: "medium", reason: { downgraded_from: from }, ...more } } },
});

/** The sentence of the command line that holds these words, from its source, with the values in the place of the names. */
function ofTheCommand(words: string, values: string[]): string {
  const source = readFileSync(new URL("../../../crates/hive-tui/src/actions/start/became.rs", import.meta.url), "utf8");
  const sentence = [...source.matchAll(/^\s*"((?:A budget|It is not known whether a budget)[^"\n]*)"/gm)].map((found) => found[1]!).filter((one) => one.includes(words));
  assert.equal(sentence.length, 1, words);
  return sentence[0]!.replace("{not}", "").replace(/\{[a-z]*\}/g, () => values.shift()!);
}

test("a tier that a budget lowered is said in the words of the command line, and nothing else is", () => {
  const says = (...items: object[]): string | null => loweredOf("s9", { items } as unknown as EventPage);
  const line = (runs: string): string => ofTheCommand("lowered it from", ["deep", "standard", runs, "s9"]);
  assert.equal(says(decided("deep")), line("the model middle at the effort medium"));
  assert.equal(says(decided("deep", { effort: null })), line("the model middle"));
  assert.equal(says(decided("deep", { model: "mid%1B%5B2Jdle", effort: "1%" })), line("the model mid\\u{1b}[2Jdle at the effort 1%"), "a sign that hides stands as its escape");
  assert.equal(says(), null);
  assert.equal(says(decided(null), decided("deep")), null, "a later decision is of a worker of the session");
  assert.equal(says(decided("deep", {}, "shadow")), null, "a decision in shadow changes nothing");
  assert.equal(says({ state: "unread" }, decided("max")), line("the model middle at the effort medium").replace("deep", "max"));
  assert.equal(notTold("s9"), ofTheCommand("not known", ["s9"]));
});

test("a launch asks once what the router decided, and its line stands until the person puts it away", async () => {
  for (const [answer, says] of [
    [[decided("deep")], loweredOf("s9", { items: [decided("deep")] } as unknown as EventPage)],
    [[], null],
    [new Error("no"), notTold("s9")],
  ] as const) {
    const { launching, daemon, asked, line, moved } = page(taken);
    daemon.decided = answer as object[] | Error;
    launching.opens("p1");
    launching.writes({ brief: "Count" });
    await launching.send(press(), PROJECTS);
    await moved(0);
    assert.equal(launching.stand.value?.at, "recorded");
    assert.equal(line(), says, "it stands before the daemon knows the session");
    daemon.known = true;
    await moved(AGAIN_MS);
    assert.equal(launching.stand.value?.at, "there");
    assert.deepEqual(asked, [{ query: { session: "s9", kind: ["placement.decided"], limit: 100 } }]);
    launching.putAway();
    assert.equal(line(), says, "it outlives the launch, for the conversation");
  }
  const { launching, daemon, line, moved } = page(taken);
  daemon.decided = [decided("deep")];
  launching.opens("p1");
  launching.writes({ brief: "Count" });
  await launching.send(press(), PROJECTS);
  await moved(0);
  assert.notEqual(line(), null);
  launching.dismisses();
  assert.deepEqual([line(), launching.stand.value], [null, null], "the person puts both away");
});

test("a launch that the person puts away while its session is asked for is asked of nothing more", async () => {
  const { launching, daemon, asked, moved } = page(taken);
  const event = daemon.event;
  Object.defineProperty(daemon, "event", { get: () => (launching.putAway(), event) });
  launching.opens("p1");
  launching.writes({ brief: "Count" });
  await launching.send(press(), PROJECTS);
  await moved(AGAIN_MS);
  assert.deepEqual([asked, launching.stand.value], [[], null]);
});

test("the form begins with the only project that is chosen and can be launched in", () => {
  assert.equal(onlyOne(PROJECTS, null), null);
  assert.equal(onlyOne([SHOP], null), "p1");
  assert.equal(onlyOne(PROJECTS, ["p2"]), "p2");
  assert.equal(onlyOne(PROJECTS, ["p0"]), null, "with unfiled work alone chosen it begins with none");
  assert.equal(onlyOne(PROJECTS, ["p0", "p2"]), "p2");
});

test("the project for unfiled work is left out by the name that the daemon gives it, unless the person has one of that path", () => {
  const source = readFileSync(new URL("../../../crates/hive/src/daemon/hub.rs", import.meta.url), "utf8");
  assert.equal(/^pub const UNFILED: &str = "(.*)";$/m.exec(source)?.[1], UNFILED);
  const unfiled = (id: string, path = UNFILED): ProjectView => ({ path, project: { id, name: UNFILED, sealed: false } }) as ProjectView;
  const left = (...projects: ProjectView[]): string[] => launchable(projects).map((view) => view.project.id);
  assert.deepEqual(left(unfiled("p0"), SHOP, unfiled("p3", `shop/${UNFILED}`)), ["p1", "p3"]);
  assert.deepEqual(left(unfiled("p0"), unfiled("p4"), SHOP), ["p0", "p4", "p1"]);
  assert.deepEqual(left(unfiled("p0")), []);
});

test("a launch that is refused or has no answer keeps the brief and says why", async () => {
  const examples = readFileSync(new URL("../../../crates/hive-testkit/src/mock_api/examples/sessions.launch.json", import.meta.url), "utf8");
  const off = "The setting steer of the installation is off, so this server launches, prompts, interrupts and stops no session.";
  assert.ok(examples.includes(`"${off}"`), "the words of the API");
  for (const [answer, words] of [
    [refusal(422, off), `Not launched. ${off} You turn it on with hive steer on, in a terminal.`],
    [refusal(422, "The project is sealed."), "Not launched. The project is sealed."],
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

test("the form offers no project for unfiled work and takes the only other one, and what a budget did stands beside the launch and over the field", async () => {
  const api = {};
  const clock = new HandClock();
  const unfiled = { path: UNFILED, project: { id: "p0", name: UNFILED, sealed: false } } as ProjectView;
  // The component goes by the modules of the renderer, which are others than those of this file.
  const { launchingOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/launch/launching.ts")>("/src/tabs/cockpit/actions/launch/launching.ts");
  const { loweredIn } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/launch/became.ts")>("/src/tabs/cockpit/actions/launch/became.ts");
  const launching = launchingOf({ api, clock, live: { subscribe: () => () => undefined } } as never);
  const NEW = "/src/tabs/cockpit/actions/launch/New.vue";
  const shows = (projects: ProjectView[]): Promise<string> => drawn(renderer, NEW, {}, api, { projects: { value: projects }, chosen: { value: null } });
  launching.opens("p1");
  const form = await shows([unfiled, SHOP, EXPORT]);
  const offered = [...form.matchAll(/<option value="(p[0-9])"/g)].map((option) => option[1]);
  assert.deepEqual(offered, ["p1", "p2"], form);

  loweredIn({ api, clock } as never).lines.value = new Map([["s9", "A budget <b>lowered</b> it."]]);
  launching.stand.value = { at: "recorded", session: "s9" };
  const LINE = "A budget &lt;b&gt;lowered&lt;/b&gt; it.";
  assert.ok((await shows([SHOP])).includes(`now starts the session. ${LINE}</p>`), "in the form, while it is open");
  launching.closes();
  assert.ok((await shows([SHOP])).includes(`${LINE}</span>`), "and else at the foot of the runs");
  const TALK = "/src/tabs/cockpit/actions/talk/Launched.vue";
  const talk = (session: string, agent: string | null = null): Promise<string> => drawn(renderer, TALK, { whose: { session, agent }, known: null, behind: false, talk: {} }, api);
  assert.ok((await talk("s9")).includes(LINE));
  assert.ok(!(await talk("s8")).includes("budget") && !(await talk("s9", "a1")).includes("budget"), "in the conversation of the session alone");
});
