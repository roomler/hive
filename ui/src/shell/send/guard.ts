// Whether a press on a control that sends a command was meant for what the control says.
//
// The person decides here what an agent may do, so a press that was meant for something else must
// send nothing. Four things put a control under a press that was meant for another:
//
// - **A page of another site**, which may open the web UI in a tab, by a link or a window (the module
//   doc of `crates/hive/src/daemon/ui.rs`). It asks for a double click, and shows Hive under the
//   pointer between the two, or takes its own window away from above Hive's.
// - **A list that changes**: an item goes, and the next one stands where it stood, or has the focus
//   that it had.
// - **A layer that closes**, as a dialog does at the first click of a double click.
// - **A key that is held** since before the control had the focus, and repeats on it.
//
// So a control takes a press only where, for `QUIET_MS` before the press began,
//
// - the control was drawn and visible, its window was shown and in front, and what it is about stayed
//   the same ([`./Send.vue`], `about`);
// - no control of the page took a press;
// - for the pointer: the control stood at the place of the press. A page that changes all the time
//   may move the control, as long as that place stays inside it. Nothing covered the control at the
//   pointer either, and the pointer did not come into the window right on it, as where another
//   window goes away from above it;
// - for Enter and Space: the page did not move the focus. Tab is the person's, and so is the pointer.
//
// A press begins as the pointer, the finger or the key goes down. What a reader of the screen presses
// for the person comes with none of them, and often with a focus that the reader moved: it counts
// from the click itself, and means the control wherever that stands. A key of the reader that is held
// makes one such click after another, and nothing says that they are one press: so a click that comes
// with no press repeats the one before it, on whatever element of the page that was, where the two are
// less than `QUIET_MS` apart.
//
// The page is looked at as the person sees it: after the browser drew what changed, and as the pointer
// goes down. In between, a list that the page keeps at its end is for a moment where nobody sees it. So
// a change puts the look off to the next frame, but no look waits for more than `FRAMES` of them: a
// page that changes in each frame is looked at all the same. The bound counts frames and not time:
// where the machine is slow, a few changes take as long as many, and a look before the frame would see
// what nobody does.
//
// **What it does not see.** What moves, shows or covers a control with no change of the document, as by
// a style that runs, is seen at the next event of the pointer. A control that is see-through counts as
// visible, so that one that fades in counts from its start. A layer that covered the control counts
// where the pointer was seen over both; a finger has no place before it touches, so a layer that closes by
// itself just before says nothing to it.

import { Press } from "../../api/press.ts";
import type { PageClock } from "../clock.ts";

/** How long a control takes no press after it, or its window, came up: longer than the two clicks of
 * a double click are apart, and than a person takes to see that another thing stands there. */
export const QUIET_MS = 500;

/** How many frames a look waits for at most while the page changes: a tenth of a second at the pace of
 * most screens, in which nobody presses what came and went. */
export const FRAMES = 6;

/** What a guard says of a click that sends nothing. `early` is a press that came too soon, and `held`
 * a key that was held before it could mean the control, or that repeats after it came too soon: of
 * both the person is told that nothing was sent. `again` is a press right after the one that sent a
 * command, as of a double click, and `kept` the repeat of the key that sent it. The clicks of a key
 * that is held, `held` and `kept`, are one press, so what is said of it is said once. */
export type Unmeant = "early" | "held" | "again" | "kept";

/** What a guard reads of a click. */
export type Click = Pick<MouseEvent, "detail" | "clientX" | "clientY">;

/** What a guard asks of its control. */
export type Control = Pick<Element, "getBoundingClientRect" | "contains" | "checkVisibility">;

/** The window of the page. */
type PageWindow = Window & Pick<typeof globalThis, "MutationObserver">;

/** What a press is made with. */
type By = "pointer" | "key";

/** A place in the window. */
type Place = Readonly<{ x: number; y: number }>;

/** Where a control stands in the window, by its edges. */
export type Box = Readonly<Record<"left" | "top" | "right" | "bottom", number>>;

