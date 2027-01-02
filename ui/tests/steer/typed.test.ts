// The law of the field: whatever the person typed in a session and neither sent nor deleted stands in the field, or
// beside it with a button, or is reached by an arrow that the line under the field names, in whatever order they type,
// step, send, take words back and go elsewhere, and whatever the daemon and the conversation do meanwhile. Where the
// session takes nothing more, all of it stands there to be copied, and while the page does not know that yet the arrows
// go on in it. The daemon is a fake, and each order comes from a number, so it is the same each time.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { ref } from "vue";

import type { TranscriptItem } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import { type InField, saidBefore, type Step } from "../../src/converse/earlier.ts";
import { drawn } from "../actions/within.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";

const SENT = Date.parse("2030-01-04T22:14:00.000Z");
const TALK = "/src/tabs/cockpit/actions/talk";
const bytesOf = (text: string): number => new TextEncoder().encode(text).length;

let renderer: Renderer;
const window = Object.getOwnPropertyDescriptor(globalThis, "window");
before(async () => {
  renderer = await Renderer.start();
  Object.defineProperty(globalThis, "window", { configurable: true, value: {} });
});
after(async () => {
  if (window === undefined) Reflect.deleteProperty(globalThis, "window");
  else Object.defineProperty(globalThis, "window", window);
  await renderer.close();
});

/** How the conversation can hold a prompt that was sent: without the blanks at its end, cut, and with a value of the vault
 * behind a handle. */
const HOLDS = [
  (text: string) => ({ text: text.trimEnd(), bytes: bytesOf(text.trimEnd()), cut: false, masked: 0 }),
  (text: string) => ({ text: text.slice(0, -1), bytes: bytesOf(text), cut: true, masked: 0 }),
  (text: string) => ({ text: text.replace("say", "[vault:a/b]"), bytes: bytesOf(text), cut: false, masked: 1 }),
];

