// Where the person reads in a conversation, and which of its rows are drawn for it.
//
// The page itself scrolls, so its own keys and the wheel move through the conversation, but for the two that go
// to its start and its end (`./keys.ts`). Only the rows within a window's height of the window are drawn, and the room of the others
// is kept by their heights (`./heights.ts`).
//
// - **At the end it follows.** While the end of the page is in sight, a line that comes moves the page on to
//   the new end. The first move up that leaves it stops that, and a move that reaches it begins it again. So no
//   line ever pulls a person down who has begun to scroll up. Up to two pixels above the end is the end (`NEAR`):
//   a person there is followed once the page grows, and is left where they are until then. From
//   three pixels on they are above it, and nothing pulls them down.
// - **An end that comes up to a person is not one that they went to.** Where the page gets lower, by what stands
//   under the list, by the window or by a row, they are back at their place once it is as high as before, at once
//   or in parts. Nothing is said to be below them while the end is in sight. It is followed again only where a line
//   comes meanwhile, or where they turn down there with the wheel or a finger, which moves nothing (`Reading.down`).
//   Where they moved down themselves, or opened or folded a text, and the end is in sight once the rows there are
//   measured, they are at the end (`Reading.#goes`).
// - **Steps of less than a pixel add up.** A browser may glide in such steps, the last ones to the end and the
//   first ones from it above all. Each is measured from where the last move ended, not from the step before.
// - **Elsewhere it stands still.** The row at the top of the window, and how far into it the window
//   starts, is the place of the person. Whatever comes above or below it, and whatever turns out higher
//   than it was taken to be, the page is moved so that this row stays where it was.
// - **At the very top it stays at the top.** A person there reads what stands over the list. A line that comes
//   there, as the title of the session, whose answer comes when it comes, pushes the list down, and hides nothing
//   above the window. Older rows still come above the row in sight, and leave it where it was.
//
// - **A jump holds.** A key or the button goes to the start or the end at once, while a glide of the browser may
//   still run from the key before, which nothing here can stop. So a step that leads away from there is not
//   the person's, and is taken back before it is drawn, until the person moves again (`freed`). Lines that were
//   asked for before a jump to the start and come after it leave the page at the start as well.
//
// A move of the page that this module made brings an event of the scroll as well, which is told from the
// person's by the place that it set. The browser moves the page too: up, where a line under the list goes and
// the page is lower than it stands. Where a line over the list comes before the event of that move, the end is
// out of sight and the move looks like the person's. It is the page's own where the page has another shape
// than when it was looked at last, the person touched nothing, and the move is no longer than one of the
// browser can be (`Reading.scrolled`). The end is followed on then. A browser would also move the page down
// with a row or with the edge of its window, so that what it shows stays in sight. Such a move brings the event of a
// scroll and no more, as the person's may, so the page switches it off (`../Conversation.vue`).
//
// A page may be lower for a moment and as high as before at the next look, which then finds the same shape on a
// page that the browser moved. A browser may lay the page out between two frames, and tells nobody of that shape.
// So the page is looked at after each change of what stands outside the list, before the browser may lay it out
// again, and that look knows that something changed. At any other look the same shape says that nothing did.
// What changes the layout and not the document brings no such look: a style of the head or of the root, the height
// of a text field by its content, the window alone. None is known to make the page lower and high again in a frame.

import { Heights } from "./heights.ts";

/** What the reading needs of the window. All in pixels. */
export interface Port {
  /** How far the page is scrolled down. */
  scrolled(): number;
  /** How much of the page lies below the window. */
  below(): number;
  /** The height of the window. */
  height(): number;
  /** Where the list starts, from the top of the window: negative once it was scrolled past. */
  start(): number;
  /** Scrolls to `y`, at once. */
  to(y: number): void;
}

/** The rows that are drawn: from the number `from` to before `to`. */
export interface Drawn {
  from: number;
  to: number;
}

/** How near to the end, in pixels, counts as the end. A page may end at a part of a pixel. */
const NEAR = 2;

