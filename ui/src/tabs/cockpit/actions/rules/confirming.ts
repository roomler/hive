// The declared standing rules as the page holds them, and their confirmation (`docs/concepts/needs-you.md`,
// Standing rules).
//
// They are read as the page opens, and again as the live stream marks something stale. The words that show
// them (`says.ts`) are the largest part of the Cockpit, so the page loads them once the daemon gave the first
// answer, and shows without them. What the person reads stands: where the files or the confirmation changed
// under it, the dialog says so and takes no yes until they read what stands now. A yes is one press after a
// question of its own (`List.vue`), and it sends the hash that this page made of what it showed. Where the
// daemon answers that something changed, `409 command_conflict`, the page opens what stands now and sends
// nothing by itself.
//
// A daemon that does not serve the routes yet, `501 not_built`, is said to be one and asked no more.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Refused, Unreached } from "../../../../api/client.ts";
import type { Press } from "../../../../api/press.ts";
import type { Shell } from "../../../../shell/context.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../commands.ts";
import { AGAIN_MOST_MS, Follow, type Given, inTime } from "../follow.ts";
import type { Shown } from "./says.ts";
import { REFUSED } from "./why.ts";

export const NOT_YET = "This daemon does not serve the confirmation of the standing rules yet, so no rule answers for you.";
export const CHANGED = "The rules, what was confirmed, or where a folder goes, changed since you opened this. Read them as they are now.";
export const MOVED = "Nothing was confirmed: the rules, what was confirmed, or where a folder goes, changed since you read them.";
export const CONFLICT = `${MOVED} This is how they stand now.`;
export const TAKEN = "The standing rules are confirmed.";
export const NOT_LOADED = "The part of the page that shows them did not load. Load the page again if this stays.";
const MAY_STAND = "The confirmation may be recorded all the same: the rules say what was confirmed last.";
const NO_MORE = "Nothing was confirmed: the rules cannot be confirmed any more as they stand now. Read them to see why.";
const PERSON = "Only you confirm the standing rules, from a page that you opened yourself.";

/** How far the rules were read. */
export type Read =
  | { at: "reading" }
  | { at: "not_yet" }
  /** They were not read, as `why` says, and are asked for again. */
  | { at: "failed"; why: string }
  | { at: "read"; shown: Shown };

/** What became of the last confirmation. */
export type Became = { at: "sending" | "taken" | "wrong"; words: string } | null;

/** What makes the lines, and the command, of an answer. */
type Says = Pick<typeof import("./says.ts"), "answered">;

/** Whether two answers show the same and confirm the same. */
const same = (one: Shown, other: Shown): boolean => JSON.stringify(one) === JSON.stringify(other);

/** The word on one confirmation. It counts as long as no later one, and nothing that the person opened since,
 * took its place: `says` gives whether it did. */
class Word {
  readonly #became: ShallowRef<Became>;
  #last: Became;

  constructor(became: ShallowRef<Became>, first: Became) {
    this.#became = became;
    this.#last = became.value = first;
  }

  get stands(): boolean {
    return this.#became.value === this.#last;
  }

  says(at: "taken" | "wrong", words: string): boolean {
    if (!this.stands) return false;
    this.#last = this.#became.value = { at, words };
    return true;
  }
}

/** The standing rules of the page. */
export class Confirming {
  /** The rules as they stand now. */
  readonly now: ShallowRef<Read> = shallowRef({ at: "reading" });
  /** What the person has open, or `null`. */
  readonly open: ShallowRef<Shown | null> = shallowRef(null);
  /** What stands over the open rules, as why nothing was confirmed. */
  readonly over: ShallowRef<string | null> = shallowRef(null);
  readonly became: ShallowRef<Became> = shallowRef(null);
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #load: () => Promise<Says>;
  #until = 0;
  /** Whether the page shows the panel. */
  #here = false;

  constructor(given: Given, load: () => Promise<Says> = () => import("./says.ts")) {
    this.#given = given;
    this.#load = load;
    this.#follow = new Follow(given, () => this.#look(), AGAIN_MOST_MS);
  }

  /** The page shows the panel. */
  begins(): void {
    this.#here = true;
    this.#until = this.#given.clock.now() + FOLLOW_MINUTES * 60_000;
    this.#follow.renews();
    this.#follow.begins();
  }

  /** The person left the page. */
  ends(): void {
    this.#here = false;
    this.close();
    this.#follow.ends();
  }

