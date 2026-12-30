// The item of the inbox that the person answers or puts aside. The page has one open, for whichever row
// opened it, and draws it outside the list (`Item.vue`), so that no move, change or leaving of a row
// touches it.
//
// The item is read as it opens, and again as the live stream marks something stale, or as its row
// says something new of it, since how far an answer came changes with no event. Where it was withdrawn, has
// expired or was answered meanwhile, the dialog says so and takes no answer. A read that fails is tried
// again after a pause that grows, and closes nothing. What the person writes stands until it was sent and
// taken, also where the dialog closes.

import { computed, type ComputedRef, type ShallowRef, shallowRef } from "vue";

import { type Api, Refused } from "../../../api/client.ts";
import type { InboxItemView } from "../../../api/generated.ts";
import type { Press } from "../../../api/press.ts";
import type { Shell } from "../../../shell/context.ts";
import { answerOf, asideOf, type ItemDeed, type ItemRow, itemSaid, NO_ITEM, NOT_SENT, overAnswer, overOf, withAnswerOf } from "./answer.ts";
import { type Commands, commandsOf, FOLLOW_MINUTES, type Order, type Place } from "./commands.ts";
import { Follow, type Given, inTime } from "./follow.ts";
import { NODE_ASKED, Nodes } from "./nodes.ts";
import type { Where } from "./steer.ts";

/** What is open. */
export interface Opened {
  row: ItemRow;
  deed: ItemDeed;
  /** Where the person opened it, which says what became of the answer. */
  place: Place;
}

/** How far the item was read. */
export type Read =
  | { at: "reading" }
  /** It was not read yet, as `why` says, and is asked for again. */
  | { at: "failed"; why: string }
  /** It was read, last when the daemon's time was `daemon` and the page's `page`. */
  | { at: "read"; item: InboxItemView; daemon: number; page: number };

/** The item that is open. */
export class Answering {
  readonly asked: ShallowRef<Opened | null> = shallowRef(null);
  readonly stand: ShallowRef<Read> = shallowRef({ at: "reading" });
  /** Why the item takes no answer, or `null` while it does. */
  readonly over: ShallowRef<string | null> = shallowRef(null);
  /** What the page knows of the node of the item's session. */
  readonly where: ComputedRef<Where>;
  /** What the person wrote and did not send, by item. */
  readonly #drafts: ShallowRef<ReadonlyMap<string, string>> = shallowRef(new Map());
  readonly #commands: Commands;
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #nodes: Nodes;
  #until = 0;

  constructor(given: Given, commands: Commands) {
    this.#given = given;
    this.#commands = commands;
    this.#follow = new Follow(given, () => this.#look());
    this.#nodes = new Nodes(given);
    this.where = computed(() => {
      const row = this.asked.value?.row;
      return row == null || row.id === null ? "one" : this.#nodes.whereOf(row.node);
    });
  }