/** The page of one session, with what the person does in it. */
async function page() {
  const { promptsOf } = await renderer.module<typeof import("../../src/tabs/cockpit/actions/talk/prompts.ts")>(`${TALK}/prompts.ts`);
  const { Refused } = await renderer.module<typeof import("../../src/api/client.ts")>("/src/api/client.ts");
  let refuses = false;
  const api = {
    async command(by: Press): Promise<object> {
      by.use();
      if (refuses) throw new Refused(409, { error: "command_refused", message: "no" } as never, false);
      return { command: "c", event: "e", cursor: "m1.ab.9" };
    },
  };
  const prompts = promptsOf({ api, clock: new HandClock() } as never);
  const all: TranscriptItem[] = [];
  /** How many of the newest lines the page holds. */
  let most = Infinity;
  const items = () => {
    const held = all.slice(-most);
    return { first: 0, end: held.length, at: (n: number) => held[n]! };
  };
  let caret: InField["caret"] = [0, 0];
  /** The words that the person typed and neither sent nor deleted. */
  const kept = new Set<string>();
  const wordsIn = (text: string): string[] => text.match(/\bw\d+\b/g) ?? [];
  const draws = (part: string, state: string): Promise<string> => {
    const session = { session: { id: "s1", end: null, placement: { kind: "chosen" } }, state };
    const tree = { run: { project_path: "shop", run: { name: "export" } } };
    const known = state === "not known" ? null : { session, agent: { agent: { name: "lead" } }, worker: null, tree: { run: tree.run } };
    return drawn(renderer, `${TALK}/${part}.vue`, { whose: { session: "s1", agent: null }, known, behind: false, talk: { held: items(), changes: ref(0) } }, api);
  };
  const fieldOf = (html: string): string => /<textarea[^>]*>([^<]*)<\/textarea>/.exec(html)?.[1] ?? "";
  /** What the line under the field says, without the words that only keep its height. */
  const lineOf = (html: string): string => /<p [^>]*data-most=[^>]*><span>([^<]*)<\/span>/.exec(html)?.[1] ?? "";
  let words = 0;
  const does = {
    types(): void {
      const word = `w${(words += 1)}`;
      kept.add(word);
      prompts.writes("s1", `${prompts.draft("s1") || "say"} ${word}${words % 2 === 0 ? "\n" : ""}`);
      does.toEnd();
    },
    empties(): void {
      wordsIn(prompts.draft("s1")).forEach((word) => kept.delete(word));
      prompts.writes("s1", "");
      does.toEnd();
    },
    /** The person writes what they said last once more, over what stands in the field. */
    saysAgain(): void {
      const last = saidBefore(items(), prompts.sent("s1").map((one) => one.text)).at(-1);
      if (last === undefined) return;
      does.empties();
      prompts.writes("s1", last);
      does.toEnd();
    },
    toStart: (): void => void (caret = [0, 0]),
    toEnd: (): void => void (caret = [prompts.draft("s1").length, prompts.draft("s1").length]),
    step(step: Step): boolean {
      const sent = prompts.sent("s1").map((one) => one.text);
      const next = prompts.steps("s1", step, { text: prompts.draft("s1"), caret }, () => saidBefore(items(), sent));
      if (next !== null) caret = next.caret;
      return next !== null;
    },
    up: (): void => void (does.step("before") || (does.toStart(), does.step("before"))),
    down: (): void => void (does.step("after") || (does.toEnd(), does.step("after"))),
    async sends(): Promise<void> {
      if (!refuses) wordsIn(prompts.draft("s1")).forEach((word) => kept.delete(word));
      await prompts.send(new Press("a control of a test"), "s1", items(), SENT);
      does.toEnd();
    },
    async isRefused(): Promise<void> {
      refuses = true;
      await does.sends();
      refuses = false;
    },
    takesBack(): void {
      const one = prompts.sent("s1").find(({ stand }) => stand.at === "refused");
      if (one !== undefined) prompts.takeBack("s1", one.nth);
      does.toEnd();
    },
    linesCome(): void {
      for (const [n, { text, stand }] of prompts.sent("s1").entries()) {
        if (stand.at === "sent") all.push({ id: `i${all.length}`, by: "person", at: null, request: null, content: { kind: "words", text: HOLDS[(n + all.length) % HOLDS.length]!(text) } });
      }
      prompts.saw("s1", items());
    },
    holdsFew: (): void => void (most = 1),
    holdsAll: (): void => void (most = Infinity),
  };
  /** What stands beside the field, each with a button that takes it back. */
  const beside = async (): Promise<string[]> => wordsIn((await draws("OnTheWay", "idle")).split("<article").filter((one) => one.includes("Take the words back")).join());
  return {
    does,
    kept,
    /** Every word that stands on the page once the session takes nothing more. */
    async closed(state: string): Promise<Set<string>> {
      return new Set([...wordsIn(fieldOf(await draws("Field", state))), ...(await beside())]);
    },
    /** Every word that the person comes to with the arrows, each in a field that the page draws and as the line under it
     * names it: down to what they typed, and from there up as far as it goes. */
    async reached(state: string): Promise<Set<string>> {
      const found = new Set(await beside());
      const stands = (html: string): boolean => html.includes("<textarea");
      /** Takes the words of the field, and gives whether one stands to press a key in. */
      const looks = async (arrow: string): Promise<boolean> => {
        const html = await draws("Field", state);
        wordsIn(fieldOf(html)).forEach((word) => found.add(word));
        // While nothing is known the line names the up arrow only where it leads to something that was not sent.
        const named = lineOf(html).includes(`${arrow} arrow: `) || (arrow === "Up" && (state === "idle" ? lineOf(html).startsWith("Not sent. no") : [...kept].every((word) => found.has(word))));
        assert.ok(named, html);
        return stands(html);
      };
      does.toEnd();
      while (stands(await draws("Field", state)) && does.step("after"));
      assert.equal(prompts.back("s1"), 0);
      let goesOn = await looks("Up");
      does.toStart();
      while (goesOn && does.step("before")) goesOn = await looks("Down");
      return found;
    },
  };
}

test("what the person typed and neither sent nor deleted is in the field or reached by an arrow, in whatever order things come", async () => {
  for (let order = 1; order <= 4_000; order += 1) {
    const { does, kept, closed, reached } = await page();
    const { types, up, down, sends, linesCome, toStart, toEnd, empties, isRefused, takesBack, saysAgain, holdsFew, holdsAll } = does;
    // The first ones come more often, since most of what can be lost needs several of them.
    const acts = Object.entries({ types, up, sends, linesCome, down, isRefused, takesBack, saysAgain, empties, toStart, toEnd, holdsFew, holdsAll });
    const often = [...acts, ...acts.slice(0, 8), ...acts.slice(0, 4), ...acts.slice(0, 2)];
    const came: string[] = [];
    // A walk of Lehmer: the same numbers on every system.
    let at = order * 7_919;
    const many = 4 + (order % 24);
    for (let n = 1; n <= many; n += 1) {
      at = (at * 48_271) % 2_147_483_647;
      const [name, act] = often[at % often.length]!;
      came.push(name);
      await act();
      if (n % 6 !== 0 && n !== many) continue;
      const stands = await closed(n % 2 === 0 ? "lost" : "ended");
      assert.deepEqual([...kept].filter((word) => !stands.has(word)), [], `order ${order}, where the session takes nothing more: ${came.join(", ")}`);
    }
    const found = await reached(order % 3 === 0 ? "not known" : "idle");
    assert.deepEqual([...kept].filter((word) => !found.has(word)), [], `order ${order}: ${came.join(", ")}`);
  }
});