/** A press of the pointer or of a key that presses a button. */
interface Down {
  readonly at: number;
  /** When it went up again, or `null` as long as it is down. The click of a finger comes a moment
   * after it. */
  up: number | null;
  /** Whether it is a key that was held before it could mean the control: it went down before the page
   * heard of it, or before the focus came where it is. */
  held: boolean;
  /** What its first click came to. A key that is held makes more of them. */
  came: "sent" | "refused" | null;
}

/** A click that came with no press, as a reader of the screen makes it. */
interface Bare {
  readonly at: number;
  /** Whether it came right after another one: it is the same press, held. */
  readonly repeats: boolean;
  /** The control that took the first click of the press. */
  sent: Guard | null;
}

const NEVER = Number.NEGATIVE_INFINITY;

const inside = (box: Box, place: Place): boolean => place.x >= box.left && place.x < box.right && place.y >= box.top && place.y < box.bottom;

/** What the person does in one page, as every guard in it needs it. The page is listened to and
 * looked at once, however many controls it has. */
class Page {
  readonly clock: PageClock;
  readonly #guards = new Set<Guard>();
  #stop: (() => void) | null = null;
  /** The last press of each kind. A key that is held beside the pointer says nothing of its press. */
  readonly #down: Record<By, Down | null> = { pointer: null, key: null };
  /** When the page last moved the focus, and not the person. */
  focused = NEVER;
  /** The last press that a control took. */
  took: { at: number; by: Guard } | null = null;
  /** The last click with no press, on whatever element. */
  bare: Bare = { at: NEVER, repeats: false, sent: null };
  /** Where the pointer is, and where it was at the last look. */
  #place: Place | null = null;
  #looked: Place | null = null;
  /** Whether a mouse is in the window. */
  #within = false;

  constructor(clock: PageClock) {
    this.clock = clock;
  }

  /** Watches for `guard` too, until what it gives is called. */
  watch(window: PageWindow, guard: Guard): () => void {
    this.#guards.add(guard);
    this.#stop ??= this.#listen(window);
    // The page is in the middle of a change, so where the others stand is not what the person sees.
    guard.look(null, null, null);
    return () => {
      this.#guards.delete(guard);
      if (this.#guards.size > 0) return;
      this.#stop?.();
      this.#stop = null;
      // What happens until the next control is drawn is not heard.
      this.#down.pointer = this.#down.key = null;
      this.#place = this.#looked = null;
    };
  }

  /** The press that a click by `by` belongs to, or `null` where it came with none. */
  pressOf(by: By): Down | null {
    const down = this.#down[by];
    // A press makes one click, and a key that is held makes one with each repeat.
    if (down === null || down.up === null) return down;
    return down.came === null && this.clock.now() - down.up < QUIET_MS ? down : null;
  }

  /** Looks where each control stands and what covers it. */
  #look(window: PageWindow): void {
    const shows = (place: Place | null): Element | null => (place === null ? null : window.document.elementFromPoint(place.x, place.y));
    const there = shows(this.#looked);
    const over = this.#looked === this.#place ? there : shows(this.#place);
    this.#looked = this.#place;
    for (const guard of this.#guards) guard.look(there, this.#place, over);
  }

  /** The pointer is where `event` says. A mouse that was not in the window came into it right there. */
  #point(event: PointerEvent): void {
    this.#place = { x: event.clientX, y: event.clientY };
    if (event.pointerType !== "mouse") return;
    if (!this.#within) for (const guard of this.#guards) guard.entered(this.#place);
    this.#within = true;
  }

  /** The window came up. A key that went up while another window had the keyboard was not heard. */
  #shown(): void {
    this.#down.key = null;
    for (const guard of this.#guards) guard.renew();
  }

  #press(by: By, held = false): void {
    this.#down[by] = { at: this.clock.now(), up: null, held, came: null };
  }

  #release(by: By): void {
    const down = this.#down[by];
    if (down !== null) down.up ??= this.clock.now();
  }

  /** Hears what happens in `window` before any element of the page does. */
  #listen(window: PageWindow): () => void {
    const watching = new AbortController();
    const { signal } = watching;
    const first = { capture: true, passive: true, signal } as const;
    const root = window.document.documentElement;
    // The first control may be drawn long after the pointer moved.
    this.#within = root.matches(":hover");