export class Reading {
  readonly heights: Heights;
  /** Whether the page follows the end of the conversation. */
  follows = true;
  drawn: Drawn = { from: 0, to: 0 };
  /** The row at the top of the window, and how far below its start the window starts. `top`: whether that is the very
   * top of the page. */
  #at = { row: 0, into: 0, top: false };
  /** How many rows came at the end since the page last followed it. */
  #came = 0;
  /** Where the next move of the person is measured from: where the page stood when they or the list moved it last, and
   * for a person who came to the end, the end. Where the end comes up over that, the browser moves the page up with it. */
  #last = 0;
  /** Where the list started then and how far down the page went, both from the top of the page, the height of the
   * window, and how much of the page stood outside the list. The rest of the page is the list. */
  #shape = { start: 0, end: 0, height: 0, outside: 0 };
  /** Whether the end was in sight at the last look, with the rows down to it measured. */
  #sight = false;
  /** Whether the person moved down to rows that are not measured yet, or opened or folded one. Whether that led them
   * to the end is known once the rows are measured. */
  #goes = false;
  /** Where the person jumped to, while a glide that began before may still run. */
  #held: "start" | "end" | null = null;

  constructor(heights = new Heights()) {
    this.heights = heights;
  }

  /** How many rows came at the end since the page last followed it: none where the end is in sight. */
  get below(): number {
    return this.#sight ? 0 : this.#came;
  }

  /** Begins at the end of `count` rows from the number `first`. */
  begin(first: number, count: number): void {
    this.heights.begin(first, count);
    this.toEnd();
  }