  /** The person opens the item of a row of Needs you, or of a conversation, unless a command on it is on its way. */
  open(deed: ItemDeed, row: ItemRow, place: Place = "needs"): void {
    if (this.#commands.held.value.get(row.item)?.stand.at === "sending") return;
    this.asked.value = { deed, row, place };
    this.stand.value = { at: "reading" };
    this.over.value = null;
    this.#until = this.#given.clock.now() + FOLLOW_MINUTES * 60_000;
    this.#follow.renews();
    this.#follow.begins();
    if (row.id !== null && row.node == null) void this.#nodes.count();
  }

  /** The person closes the item, or leaves the page: nothing is sent, and what they wrote stands. */
  close(): void {
    this.asked.value = null;
    this.#follow.ends();
  }

  /** The row of an item says something new of it, or left. */
  hears(item: string): void {
    if (this.asked.value?.row.item === item) this.#follow.asks();
  }

  /** Why the item takes no answer now, or `null` where it takes one. */
  waits(): string | null {
    return this.over.value ?? (this.where.value === "asking" ? NODE_ASKED : null);
  }

  /** What the person wrote for the item. */
  draft(): string {
    const asked = this.asked.value;
    return asked === null ? "" : (this.#drafts.value.get(asked.row.item) ?? "");
  }

  /** The person writes. */
  writes(text: string): void {
    const asked = this.asked.value;
    if (asked !== null) this.#keeps(asked.row.item, text);
  }

  /** The person answers with an option, by its place from 0, or with what they wrote. The press sends in
   * the turn of its handler alone. */
  answer(press: Press, choice: number | null): void {
    const stand = this.stand.value;
    if (stand.at !== "read") return;
    const text = this.draft();
    const sending = this.#send(press, answerOf(stand.item, choice, text), choice !== null && text.trim() !== "" ? NOT_SENT : undefined);
    if (choice === null) void sending.then((taken) => taken && this.#drafts.value.get(stand.item.item) === text && this.#keeps(stand.item.item, ""));
  }

  /** The person puts the item aside for this many minutes, counted from the daemon's time now. */
  aside(press: Press, minutes: number): void {
    const stand = this.stand.value;
    if (stand.at === "read") void this.#send(press, asideOf(stand.item, minutes, stand.daemon + this.#given.clock.now() - stand.page), undefined);
  }

  /** Sends a command, closes the item, and gives whether the daemon took it. */
  async #send(press: Press, order: Order | null, note: string | undefined): Promise<boolean> {
    const { asked, stand } = { asked: this.asked.value, stand: this.stand.value };
    if (order === null || asked === null || stand.at !== "read" || this.waits() !== null) return false;
    const sending = this.#commands.send(press, order, { who: itemSaid(asked.row, stand.item.number, this.where.value), panel: asked.place, of: stand.item.session, note }, order.action === "answer" ? overAnswer(stand.item, order.body.choice ?? null) : undefined);
    this.close();
    return sending;
  }

  #keeps(item: string, text: string): void {
    const drafts = new Map(this.#drafts.value);
    if (text === "") drafts.delete(item);
    else drafts.set(item, text);
    this.#drafts.value = drafts;
  }

  async #look(): Promise<number | null> {
    const { asked } = this;
    const opened = asked.value;
    if (opened === null) return null;
    const { clock, api } = this.#given;
    try {
      const { item, at } = await inTime(clock, api.get("inbox.get", { values: { item: opened.row.item } }));
      if (asked.value !== opened) return null;
      // What the person reads stands: nothing in it is swapped under their eyes.
      const read = this.stand.value.at === "read" ? this.stand.value.item : item;
      const over = overOf(item, read, opened.deed);
      // How far the same answer came is said as it is now, where that changes nothing of what the item takes.
      this.stand.value = { at: "read", item: over === null ? withAnswerOf(item, read) : read, daemon: Date.parse(at), page: clock.now() };
      this.#ends(over);
      return null;
    } catch (error) {
      if (asked.value !== opened) return null;
      if (error instanceof Refused && error.status === 404) {
        this.#ends(NO_ITEM);
        return null;
      }
      const read = error instanceof Refused ? (error.problem?.message ?? `The daemon answered ${error.status}.`) : "The daemon did not answer.";
      if (this.stand.value.at !== "read") this.stand.value = { at: "failed", why: `The item was not read. ${read}` };
      return clock.now() < this.#until ? this.#until : null;
    }
  }

  /** The item takes no answer from here on, where `why` says why. */
  #ends(why: string | null): void {
    this.over.value = why;
    if (why !== null) this.#follow.ends();
  }
}

/** The open item of each shell. */
const OF = new WeakMap<Api, Answering>();

/** The open item of the page under `shell`. */
export function answeringOf(shell: Shell): Answering {
  let answering = OF.get(shell.api);
  if (answering === undefined) OF.set(shell.api, (answering = new Answering(shell, commandsOf(shell))));
  return answering;
}