  /** The person opens the rules as they stand now. */
  read(): void {
    if (this.now.value.at !== "read" || this.became.value?.at === "sending") return;
    this.over.value = null;
    this.became.value = null;
    this.open.value = this.now.value.shown;
  }

  close(): void {
    this.open.value = null;
    this.over.value = null;
  }

  /** Why the open rules take no yes now, or `null` where they take one once they were read. */
  waits(): string | null {
    const [open, now] = [this.open.value, this.now.value];
    if (open === null) return null;
    return now.at === "read" && !same(now.shown, open) ? CHANGED : open.why;
  }

  /** The person confirms what is open. The press sends in the turn of its handler alone. */
  async confirm(press: Press): Promise<void> {
    const open = this.open.value;
    if (open === null || open.command === null || this.waits() !== null || this.became.value?.at === "sending") return;
    const { api, clock } = this.#given;
    const word = new Word(this.became, { at: "sending", words: "The confirmation is on its way." });
    this.close();
    const late = clock.after(SEND_MS, () => {
      press.giveUp();
      word.says("wrong", `The daemon did not answer. ${MAY_STAND}`);
    });
    try {
      await api.command(press, "inbox.rules.confirm", {}, open.command);
      word.says("taken", TAKEN);
    } catch (error) {
      await this.#broke(error, word);
    } finally {
      late();
    }
    if (this.#here) this.begins();
  }

  async #broke(error: unknown, word: Word): Promise<void> {
    const wrong = (words: string): void => void word.says("wrong", words);
    if (!(error instanceof Refused)) return wrong(`The daemon did not answer. ${MAY_STAND}`);
    const said = error.problem?.message ?? `The daemon answered ${error.status}.`;
    // A daemon that is busy did nothing. It says nothing of a send before that got no answer (`again`).
    if (error.again || (error.status >= 500 && error.status !== 501 && error.problem?.error !== "busy")) return wrong(`${said} ${MAY_STAND}`);
    if (error.status === 501) return wrong(NOT_YET);
    if (error.status === 422) {
      wrong(`Nothing was confirmed. ${said}`);
      const before = this.now.value;
      // The daemon refuses a sender that is not the person and rules that nobody can confirm by now with one
      // code. The rules as they stand now tell the two apart, and a look that fails leaves its words alone.
      await this.#look();
      const now = this.now.value;
      if (now === before || now.at !== "read") return;
      return wrong(now.shown.why === REFUSED ? NO_MORE : `Nothing was confirmed. ${said} ${PERSON}`);
    }
    if (error.status !== 409) return wrong(`Nothing was confirmed. ${said}`);
    wrong(MOVED);
    // The person sees how they stand now. A look that fails leaves the words alone, and opens no old rules.
    const before = this.now.value;
    await this.#look();
    const now = this.now.value;
    // Nothing opens where the person went on since: to other rules, to another yes or to another page.
    if (now === before || now.at !== "read" || !word.stands || !this.#here) return;
    this.open.value = now.shown;
    this.over.value = CONFLICT;
  }

  async #look(): Promise<number | null> {
    const { api, clock } = this.#given;
    try {
      const answer = await inTime(clock, api.get("inbox.rules.declared", {}));
      const says = await inTime(clock, this.#load()).catch(() => null);
      if (says === null) return this.#failed(NOT_LOADED);
      this.now.value = { at: "read", shown: await says.answered(answer) };
      return null;
    } catch (error) {
      // A daemon of a revision before the route knows no such path.
      if (error instanceof Refused && (error.status === 501 || error.status === 404)) {
        this.now.value = { at: "not_yet" };
        this.close();
        this.#follow.ends();
        return null;
      }
      return this.#failed(error instanceof Refused ? (error.problem?.message ?? `The daemon answered ${error.status}.`) : error instanceof Unreached ? "The daemon did not answer." : "The answer does not read.");
    }
  }

  /** A look failed, as `said` says. What was read stands, since only the look failed. Gives until when the page looks again. */
  #failed(said: string): number | null {
    if (this.now.value.at !== "read") this.now.value = { at: "failed", why: `The standing rules were not read. ${said}` };
    return this.#given.clock.now() < this.#until ? this.#until : null;
  }
}

/** The standing rules of each shell. */
const OF = new WeakMap<Api, Confirming>();

/** The standing rules of the page under `shell`. */
export function confirmingOf(shell: Shell): Confirming {
  let confirming = OF.get(shell.api);
  if (confirming === undefined) OF.set(shell.api, (confirming = new Confirming(shell)));
  return confirming;
}
