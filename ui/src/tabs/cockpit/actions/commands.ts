// What became of the commands on sessions and on items of the inbox, one for each: the last one. It is
// held for the page and not for a row, since a stop that works takes the row of the session away and an
// answer that of its item, and a refusal may come after the row left. It stands until the person puts it
// away or asks another command of the same session or item. An answer that the daemon took, and an item
// that it put aside, make room for the next one that it takes, so they never pile up. Two ends of a
// command on a session are read from the daemon:
//
// - a session that was to stop reads as ended once the daemon says that it ended, and not before;
// - the words of a pause go once the session runs again. Those of an interrupt, which the person asked for in the
//   conversation of the session, go as soon as no turn of it runs, since the conversation shows that it waits.
//
// So while a command stands as taken or as not known, its session is asked for (`sessions.get`) as the
// live stream marks something stale (`follow.ts`). A stop whose session did not end yet, and a look that
// failed, is looked at again after a pause that grows. After ten minutes neither is asked for any more, and
// a stop says what the looks said together. Nothing that the page asks here waits without an end.
//
// An answer that the person gave in the place of another one may come too late. So once the daemon took it, or brought no
// reply, it stands apart from the last command on its item, and is followed (`late.ts`): no other command takes its
// place, it makes room for none, and the person puts it away once it is known which answer the session goes on by.
//
// A command that brought no answer in half a minute is given up (`Press.giveUp`): the page says that it is
// not known, and from then on the client sends it no second time. So nothing goes out behind the person
// who put those words away, or who asked for another command of the session.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../api/client.ts";
import type { Accepted, AnswerRequest, DeferRequest, SessionView } from "../../../api/generated.ts";
import type { Press } from "../../../api/press.ts";
import type { Shell } from "../../../shell/context.ts";
import type { PanelName } from "../parts.ts";
import { AGAIN_MS, Follow, type Given, sessionOf } from "./follow.ts";
import { type Followed, Late, type Over, TELLS } from "./late.ts";
import { broke, type Deed, MAY_STAND, openOf, saidOf, type Stand, titleOf } from "./steer.ts";

/** How long a command waits for its answer before it reads as not known, in milliseconds. */
export const SEND_MS = 30_000;
/** For how many minutes after its answer a command is followed so. */
export const FOLLOW_MINUTES = 10;

/** Where the person asks for a command: a panel of the Cockpit, or the conversation of the session. */
export type Place = PanelName | "conversation";

/** The last command on a session or on an item. */
export interface Held {
  action: Deed;
  /** The session or the item, as the question named it. */
  who: string;
  /** The panel in which the person asked for it, which says what became of it, or the conversation. */
  panel: Place;
  /** The session of the item, whose conversation alone says what became of a command that was asked for there. */
  of?: string | null;
  stand: Stand;
  /** What more is said of it, whatever becomes of it. */
  note?: string;
  /** The answers to the item, where this is what became of one in the place of another. */
  follows?: Followed;
}

/** What is held of a command from the moment at which it is asked for. */
type Asked = Pick<Held, "who" | "panel" | "of" | "note">;

/** The words that a reader of the screen is told next. */
export interface News {
  /** The session or the item. */
  on: string;
  panel: Place;
  /** The session, of a command on it or on an item of it. */
  of: string | null;
  text: string;
}

/** A command, with the id of the session or of the item that it acts on. */
export type Order =
  | { action: "stop" | "pause" | "interrupt"; on: string }
  | { action: "answer"; on: string; body: AnswerRequest }
  | { action: "aside"; on: string; body: DeferRequest };

/** The commands on the sessions of the installation and on the items of its inbox. */
export class Commands {
  /** The last command on each session and on each item, by its id, the one that changed last at the end. */
  readonly held: ShallowRef<ReadonlyMap<string, Held>> = shallowRef(new Map());
  readonly news: ShallowRef<News | null> = shallowRef(null);
  /** The rows that say what became of the command on their session or item, by panel and id. */
  readonly #rows: ShallowRef<ReadonlyMap<string, number>> = shallowRef(new Map());
  /** The first view of a session whose pause was taken: whether it ran, and since when. */
  readonly #ran = new WeakMap<Held, { running: boolean; since: string }>();
  /** Since when each command is followed, and when the daemon last answered about its session. */
  readonly #since = new WeakMap<Held, number>();
  readonly #seen = new WeakMap<Held, number>();
  /** The commands that were followed for long enough. */
  readonly #over = new WeakSet<Held>();
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #late: Late;