    // What the page draws moves what stands after it, and closes what stood above it. A change that
    // comes before the look puts it off, since the browser has yet to draw that one.
    let cancel: (() => void) | null = null;
    // Counts the frames that a look waits for.
    let uncount = (): void => {};
    const calm = (): void => {
      cancel?.();
      cancel = null;
      uncount();
    };
    const look = (): void => {
      calm();
      this.#look(window);
    };
    const count = (frames: number): void => {
      uncount = this.clock.frame(() => (frames === FRAMES ? look() : count(frames + 1)));
    };
    const soon = (): void => {
      const waits = cancel !== null;
      cancel?.();
      cancel = this.clock.frame(look);
      if (!waits) count(1);
    };
    const drawn = new window.MutationObserver(soon);
    drawn.observe(window.document, { subtree: true, childList: true, characterData: true, attributes: true });
    signal.addEventListener("abort", () => {
      drawn.disconnect();
      calm();
    });
    window.addEventListener("scroll", soon, first);
    window.addEventListener("resize", soon, { signal });

    window.addEventListener("focus", () => this.#shown(), { signal });
    window.addEventListener("pageshow", () => this.#shown(), { signal });
    window.document.addEventListener("visibilitychange", () => this.#shown(), { signal });

    const moved = (event: PointerEvent): void => {
      this.#point(event);
      // A move changes nothing that the browser has yet to draw, so it puts off no look.
      if (cancel === null) soon();
    };
    // An engine says that the pointer is over an element also where the pointer stands still.
    window.addEventListener("pointerover", moved, first);
    window.addEventListener("pointermove", moved, first);
    window.addEventListener(
      "pointerdown",
      (event) => {
        this.#point(event);
        this.#look(window);
        this.#press("pointer");
        for (const guard of this.#guards) guard.pressed(this.#place!);
      },
      first,
    );
    for (const up of ["pointerup", "pointercancel"] as const) window.addEventListener(up, () => this.#release("pointer"), first);
    // The root hears of a pointer that leaves the window, and of no other as long as it is not asked
    // for those of the elements in it.
    root.addEventListener("pointerleave", (event) => { if (event.pointerType === "mouse") this.#within = false; }, { signal });

    window.addEventListener(
      "click",
      (event) => {
        if (this.pressOf(event.detail === 0 ? "key" : "pointer") !== null) return;
        const at = this.clock.now();
        const repeats = at - this.bare.at < QUIET_MS;
        this.bare = { at, repeats, sent: repeats ? this.bare.sent : null };
      },
      first,
    );

    // Tab moves the focus as it goes down. Enter and Space are the keys that press a button.
    let leads = false;
    window.addEventListener(
      "keydown",
      (event) => {
        leads = event.key === "Tab";
        if (event.key !== "Enter" && event.key !== " ") return;
        // The repeat of a key that was seen to go down is the same press.
        if (event.repeat && this.#down.key?.up === null) return;
        this.#press("key", event.repeat);
      },
      first,
    );
    window.addEventListener(
      "keyup",
      () => {
        leads = false;
        this.#release("key");
      },
      first,
    );
    window.addEventListener(
      "blur",
      () => {
        leads = false;
        this.#down.key = null;
      },
      { signal },
    );
    window.addEventListener(
      "focusin",
      () => {
        const { key, pointer } = this.#down;
        // A key that is down went down on another element, and only repeats on this one.
        if (key !== null && key.up === null) key.held = true;
        this.focused = leads || (pointer !== null && pointer.up === null) ? NEVER : this.clock.now();
      },
      first,
    );
    return () => watching.abort();
  }
}

/** The page of each clock: a page has one of each. */
const PAGES = new WeakMap<PageClock, Page>();

function pageOf(clock: PageClock): Page {
  const page = PAGES.get(clock) ?? new Page(clock);
  PAGES.set(clock, page);
  return page;
}

/** The guard of one control. */
export class Guard {
  readonly #page: Page;
  #control: Control | null = null;
  /** When the control came to be what it is, in a window that is shown. */
  #since: number;
  /** Where the control stands, and where it stood before, each until when. */
  #box: Box | null = null;
  #stood: { box: Box; until: number }[] = [];
  /** Whether something covers the control at the pointer. */
  #covered = false;
  /** When the control last came to be under the pointer with no move of the pointer in the page: what
   * covered it went away, or the pointer came into the window. */
  #bared = NEVER;
  /** Whether the last press of the pointer went down where the control had stood for long enough. */
  #steady = false;
  /** Whether the control was visible at the last look. */
  #visible = true;
  /** Hears where the control stands, each time that this is another place. */
  #stands: (box: Box) => void = () => {};

  constructor(clock: PageClock) {
    this.#page = pageOf(clock);
    this.#since = clock.now();
  }

  /** Watches `control` in `window` until what it gives is called, and says to `stands` where it stands,
   * now and as it moves. */
  watch(window: PageWindow, control: Control, stands: (box: Box) => void = () => {}): () => void {
    this.#control = control;
    this.#stands = stands;
    return this.#page.watch(window, this);
  }

  /** The control, or its window, came up, or is about something else now. */
  renew(): void {
    this.#since = this.#page.clock.now();
  }

  /** Looks where the control stands and whether it is covered. `there` is what the page shows now
   * where the pointer was at the last look, and `over` what it shows at `place`, where it is now. */
  look(there: Element | null, place: Place | null, over: Element | null): void {
    const now = this.#page.clock.now();
    const { left, top, right, bottom } = this.#control!.getBoundingClientRect();
    const last = this.#box;
    this.#stood = this.#stood.filter((stood) => now - stood.until < QUIET_MS);
    if (last === null || last.left !== left || last.top !== top || last.right !== right || last.bottom !== bottom) {
      if (last !== null) this.#stood.push({ box: last, until: now });
      this.#box = { left, top, right, bottom };
      this.#stands(this.#box);
    }
    // A control that a style hid comes up as one that is drawn does.
    const visible = this.#control!.checkVisibility({ visibilityProperty: true });
    if (visible && !this.#visible) this.renew();
    this.#visible = visible;
    // A pointer that moves out from under what covers the control moved by the person's hand.
    if (this.#covered && !this.#under(there)) this.#bared = now;
    this.#covered = place !== null && inside(this.#box!, place) && this.#under(over);
  }

  /** Whether `element` covers the control. What the control stands in shows at its round corners, and
   * covers nothing of it. */
  #under(element: Element | null): boolean {
    return element !== null && !this.#control!.contains(element) && !element.contains(this.#control as Element);
  }

  /** The pointer came into the window at `place`. */
  entered(place: Place): void {
    if (inside(this.#box!, place)) this.#bared = this.#page.clock.now();
  }

  /** The pointer went down at `place`. */
  pressed(place: Place): void {
    const now = this.#page.clock.now();
    const stood = [this.#box!, ...this.#stood.filter(({ until }) => now - until < QUIET_MS).map(({ box }) => box)];
    this.#steady = now - this.#bared >= QUIET_MS && stood.every((box) => inside(box, place));
  }

  /** Judges a click on the control, which is about `about`: the press of the person, for one command,
   * or why it is none. */
  take(click: Click, about: string): Press | Unmeant {
    const page = this.#page;
    // The click of a key, and that of a reader of the screen, counts no clicks.
    const by = click.detail === 0 ? "key" : "pointer";
    const down = page.pressOf(by);
    const { took } = page;
    if (down !== null && (down.came !== null || down.held)) return down.came === "sent" && took?.by === this ? "kept" : "held";
    if (down === null && page.bare.repeats) return page.bare.sent === this ? "again" : "early";
    const at = down?.at ?? page.clock.now();
    const early = (): boolean => {
      if (at - this.#since < QUIET_MS) return true;
      if (by === "key") return down !== null && at - page.focused < QUIET_MS;
      if (down === null) this.pressed({ x: click.clientX, y: click.clientY });
      return !this.#steady;
    };
    const after = took !== null && at - took.at < QUIET_MS;
    if (after || early()) {
      if (down !== null) down.came = "refused";
      return after && took.by === this ? "again" : "early";
    }
    if (down !== null) down.came = "sent";
    else page.bare.sent = this;
    page.took = { at: page.clock.now(), by: this };
    return new Press(about);
  }
}