  /** Takes the rows that came: those before the first and those after the last. Rows before `first` are held no
   * more: they go only while the page follows the end, so none of them is where the person reads. */
  grew(first: number, end: number): void {
    if (first > this.heights.first) this.heights.drop(first);
    this.heights.prepend(this.heights.first - first);
    const more = end - this.heights.end;
    this.heights.append(more);
    if (more > 0 && this.#sight) this.toEnd();
    if (!this.follows) this.#came += more;
  }

  /** Takes a row that came between two others, with the number `row`. The person stays at the row where they were. */
  inserted(row: number): void {
    this.heights.insert(row);
    if (row <= this.#at.row) this.#at = { ...this.#at, row: this.#at.row + 1 };
  }

  /** The page was scrolled, or its window changed. Gives whether the person moved it. `hand`: whether they
   * used a moment ago what a page is moved with. A browser may say nothing of a drag of the bar, so a move
   * without it is theirs as well where the page kept its shape. `changed`: whether something outside the list
   * changed since the page was looked at last, so that it may have had another shape between. A move of the person
   * without a hand is taken back then, each time that such a change comes before the event of the move, where it is
   * no longer than one of the browser can be. */
  scrolled(port: Port, hand: boolean, changed = false): boolean {
    // The last step of a glide may be a part of a pixel, and it is taken back as well.
    if (this.#held !== null && port.scrolled() !== this.#last) {
      this.jump(port, this.#held);
      return true;
    }
    const itself = this.#looks(port, changed);
    const by = port.scrolled() - this.#last;
    if (this.follows && !hand && by < 0 && -by <= itself && port.below() > NEAR) {
      this.settle(port);
      return false;
    }
    // Who is at the end leaves it by a move up alone, and by as much as does not count as the end any more, however much
    // the page grew meanwhile.
    const moved = this.follows ? by < -NEAR : Math.abs(by) >= 1;
    if (moved) {
      this.follows = false;
      this.#keep(port);
      if (by > 0 && port.below() <= NEAR) this.#reached(port);
    }
    const others = this.look(port);
    if (moved) this.#goes = by > 0 && others;
    return moved;
  }

  /** Chooses the rows that are drawn, for where the window stands now. Gives whether they are others than before. */
  look(port: Port): boolean {
    const before = this.drawn;
    if (this.heights.end === this.heights.first) {
      this.drawn = { from: this.heights.first, to: this.heights.first };
      return true;
    }
    const height = port.height();
    // Where the page follows, its end is where it will stand, wherever it stands before the move.
    const top = this.follows ? Math.max(0, this.heights.top(this.heights.end) - height) : -port.start();
    this.drawn = { from: this.heights.rowAt(top - height), to: this.heights.rowAt(top + 2 * height) + 1 };
    return this.drawn.from !== before.from || this.drawn.to !== before.to;
  }

  /** Moves the page to where the person reads, after the rows were drawn or changed their heights. */
  settle(port: Port): void {
    const atStart = this.#held === "start" || this.#atTop;
    const wanted = this.follows ? port.scrolled() + port.below() : atStart ? 0 : port.scrolled() + port.start() + this.#place();
    // The page goes to an end that moved by a pixel or more. Where the end did not move, the page is left alone as near
    // to it as counts as the end, so that no glide away from it is broken off.
    if (this.follows ? wanted >= this.#last + 1 || port.below() > NEAR : Math.abs(wanted - port.scrolled()) >= 1) {
      port.to(wanted);
      this.#last = port.scrolled();
    }
    this.#looks(port);
    if (atStart && !this.follows) this.#keep(port, 0);
    if (this.#goes && this.#sight) this.#reached(port);
    const others = this.look(port);
    this.#goes &&= others;
  }

  /** Goes to the start of the page or to its end, and stays there until the person moves again. */
  jump(port: Port, place: "start" | "end"): void {
    this.#held = place;
    port.to(place === "start" ? 0 : port.scrolled() + port.below());
    this.follows = place === "end" || port.below() <= NEAR;
    if (this.follows) this.#came = 0;
    this.#keep(port);
    this.look(port);
  }

  /** The person turns down. Where the end is in sight that moves nothing, and they are at the end all the same. */
  down(port: Port): void {
    if (!this.follows && port.below() <= NEAR) this.#reached(port);
  }

  /** The person moves the page again, or a glide that began before the jump is over. */
  freed(): void {
    this.#held = null;
  }

  /** Goes to the end, and follows it. */
  toEnd(): void {
    this.follows = true;
    this.#came = 0;
  }

  /** Stays where the window stands now, as for a text at the end that the person opens to read. */
  stay(port: Port): void {
    this.follows = false;
    this.#goes = true;
    this.#keep(port);
  }

  /** Goes to the start of a row, where it starts above the window: as one that was folded. */
  toRow(row: number): void {
    this.#goes = true;
    if (this.#at.row === row && this.#at.into > 0) this.#at.into = 0;
  }

  /** The person came to the end by themselves, or as near as counts as the end. */
  #reached(port: Port): void {
    this.toEnd();
    this.#last = port.scrolled() + port.below();
  }

  /** Whether the person is at the very top of the page, over the first row, and no row came before that one. */
  get #atTop(): boolean {
    return this.#at.top && this.#at.row === this.heights.first;
  }

  /** The place of the person, from the start of the list. The window may start above the list. */
  #place(): number {
    const { row, into } = this.#at;
    return this.heights.top(row) + (into < 0 ? into : Math.min(into, Math.max(0, this.heights.height(row) - 1)));
  }

  /** Takes the shape of the page, and whether its end is in sight. Gives how far the browser may have moved the page up
   * by itself since it was looked at last. It does so only where the end of the page came nearer than the page stands:
   * not at all where the shape is the same and nothing `changed` since, and else by no more than what stood outside the
   * list, all of which may have gone, and what the window grew by. The rows of the list are no part of it: they are
   * measured in the turn in which they are drawn, and the place that the browser gives the page then is taken there
   * (`settle`). */
  #looks(port: Port, changed = false): number {
    const [before, height] = [this.#shape, port.height()];
    const [start, end] = [port.scrolled() + port.start(), port.scrolled() + port.below()];
    const rows = this.heights.top(this.heights.end);
    this.#sight = port.below() <= NEAR && this.drawn.to === this.heights.end;
    this.#last = Math.min(this.#last, end);
    this.#shape = { start, end, height, outside: end + height - rows };
    const same = !changed && Math.abs(start - before.start) < 1 && Math.abs(end - before.end) < 1;
    return same ? 0 : before.outside + Math.max(0, height - before.height);
  }

  /** Takes the place of a person who has the page at `y`: less than a pixel from its top is the top. */
  #keep(port: Port, y = port.scrolled()): void {
    this.#last = y;
    if (this.heights.end === this.heights.first) return;
    const into = y - port.scrolled() - port.start();
    const row = this.heights.rowAt(into);
    this.#at = { row, into: into - this.heights.top(row), top: y < 1 && into < 0 };
  }
}
