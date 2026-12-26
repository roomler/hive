// Which answer a session goes on by, where the person gave one in the place of another. A session takes one answer to a
// request, so where it had the one before already it goes on by that, and the new one comes too late: a person who
// refused a call would take it for stopped while it runs. Nothing else says so, since the inbox no longer gives an
// item whose answer arrived, and its row is gone.
//
// So the page holds the answers of such an item in their order, apart from the last command on it (`commands.ts`), and
// reads the item until the daemon says which of them the session was given. An answer that brought no reply is one of
// them too: the daemon may have recorded it, and the answer in force shows it. No other command on the item ends this.
//
// The rhythm is that of the contract (`readsAgainIn`): every two seconds for the first half minute, and every ten after
// it. One timer serves every item, and none runs while nobody sees the page, which reads at once as it is shown again.
// A daemon that says no such word is asked once. Ten minutes after the last word by which the call waits still, the
// page says that it does not know.

import { watch } from "vue";

import { Refused } from "../../../api/client.ts";
import type { InboxItemView } from "../../../api/generated.ts";
import { readsAgainIn, takesAnswer } from "../model/went.ts";
import { AGAIN_MS, type Given, inTime } from "./follow.ts";
import type { Stand } from "./steer.ts";

/** An answer to an item. */
export interface Answer {
  /** Its event, or `null` where the daemon did not say yet that it recorded it. */
  event: string | null;
  choice: number | null;
  /** What it says to a permission, in one word. */
  says: "yes" | "refusal" | "answer";
  /** The same with whose it is, as "your yes". */
  whose: string;
}

/** An answer of the person in the place of another one. */
export interface Over {
  before: Answer;
  now: Answer;
  /** Whether the daemon said how far the one before came. */
  told: boolean;
}

/** What the page holds of the answers to one item. */
export interface Followed {
  item: string;
  /** Every one that the page knows, the newest last. */
  answers: readonly Answer[];
  /** Whether the daemon said of any of them how far it came. */
  told: boolean;
  /** When it said last that the call waits still, or the last answer was given, and the pause before the next read. */
  sure: number;
  wait: number;
}

/** What stands beside an answer while its item is followed. */
export const TELLS = "Whether the session had the one before it already is said here as soon as it is known.";
export const SENT = "The answer is sent.";
export const ARRIVED = "The session was given your answer.";
export const OTHER = "The session had an earlier answer than this one, and goes on by that. Look at the session.";
export const NONE = "Your answer came too late: the request waits no longer, and Hive gave the session no answer. Look at the session.";
export const NOT_KNOWN = "Whether the session goes on by your answer, or had an earlier one already, is not known. Look at the session.";
export const ANOTHER = "Another answer was given after yours. Look at the session.";

/** How long after the last word by which the call waits the page says that it does not know, in milliseconds. */
export const SURE_MS = 10 * 60_000;
/** The pause after a read that brought nothing. */
const FAILED_MS = 10_000;

/** What is said for good, once a session goes on by the answer `by` and `newest` is the last one that the person gave. */
function goesOnBy(by: Answer | undefined, newest: Answer): Stand {
  if (by === newest) return { at: "arrived", why: ARRIVED };
  return { at: "late", why: by === undefined ? OTHER : `The session had ${by.whose} before this ${by.says === newest.says ? "one" : newest.says}, and goes on by it.` };
}

/** Reads the items that are followed. */
export class Late {
  readonly #given: Given;
  /** What is followed now, each with what the page says of it. */
  readonly #all: () => readonly { follows: Followed; stand: Stand }[];
  readonly #says: (follows: Followed, stand: Stand) => void;
  #cancel: (() => void) | null = null;
  /** The look at whether the page is hidden, which stands from the first answer on. */
  #watch: (() => void) | null = null;
  #reading = false;

  constructor(given: Given, all: () => readonly { follows: Followed; stand: Stand }[], says: (follows: Followed, stand: Stand) => void) {
    this.#given = given;
    this.#all = all;
    this.#says = says;
  }

  /** Sets the one timer anew, where anything is followed. */
  waits(): void {
    const hidden = this.#given.live.isHidden;
    if (hidden !== undefined) this.#watch ??= watch(hidden, (now) => (now ? this.#rests() : void this.#reads()), { flush: "sync" });
    this.#rests();
    const all = this.#all();
    if (all.length === 0 || this.#reading || hidden?.value === true) return;
    this.#cancel = this.#given.clock.after(Math.min(...all.map(({ follows }) => follows.wait)), () => void this.#reads());
  }

  #rests(): void {
    this.#cancel?.();
    this.#cancel = null;
  }

  async #reads(): Promise<void> {
    this.#rests();
    if (this.#reading) return;
    this.#reading = true;
    await Promise.all(this.#all().map((one) => this.#read(one.follows, one.stand)));
    this.#reading = false;
    this.waits();
  }

  async #read(follows: Followed, before: Stand): Promise<void> {
    const { api, clock } = this.#given;
    let stand: Stand | null = null;
    try {
      const { item, at } = await inTime(clock, api.get("inbox.get", { values: { item: follows.item } }));
      follows.wait = readsAgainIn({ items: [item] }, Date.parse(at)) ?? FAILED_MS;
      stand = this.#standOf(item, follows, before);
    } catch (error) {
      follows.wait = FAILED_MS;
      // The daemon knows the item no more, or the page has no credential any more.
      if (error instanceof Refused && (error.status === 404 || error.ended)) stand = { at: "late", why: NOT_KNOWN };
    }
    if (stand === null && clock.now() - follows.sure >= SURE_MS) stand = { at: "late", why: NOT_KNOWN };
    if (stand !== null) this.#says(follows, stand);
  }

  /** What an item says of its answers, or `null` where that is no more than before. */
  #standOf(item: InboxItemView, follows: Followed, before: Stand): Stand | null {
    const late = (why: string): Stand => ({ at: "late", why });
    const { answers } = follows;
    const newest = answers.at(-1)!;
    const force = item.answer;
    if (force == null) return late(NOT_KNOWN);
    let inForce = answers.find((one) => one.event === force.event);
    let found: Stand | null = null;
    if (inForce === undefined) {
      // One that brought no reply is recorded all the same, where the person's answer in force is that one.
      inForce = force.by.kind === "person" ? [...answers].reverse().find((one) => one.event === null && one.choice === (force.choice ?? null)) : undefined;
      if (inForce === undefined) return late(ANOTHER);
      inForce.event = force.event;
      if (inForce === newest) found = { at: "taken" };
    }
    const went = force.went ?? null;
    if (went === null) return follows.told ? late(NOT_KNOWN) : newest.event !== null ? { at: "arrived", why: SENT } : before.at === "unknown" ? late(before.why) : null;
    follows.told = true;
    if (went.kind === "reached") return goesOnBy(inForce, newest);
    if (went.kind === "earlier") return goesOnBy(answers.find((one) => one.event === went.event), newest);
    if (went.kind === "gone") return late(NONE);
    if (item.state !== "answered" && item.state !== "taken") return late(NOT_KNOWN);
    // Its call waits still, as each of these words says but two: `unknown`, and one that the page does not know. The item
    // may hold an older answer for a moment, which says nothing of one that the daemon took.
    if (went.kind !== "unknown" && takesAnswer(item.state, went.kind) && (inForce === newest || newest.event === null)) follows.sure = this.#given.clock.now();
    return found;
  }
}
