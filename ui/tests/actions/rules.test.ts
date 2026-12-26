// The declared standing rules in the Cockpit: what the page says of them, when it makes the command that
// confirms them, what it sends and what it says after it, and the line and the dialog drawn. The words are
// held to those of the terminal by `rules.json`, which the test of `crates/hive-tui/src/actions/rules`
// writes. The daemon is a fake that the test answers; the clicks of a person are the flows of `ends/`.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { Accepted, DeclaredRules } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { RELOAD_GAP_MS } from "../../src/shell/live/pacer.ts";
import { SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { AGAIN_MOST_MS, AGAIN_MS, READ_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { CHANGED, Confirming, CONFLICT, MOVED, NOT_LOADED, NOT_YET, TAKEN } from "../../src/tabs/cockpit/actions/rules/confirming.ts";
import { fallsOf, formOf, hashOf } from "../../src/tabs/cockpit/actions/rules/known.ts";
import { answered, inSight, type Line, shownOf, UNSENT, type Yes } from "../../src/tabs/cockpit/actions/rules/says.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { drawn } from "./within.ts";

interface Told {
  name: string;
  item: DeclaredRules;
  lines: Line[];
  why: string | null;
  /** What a yes does by the model of `hive-tui`, where it drew the answer. */
  yes: Yes | null;
}

const TOLD = JSON.parse(readFileSync(new URL("rules.json", import.meta.url), "utf8")) as Told[];
const itemOf = (name: string): DeclaredRules => structuredClone(TOLD.find((one) => one.name === name)!.item);
const FIRST = itemOf("the first time");
const CONFIRMED = itemOf("as confirmed");

/** `item` with the hash of what it holds, as a daemon gives it. */
async function hashed(item: DeclaredRules): Promise<DeclaredRules> {
  return { ...item, declared: await hashOf(formOf(item)) };
}

test("the page says of every answer what the terminal says, and confirms it where the terminal does", async () => {
  assert.ok(TOLD.length > 12);
  for (const { name, item, lines, why } of TOLD) {
    const shown = await shownOf(item);
    assert.deepEqual(shown.lines, lines, name);
    assert.equal(shown.why, why, name);
    const falls = item.falls?.length ? { falls: await hashOf(fallsOf(item.falls)) } : {};
    assert.deepEqual(shown.command, why === null ? { rules: item.declared, seen: item.confirmed?.event ?? null, ...falls } : null, name);
  }
});

test("the foot and the question say of a yes what the model says", async () => {
  /** The number in what `said` found: `One`, `3`, or none. */
  const count = (said: RegExpExecArray | null): number => (said === null ? 0 : Number(said[1]!.replace(/^one$/i, "1")));
  const drawn = TOLD.filter((one) => one.yes !== null);
  const kinds = new Set<string>();
  for (const { name, item, yes } of drawn) {
    const { foot, asked, yes: said } = await shownOf(item);
    assert.deepEqual(said, yes, name);
    const { begins, more, asks, order, opens, falls, changes } = yes!;
    const kind = begins > 0 ? "begins" : more > 0 ? "more" : opens ? "opens" : falls > 0 ? "falls" : changes ? "changes" : "nothing";
    kinds.add(kind);
    assert.equal(count(/(One|\d+) standing rules? waits? for your yes, and answers? nothing until then\./.exec(foot)), begins, foot);
    assert.equal(count(/(One|\d+) standing rules? answers? for you in more places after your yes\./.exec(foot)), more, foot);
    assert.equal(foot.endsWith("so after a yes a rule may answer more."), opens, foot);
    assert.equal(count(/(One|\d+) folders? no longer stands? in the list as you confirmed (?:it|them)\. After a yes, a rule of the project to which (?:it|one of them) then belongs may answer there\./.exec(foot)), falls, foot);
    assert.equal(count(/what you confirmed of (one|\d+) folders? ends/.exec(asked)), falls, asked);
    assert.equal(foot.endsWith("and a yes lets none of them answer more."), kind === "changes", foot);
    assert.equal(foot === "Your standing rules are as you confirmed them.", !changes, foot);
    assert.equal(count(/(one|\d+) rules? begins? to answer for you/.exec(asked)), begins, asked);
    assert.equal(count(/(one|\d+) rules? answers? for you in more places/.exec(asked)), more, asked);
    assert.equal(count(/what (one|\d+) rules? asks? you about ends or changes/.exec(asked)), asks, asked);
    assert.equal(asked.includes("the order of the rules changes"), order, asked);
    const so = opens && falls > 0 ? "So a rule may answer for you what" : opens ? "So a rule that answers already may answer for you what" : `${falls > 1 ? "In at least one of them" : "There"} a rule may then answer for you what`;
    assert.equal(asked.endsWith(`${so} was kept from it until now.`), opens || falls > 0, asked);
    assert.doesNotMatch(foot + asked, /project around|apart/);
    assert.equal(asked.endsWith("No rule answers more for you by it."), begins + more === 0 && !opens && falls === 0, asked);
  }
  assert.equal(kinds.size, 6, `${drawn.length} answers of the model hold ${[...kinds].join(" ")}`);
});

test("a folder of two projects is opened where one of its two entries goes to a project", async () => {
  const item = itemOf("a folder that goes to a project");
  const [one] = item.falls!;
  item.falls = [one!, { ...one!, to: null }];
  const { lines, yes } = await shownOf(item);
  assert.equal(yes.falls, 1);
  assert.ok(lines.some((line) => line !== null && "says" in line && line.says.startsWith("A folder that was confirmed with it, or beside it,")));
});

test("a folder stays with its project by the id of it, also where the project has another path by now", async () => {
  const item = itemOf("a folder that stays with its project");
  const [one] = item.falls!;
  assert.equal(one!.to!.project, one!.from.project);
  item.falls = [{ ...one!, to: { ...one!.to!, path: "clients/renamed" } }];
  const says = (await shownOf(item)).lines.map((line) => (line === null ? "" : "says" in line ? line.says : line.words));
  const at = says.indexOf("These folders stand in the list no more, and they stay with the project with which they were confirmed:");
  assert.deepEqual(says.slice(at + 1, at + 4), [one!.folder, "The rules of this project answer in them from then on:", "clients/renamed"]);
  assert.ok(at > 0 && !says.some((line) => line.startsWith("It GIVES") || line.startsWith("Both stand at one path")));
});

test("the form and its hash are those of the example of the contract", async () => {
  const contract = readFileSync(new URL("../../../crates/hive-api/src/contract/inbox.rs", import.meta.url), "utf8");
  const [, hash, form] = /`(sha256:[0-9a-f]{64})`:\s+\/\/\/\s+\/\/\/ `(\{"form".*\})`/.exec(contract)!;
  assert.equal(await hashOf(form!), hash);
  const { projects, rules } = JSON.parse(form!);
  assert.equal(formOf({ projects: projects.map((says: object) => ({ says })), rules: rules.map((says: object) => ({ says })) } as unknown as DeclaredRules), form);
});

test("the folders that fall and their hash are those of the example of the contract", async () => {
  const contract = readFileSync(new URL("../../../crates/hive-api/src/contract/inbox.rs", import.meta.url), "utf8");
  const [, hash, form] = /`(sha256:[0-9a-f]{64})`:\s+\/\/\/\s+\/\/\/ `(\[\{"folder".*\])`/.exec(contract)!;
  assert.equal(fallsOf(JSON.parse(form!)), form);
  assert.equal(await hashOf(form!), hash);
});

/** Every object in `value`. */
function* objects(value: unknown): Generator<Record<string, unknown>> {
  if (typeof value !== "object" || value === null) return;
  if (!Array.isArray(value)) yield value as Record<string, unknown>;
  for (const one of Object.values(value)) yield* objects(one);
}

test("nothing is confirmed where any part of the answer holds a member that the page does not know, or lacks one", async () => {
  const changed = (): DeclaredRules => ({ ...itemOf("changed"), falls: itemOf("a folder that goes to a project").falls });
  assert.equal((await shownOf(changed())).why, null);
  const count = [...objects(changed())].length;
  assert.ok(count > 25, `${count} objects`);
  for (let at = 0; at < count; at += 1) {
    const more = changed();
    [...objects(more)][at]!.since = "a later revision";
    assert.equal((await shownOf(more)).why, UNSENT.unknown, `object ${at}`);
  }
  for (const [path, later] of [
    ["does", { kind: "shrugs" }],
    ["holds_in", { kind: "at_night" }],
    ["does", { kind: "yes", classes: ["execute"], patterns: [], also: ["publishes", "vanishes"] }],
    ["does", { kind: "ask", classes: [], patterns: [], consequences: ["vanishes"] }],
    ["does", { kind: "yes", classes: ["sudo"], patterns: [], also: [] }],
  ] as const) {
    const item = itemOf("as confirmed");
    Object.assign(item.rules[0]!.says, { [path]: later });
    assert.equal((await shownOf(await hashed(item))).why, UNSENT.unknown, path);
  }
  assert.equal((await answered({ item: CONFIRMED, cursor: "", at: "" } as { item: unknown })).why, null);
  assert.equal((await answered({ item: CONFIRMED, until: "a later revision" } as { item: unknown })).why, UNSENT.unknown);
  const less = itemOf("as confirmed");
  delete less.projects[0]!.claimed_by;
  assert.equal((await shownOf(less)).why, UNSENT.unknown);
  // As a daemon of a revision before the member gives it.
  const earlier = itemOf("as confirmed");
  delete earlier.falls;
  assert.equal((await shownOf(earlier)).why, UNSENT.unknown);
});

test("a sign that a screen does not show is written as its escape", () => {
  for (const [given, seen] of [
    ["cargo test*", "cargo test*"],
    ["a\u200bb", "a\\u{200b}b"],
    ["a\u202eb", "a\\u{202e}b"],
    ["a\nb", "a\\u{a}b"],
    ["a\ue000b", "a\\u{e000}b"],
    ["a\u0378b", "a\\u{378}b"],
    ["e\u0301", "e\u0301"],
    ["a\r\nb", "a\\u{d}\\u{a}b"],
    ["a\tb", "a\\u{9}b"],
    ["rm\u00a0x", "rm\\u{a0}x"],
    ["rm x ", "rm x\\u{20}"],
    ["rm  x", "rm \\u{20}x"],
    // A text that reads as an escape is none, and does not look like one.
    ["a\\u{200b}b", "a\\u{5c}u{200b}b"],
    ["C:\\u\\use", "C:\\u\\use"],
  ] as const) assert.equal(inSight(given), seen);
});

// The hash is made outside the turns of the page, so a test waits for each that is under way.
let hashes = 0;
const digest = crypto.subtle.digest.bind(crypto.subtle);
crypto.subtle.digest = async (...given) => {
  hashes += 1;
  try {
    return await digest(...given);
  } finally {
    hashes -= 1;
  }
};
const turns = async (): Promise<void> => {
  for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
};
async function settles(): Promise<void> {
  await turns();
  while (hashes > 0) await turns();
}

/** A page over a daemon that gives `item` and answers each confirmation with `command`. `load` loads the words of
 * the rules, where a test says how. */
function page(item: DeclaredRules | Error, load?: ConstructorParameters<typeof Confirming>[1]) {
  const daemon = { item, command: { command: "c", event: "e", cursor: "m1.ab.9" } as Accepted | Error | Promise<Accepted> };
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const sent: unknown[] = [];
  let reads = 0;
  const api = {
    get: async (id: string) => {
      assert.equal(id, "inbox.rules.declared");
      reads += 1;
      if (daemon.item instanceof Error) throw daemon.item;
      return { at: "", cursor: "", item: daemon.item };
    },
    command: async (press: Press, id: string, _: object, body: unknown) => {
      press.use();
      assert.equal(id, "inbox.rules.confirm");
      sent.push(body);
      if (daemon.command instanceof Error) throw daemon.command;
      return daemon.command;
    },
  };
  const live = {
    subscribe: (listener: (mark: Mark) => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
  const confirming = new Confirming({ api, live, clock } as unknown as ConstructorParameters<typeof Confirming>[0], load);
  const moved = async (ms: number): Promise<void> => {
    await settles();
    clock.move(ms);
    await settles();
  };
  const marked = async (): Promise<void> => {
    for (const listener of listeners) listener(all());
    await moved(AGAIN_MOST_MS);
    // The pacer of the shell keeps its own gap after the look before.
    await moved(RELOAD_GAP_MS);
  };
  const begins = async (): Promise<void> => {
    confirming.begins();
    await moved(0);
  };
  const confirm = async (press = new Press("a control of a test")): Promise<void> => {
    void confirming.confirm(press);
    await settles();
  };
  return { confirming, daemon, sent, begins, marked, moved, confirm, reads: () => reads };
}

const refused = (status: number, error: string, message: string, again = false): Refused =>
  new Refused(status, { error, message, parameter: null, cursor: null } as ConstructorParameters<typeof Refused>[1], again);

test("the hash of what is open is sent, once, and only while it is open", async () => {
  const { confirming, sent, begins, confirm } = page(FIRST);
  await begins();
  await confirm();
  assert.deepEqual(sent, [], "nothing is open");
  confirming.read();
  assert.equal(confirming.waits(), null);
  await confirm();
  assert.deepEqual(sent, [{ rules: FIRST.declared, seen: null }]);
  assert.equal(confirming.became.value?.words, TAKEN);
  assert.equal(confirming.open.value, null);
  await confirm();
  assert.equal(sent.length, 1);
});

test("what cannot be confirmed is open to be read, and sends nothing", async () => {
  for (const name of ["another hash", "another version", "a later member"]) {
    const { confirming, sent, begins, confirm } = page(itemOf(name));
    await begins();
    confirming.read();
    assert.equal(confirming.waits(), TOLD.find((one) => one.name === name)!.why);
    await confirm();
    assert.deepEqual(sent, [], name);
  }
});

test("rules that change under the person stay as they were read, and take no yes until the new ones were opened", async () => {
  const { confirming, daemon, sent, begins, marked, confirm } = page(FIRST);
  await begins();
  confirming.read();
  const open = confirming.open.value;
  daemon.item = CONFIRMED;
  await marked();
  assert.equal(confirming.open.value, open, "nothing is swapped under the person's eyes");
  assert.equal(confirming.waits(), CHANGED);
  await confirm();
  assert.deepEqual(sent, []);
  confirming.read();
  assert.equal(confirming.waits(), null);
  await confirm();
  assert.deepEqual(sent, [{ rules: CONFIRMED.declared, seen: CONFIRMED.confirmed!.event }]);
});

test("a folder that falls to another project than was read takes the yes back, though the hash is the same", async () => {
  const item = itemOf("a folder that goes to none");
  const { confirming, daemon, sent, begins, marked, confirm } = page(item);
  await begins();
  confirming.read();
  assert.equal(confirming.waits(), null);
  const later = itemOf("a folder that goes to a project");
  assert.equal(later.declared, item.declared);
  daemon.item = later;
  await marked();
  assert.equal(confirming.waits(), CHANGED);
  await confirm();
  assert.deepEqual(sent, []);
  // What was read is what is sent: the folders by their hash as well.
  const [read, now] = [await shownOf(item), await shownOf(later)];
  assert.equal(read.command?.rules, now.command?.rules);
  assert.match(now.command?.falls ?? "", /^sha256:/);
  assert.notEqual(read.command?.falls, now.command?.falls);
});

test("a claim that goes takes the yes back, though what is sent is the same", async () => {
  const claimed = structuredClone(CONFIRMED);
  claimed.projects[0]!.claimed_by = "/srv/work/elsewhere/.hive/project.toml";
  const { confirming, daemon, sent, begins, marked, confirm } = page(claimed);
  await begins();
  confirming.read();
  assert.equal(confirming.waits(), null);
  daemon.item = CONFIRMED;
  await marked();
  assert.deepEqual((await shownOf(claimed)).command, (await shownOf(CONFIRMED)).command);
  assert.equal(confirming.waits(), CHANGED);
  await confirm();
  assert.deepEqual(sent, []);
});

test("a look that fails leaves what was read, and a yes that was taken is followed by a look", async () => {
  const { confirming, daemon, begins, marked, moved, confirm, reads } = page(FIRST);
  await begins();
  confirming.read();
  const [now, open] = [confirming.now.value, confirming.open.value];
  daemon.item = refused(500, "internal", "It broke.");
  await marked();
  assert.equal(confirming.now.value, now);
  assert.equal(confirming.open.value, open);
  assert.equal(confirming.waits(), null);
  daemon.item = CONFIRMED;
  const before = reads();
  await confirm();
  await moved(RELOAD_GAP_MS);
  assert.ok(reads() > before);
  assert.notEqual(confirming.now.value, now);
});

test("the words of the rules are loaded once the daemon gave an answer, and a load that fails or never ends is said and tried again", async () => {
  const says = { answered };
  let loads = 0;
  let loaded: () => Promise<typeof says> = () => Promise.reject(new TypeError("Failed to fetch"));
  const load = (): Promise<typeof says> => ((loads += 1), loaded());
  for (const none of [refused(501, "not_built", "later"), new Unreached("gone")]) {
    await page(none, load).begins();
    assert.equal(loads, 0, "there is nothing to show");
  }

  const { confirming, begins, marked, moved } = page(FIRST, load);
  const failed = { at: "failed", why: `The standing rules were not read. ${NOT_LOADED}` };
  await begins();
  assert.deepEqual([confirming.now.value, loads], [failed, 1]);
  loaded = () => Promise.resolve(says);
  await moved(AGAIN_MS);
  assert.equal(confirming.now.value.at, "read", "the page asks again by itself");
  // A load that fails later leaves what was read.
  const read = confirming.now.value;
  loaded = () => Promise.reject(new TypeError("Failed to fetch"));
  await marked();
  assert.equal(confirming.now.value, read);

  loaded = () => new Promise(() => undefined);
  const late = page(FIRST, load);
  await late.begins();
  assert.equal(late.confirming.now.value.at, "reading");
  await late.moved(READ_MS);
  assert.deepEqual(late.confirming.now.value, failed);
});

test("a conflict opens the rules as they stand now, and sends nothing by itself", async () => {
  const { confirming, daemon, sent, begins, confirm } = page(FIRST);
  await begins();
  confirming.read();
  daemon.item = CONFIRMED;
  daemon.command = refused(409, "command_conflict", "read them again");
  await confirm();
  assert.equal(sent.length, 1);
  assert.deepEqual(confirming.open.value?.command, { rules: CONFIRMED.declared, seen: CONFIRMED.confirmed!.event });
  assert.equal(confirming.over.value, CONFLICT);
  // It is said of these rules and of none that are opened after them.
  confirming.read();
  assert.equal(confirming.over.value, null);
});

test("rules that could not be read again after a refusal are not said to stand as they were read", async () => {
  const said = "The processes of a session confirm nothing.";
  for (const [error, words] of [
    [refused(409, "command_conflict", "read them again"), MOVED],
    [refused(422, "command_refused", said), `Nothing was confirmed. ${said}`],
  ] as const) {
    const { confirming, daemon, begins, moved, confirm } = page(FIRST);
    await begins();
    confirming.read();
    // The person read for longer than the page asks by itself.
    await moved(24 * 60 * 60_000);
    daemon.item = new Unreached("gone");
    daemon.command = error;
    await confirm();
    assert.equal(confirming.open.value, null);
    assert.equal(confirming.over.value, null);
    assert.deepEqual(confirming.became.value, { at: "wrong", words });
  }
});

test("every other end of a confirmation is said as what it is", async () => {
  for (const [error, words] of [
    [refused(422, "command_refused", "The processes of a session confirm nothing."), "Nothing was confirmed. The processes of a session confirm nothing. Only you confirm the standing rules, from a page that you opened yourself."],
    [refused(501, "not_built", "later"), NOT_YET],
    [refused(500, "internal", "It broke."), "It broke. The confirmation may be recorded all the same: the rules say what was confirmed last."],
    [refused(503, "busy", "It started nothing."), "Nothing was confirmed. It started nothing."],
    [refused(503, "busy", "It started nothing.", true), "It started nothing. The confirmation may be recorded all the same: the rules say what was confirmed last."],
    [refused(409, "command_conflict", "Too late.", true), "Too late. The confirmation may be recorded all the same: the rules say what was confirmed last."],
    [new Unreached("gone"), "The daemon did not answer. The confirmation may be recorded all the same: the rules say what was confirmed last."],
  ] as const) {
    const { confirming, daemon, begins, confirm } = page(FIRST);
    await begins();
    confirming.read();
    daemon.command = error;
    await confirm();
    assert.deepEqual(confirming.became.value, { at: "wrong", words });
    assert.equal(confirming.open.value, null);
  }
  // One code is given to a sender that is not the person and to rules that nobody can confirm by now.
  const late = page(FIRST);
  await late.begins();
  late.confirming.read();
  late.daemon.item = itemOf("unread");
  late.daemon.command = refused(422, "command_refused", "A file does not load.");
  await late.confirm();
  assert.equal(late.confirming.became.value?.words, "Nothing was confirmed: the rules cannot be confirmed any more as they stand now. Read them to see why.");
  // No answer in time: it is given up, so nothing goes out behind the person.
  const { confirming, daemon, begins, confirm, moved } = page(FIRST);
  await begins();
  confirming.read();
  daemon.command = new Promise<Accepted>(() => undefined);
  const press = new Press("a control of a test");
  await confirm(press);
  assert.equal(confirming.became.value?.at, "sending");
  await moved(SEND_MS);
  assert.equal(confirming.became.value?.at, "wrong");
  assert.ok(press.givenUp);
});

test("the late end of a confirmation says nothing of a later one, and opens nothing over what the person reads", async () => {
  for (const [late, waits] of [[true, false], [false, false], [false, true]] as const) {
    const { confirming, daemon, begins, moved, confirm } = page(FIRST);
    await begins();
    confirming.read();
    let ends = { taken: (_: Accepted): void => undefined, refused: (_: Error): void => undefined };
    daemon.command = new Promise<Accepted>((taken, refused) => (ends = { taken, refused }));
    await confirm();
    await moved(SEND_MS);
    assert.equal(confirming.became.value?.at, "wrong");
    confirming.read();
    if (!waits) {
      // Another yes is under way.
      daemon.command = new Promise<Accepted>(() => undefined);
      await confirm();
    }
    const [open, became] = [confirming.open.value, confirming.became.value];
    assert.equal(open === null, !waits);
    daemon.item = CONFIRMED;
    if (late) ends.taken({ command: "c", event: "e", cursor: "m1.ab.9" });
    else ends.refused(refused(409, "command_conflict", "read them again"));
    await settles();
    assert.equal(confirming.open.value, open);
    assert.equal(confirming.over.value, null);
    assert.equal(confirming.became.value, became);
  }
});

test("a confirmation that ends after the person left the page opens nothing and begins no look again", async () => {
  const { confirming, daemon, begins, marked, confirm, reads } = page(FIRST);
  await begins();
  confirming.read();
  let ends = (_: Error): void => undefined;
  daemon.command = new Promise<Accepted>((_, refused) => (ends = refused));
  await confirm();
  confirming.ends();
  daemon.item = CONFIRMED;
  ends(refused(409, "command_conflict", "read them again"));
  await settles();
  assert.equal(confirming.open.value, null);
  const before = reads();
  await marked();
  assert.equal(reads(), before);
});

test("a daemon that does not serve the rules yet is said to be one, and asked no more", async () => {
  for (const [status, error] of [[501, "not_built"], [404, "not_found"]] as const) {
    const { confirming, begins, marked, reads } = page(refused(status, error, "later"));
    await begins();
    assert.deepEqual(confirming.now.value, { at: "not_yet" });
    await marked();
    assert.equal(reads(), 1);
    confirming.read();
    assert.equal(confirming.open.value, null);
  }
});

let renderer: Renderer;
before(async () => (renderer = await Renderer.start()));
after(() => renderer.close());

test("each folder that a yes gives to another project is drawn with both projects before the question", async () => {
  const item = itemOf("a folder that goes to a project");
  const [one] = item.falls!;
  const shown = await shownOf(item);
  assert.notEqual(shown.command, null);
  const html = await drawn(renderer, "/src/tabs/cockpit/actions/rules/List.vue", { shown, over: null, waits: null });
  let at = html.indexOf("WHAT A YES DOES");
  assert.ok(at > 0);
  for (const said of ["It GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again:", one!.folder, "They were confirmed with this project, which they leave:", one!.from.path, "The rules of this project answer in them from then on:", one!.to!.path, "Confirm…"]) {
    at = html.indexOf(said, at + 1);
    assert.ok(at > 0, `${said} stands in its place`);
  }
  assert.match(shown.asked, /By a yes what you confirmed of one folder ends, as you read\. There a rule may then answer/);
  assert.match((await shownOf(itemOf("folders of two pairs of projects"))).asked, /what you confirmed of 3 folders ends, as you read\. In at least one of them a rule may then answer/);
  const none = await shownOf(itemOf("a folder that goes to none"));
  assert.ok(!none.asked.includes("folder"), none.asked);
  assert.ok(none.lines.some((line) => line !== null && "says" in line && line.says === "It takes these folders out of what was confirmed, and as things stand now no rule answers in them after that:"));
});

test("the texts of a file are drawn as text behind a bar, and the way to a yes waits until all was seen", async () => {
  const item = structuredClone(FIRST);
  item.rules[2]!.says.does = { kind: "ask", classes: [], patterns: ["<img src=x onerror=alert(1)>"], consequences: [] };
  const html = await drawn(renderer, "/src/tabs/cockpit/actions/rules/List.vue", { shown: await shownOf(await hashed(item)), over: null, waits: null });
  assert.match(html, /<p class="line text" role="group" aria-label="A text of a file" dir="ltr"><bdi>&lt;img src=x onerror=alert\(1\)&gt;<\/bdi>/);
  assert.ok(!html.includes("<img"));
  // How far a rule answers below a listed folder stands before the first of them.
  const below = html.indexOf("Where a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it.");
  assert.ok(html.indexOf("THE PROJECTS") < below && below < html.indexOf("Its folder:") && html.indexOf("THE PROJECTS") > 0, "it stands with the list of the folders");
  assert.match(html, /<button type="button" aria-describedby="rules-why" aria-disabled="true">Confirm…/);
  assert.match(html, /It waits until you have seen all of it\./);
  assert.ok(!html.includes("Confirm the standing rules"), "no control sends before the question stands");
});