  constructor(given: Given) {
    this.#given = given;
    this.#late = new Late(
      given,
      () => [...this.held.value.values()].filter(isFollowed),
      (follows, stand) => {
        const held = this.held.value.get(followedOf(follows.item));
        // The answers may have changed since that read began, and the next one looks at them.
        if (held?.follows === follows) this.#stands(followedOf(follows.item), { ...held, stand });
      },
    );
    this.#follow = new Follow(given, () => this.#look(), AGAIN_MS);
  }

  /** Sends the command for `press`, unless one on the same session or item is on its way. Where it brings no
   * answer in time it is not known, and what comes later still is said, unless the person put it away or
   * asked another one meanwhile. `over` is an answer in the place of another one. Gives whether the daemon took it. */
  async send(press: Press, order: Order, asked: Asked, over?: Over): Promise<boolean> {
    const { action, on } = order;
    if (this.held.value.get(on)?.stand.at === "sending") return false;
    let held: Held | undefined = { ...asked, action, stand: { at: "sending" } };
    this.#stands(on, held);
    const says = (stand: Stand, event: string | null = null): void => {
      // The person put it away or asked another meanwhile, or the session ended.
      const isLast = this.held.value.get(on) === held;
      if (over !== undefined && this.#follows(on, asked, over, stand, event)) {
        if (isLast) this.putAway(on);
        held = undefined;
        return;
      }
      if (!isLast) return;
      held = { ...asked, action, stand };
      this.#since.set(held, this.#given.clock.now());
      this.#follow.renews();
      this.#stands(on, held);
    };
    const cancel = this.#given.clock.after(SEND_MS, () => {
      press.giveUp();
      says(broke(action, new Unreached("the daemon gave no answer in time")));
    });
    let stand: Stand;
    let event: string | null = null;
    try {
      event = (await this.#command(press, order)).event;
      stand = { at: "taken" };
    } catch (error) {
      stand = broke(action, error, over?.before);
    }
    cancel();
    says(stand, event);
    return stand.at === "taken";
  }

  /** Follows an answer in the place of another one from `stand` on, and gives whether it is one that is followed: the
   * daemon took it, as `event`, or brought no reply. One that was refused after all is no answer to the item. */
  #follows(item: string, asked: Asked, { before, now, told }: Over, stand: Stand, event: string | null): boolean {
    const key = followedOf(item);
    const held = this.held.value.get(key);
    const known = held?.follows?.answers ?? [];
    const isKnown = known.includes(now);
    if (stand.at !== "taken" && stand.at !== "unknown") {
      if (!isKnown || !isFollowed(held)) return false;
      const answers = known.filter((one) => one !== now);
      if (answers.length > 1) this.#stands(key, { ...held, stand: known.at(-1) === now ? { at: "taken" } : held.stand, follows: { ...held.follows, answers } });
      else this.#drops(key);
      this.#late.waits();
      return false;
    }
    now.event ??= event;
    // What the session goes on by is known already.
    if (isKnown && !isFollowed(held)) return true;
    const answers = isKnown ? known : [...known, ...(known.some((one) => one.event === before.event) ? [] : [before]), now];
    const said: Stand = stand.at === "unknown" ? { at: "unknown", why: `${stand.why} ${MAY_STAND}` } : stand;
    this.#stands(key, {
      ...asked,
      action: "answer",
      stand: answers.at(-1) === now ? said : held!.stand,
      follows: { item, answers, told: told || held?.follows?.told === true, sure: this.#given.clock.now(), wait: AGAIN_MS },
    });
    this.#late.waits();
    return true;
  }

  #command(press: Press, order: Order): Promise<Accepted> {
    const { api } = this.#given;
    switch (order.action) {
      case "stop":
        return api.command(press, "sessions.stop", { session: order.on });
      case "pause":
      case "interrupt":
        return api.command(press, "sessions.interrupt", { session: order.on });
      case "answer":
        return api.command(press, "inbox.answer", { item: order.on }, order.body);
      case "aside":
        return api.command(press, "inbox.defer", { item: order.on }, order.body);
    }
  }

  /** The person read what became of the command on the session or the item, or of the answers to it. What is followed
   * still stands. */
  putAway(on: string): void {
    if (!isFollowed(this.held.value.get(on))) this.#drops(on);
  }

  #drops(on: string): void {
    const held = new Map(this.held.value);
    held.delete(on);
    this.#holds(held);
    if (this.news.value?.on === on) this.news.value = null;
  }

  /** A row of `panel` says what became of the command on a session or an item, until the function given
   * back is called. */
  beside(panel: Place, on: string): () => void {
    const count = (by: number): void => {
      const rows = new Map(this.#rows.value);
      rows.set(`${panel} ${on}`, (rows.get(`${panel} ${on}`) ?? 0) + by);
      this.#rows.value = rows;
    };
    count(1);
    return () => count(-1);
  }

  /** The commands of `panel` that no row of it says any more, by their sessions and items. */
  alone(panel: Place): [string, Held][] {
    return [...this.held.value].filter(([on, held]) => held.panel === panel && (this.#rows.value.get(`${panel} ${held.follows?.item ?? on}`) ?? 0) === 0);
  }

  /** What became of the answers to items of `session` that were given in its conversation, and of putting one aside,
   * where no row says it any more. */
  ofAnswers(session: string): [string, Held][] {
    return this.alone("conversation").filter(([, held]) => !onSession(held) && held.of === session);
  }

  /** What became of the answers to an item that are followed, and of the last command on it. */
  ofItem(item: string): [string, Held][] {
    return [followedOf(item), item].flatMap((on) => {
      const held = this.held.value.get(on);
      return held === undefined ? [] : [[on, held]];
    });
  }

  #stands(on: string, held: Held): void {
    const all = new Map([...this.held.value].filter(([of, one]) => of !== on && !(settled(held) && settled(one))));
    all.set(on, held);
    this.news.value = { on, panel: held.panel, of: onSession(held) ? on : (held.of ?? null), text: `${titleOf(held.action)} ${held.who}: ${wordsOf(held)}` };
    this.#holds(all);
  }

  /** Holds these, and follows the live stream while one of them may still change by itself. */
  #holds(held: ReadonlyMap<string, Held>): void {
    this.held.value = held;
    // The event of the command itself may have come before its answer.
    if ([...held.values()].some((one) => this.#open(one))) this.#follow.begins();
    else this.#follow.ends();
  }

  /** Whether what became of a command may still change by itself. */
  #open(held: Held): boolean {
    return onSession(held) && (held.stand.at === "taken" || held.stand.at === "unknown") && !this.#over.has(held);
  }

  async #look(): Promise<number | null> {
    let until: number | null = null;
    for (const [session, held] of this.held.value) {
      if (!this.#open(held)) continue;
      const since = this.#since.get(held)!;
      const end = since + FOLLOW_MINUTES * 60_000;
      const now = this.#given.clock.now();
      const over = now >= end;
      const view = await sessionOf(this.#given, session);
      // Another command was asked for meanwhile, or the person put this one away.
      if (this.held.value.get(session) !== held) continue;
      if (view !== null) this.#seen.set(held, now);
      if (view === "gone") this.#stands(session, { ...held, stand: { at: "gone" } });
      else if (view?.state === "ended") this.#stands(session, { ...held, stand: { at: "ended" } });
      else if (held.action === "stop" && over) this.#stands(session, { ...held, stand: { at: "still", why: openOf(FOLLOW_MINUTES, this.#lastSaid(held, since)) } });
      else if (view !== null && held.action === "interrupt" && view.state === "idle") this.putAway(session);
      else if (view !== null && held.action !== "stop" && held.stand.at === "taken" && this.#runsAgain(held, view)) this.putAway(session);
      else if (over) this.#over.add(held);
      else if (view === null || held.action === "stop") until = Math.min(until ?? end, end);
    }
    if (![...this.held.value.values()].some((one) => this.#open(one))) this.#follow.ends();
    return until;
  }

  /** How many minutes after a command the daemon last answered about its session, or `null` where it
   * never did. */
  #lastSaid(held: Held, since: number): number | null {
    const seen = this.#seen.get(held);
    return seen === undefined ? null : Math.floor((seen - since) / 60_000);
  }

  /** Whether the session runs again since the pause. The first look may still see the turn that the
   * pause interrupts. */
  #runsAgain(held: Held, view: SessionView): boolean {
    const running = view.state === "running";
    const first = this.#ran.get(held);
    if (first !== undefined && running && (!first.running || first.since !== view.since)) return true;
    this.#ran.set(held, { running, since: view.since });
    return false;
  }
}

/** Under what the answers to an item that are followed are held, beside the last command on it. */
export const followedOf = (item: string): string => `answers to ${item}`;

/** Whether it is not known yet which answer the session goes on by. */
function isFollowed(held: Held | undefined): held is Held & { follows: Followed } {
  return held?.follows !== undefined && (held.stand.at === "taken" || held.stand.at === "unknown");
}

/** Whether the person may put away what is said of a command. */
export const isOver = (held: Held): boolean => held.stand.at !== "sending" && !isFollowed(held);

/** What the page says of a command, with what more is said of it. */
export function wordsOf(held: Held): string {
  return [saidOf(held.action, held.stand), isFollowed(held) && held.follows.told ? TELLS : "", held.note ?? ""].filter((said) => said !== "").join(" ");
}

/** Whether a command acts on a session. */
function onSession(held: Held): boolean {
  return held.action === "stop" || held.action === "pause" || held.action === "interrupt";
}

/** Whether a command is one on an item of the inbox that the daemon took, of which nothing is left to
 * say. */
function settled(held: Held): boolean {
  return !onSession(held) && !isFollowed(held) && (held.stand.at === "taken" || held.stand.at === "arrived");
}

/** The commands of each shell. They outlive the tab, which the person may leave and come back to. */
const OF = new WeakMap<Api, Commands>();

/** The commands of the page under `shell`. */
export function commandsOf(shell: Shell): Commands {
  let commands = OF.get(shell.api);
  if (commands === undefined) OF.set(shell.api, (commands = new Commands(shell)));
  return commands;
}
