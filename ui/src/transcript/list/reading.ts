// Where the person reads in a conversation, and which of its rows are drawn for it.
//
// The page itself scrolls, so its own keys and the wheel move through the conversation, but for the two that go
// to its start and its end (`./keys.ts`). Only the rows within a window's height of the window are drawn, and the room of the others
// is kept by their heights (`./heights.ts`).
//
// - **At the end it follows.** While the end of the page is in sight, a line that comes moves the page on to
//   the new end. The first move up that leaves it stops that, and a move that reaches it begins it again. So no
//   line ever pulls a person down who has begun to scroll up. Where the page gets lower and its end comes up to
//   the person, they reached nothing: they are back at their place once the page is as high as before, and the
//   end is followed again only where a line comes while it is still in sight (`Reading.#lowered`).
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
// browser can be (`Reading.scrolled`). The end is followed on then.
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
  /** How many rows came at the end since the page last followed it. */
  below = 0;
  drawn: Drawn = { from: 0, to: 0 };
  /** The row at the top of the window, and how far below its start the window starts. */
  #at = { row: 0, into: 0 };
  /** Where the page stood when it was looked at last. */
  #last = 0;
  /** Where the list started then and how far down the page went, both from the top of the page, the height of the
   * window, and how much of the page stood outside the list. The rest of the page is the list. */
  #shape = { start: 0, end: 0, height: 0, outside: 0 };
  /** Whether the end is in sight because the page got lower outside the list, and not because the person went there.
   * Their place is kept meanwhile. */
  #lowered = false;
  /** Where the person jumped to, while a glide that began before may still run. */
  #held: "start" | "end" | null = null;

  constructor(heights = new Heights()) {
    this.heights = heights;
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
    if (more > 0 && this.#lowered) this.toEnd();
    if (!this.follows) this.below += more;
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
    const y = port.scrolled();
    const [last, moved] = [this.#last, Math.abs(y - this.#last) >= 1];
    const itself = this.#looks(port, changed);
    if (this.follows && !hand && y < last && last - y <= itself && port.below() > NEAR) {
      this.settle(port);
      return false;
    }
    this.#last = y;
    if (moved) {
      if (port.below() > NEAR) this.follows &&= y >= last;
      else if (!this.#lowered) this.follows = true;
      if (this.follows) this.below = 0;
      if (!this.#lowered) this.#keep(port);
    }
    this.look(port);
    return moved;
  }

  /** Chooses the rows that are drawn, for where the window stands now. */
  look(port: Port): void {
    if (this.heights.end === this.heights.first) {
      this.drawn = { from: this.heights.first, to: this.heights.first };
      return;
    }
    const height = port.height();
    // Where the page follows, its end is where it will stand, wherever it stands before the move.
    const top = this.follows ? Math.max(0, this.heights.top(this.heights.end) - height) : -port.start();
    this.drawn = { from: this.heights.rowAt(top - height), to: this.heights.rowAt(top + 2 * height) + 1 };
  }

  /** Moves the page to where the person reads, after the rows were drawn or changed their heights. */
  settle(port: Port): void {
    const atStart = this.#held === "start" || this.#atTop(port);
    const wanted = this.follows ? port.scrolled() + port.below() : atStart ? 0 : port.scrolled() + port.start() + this.#place();
    if (Math.abs(wanted - port.scrolled()) >= 1) port.to(wanted);
    this.#looks(port);
    this.#last = port.scrolled();
    if (atStart) this.#keep(port);
    // A page whose end is in sight has nothing below it to be pulled to. Whether it is in sight is known only
    // once the rows down to the end were measured: before that they may be taken to be lower than they are.
    if (port.below() <= NEAR && !this.#lowered && this.drawn.to === this.heights.end) this.toEnd();
    this.look(port);
  }

  /** Goes to the start of the page or to its end, and stays there until the person moves again. */
  jump(port: Port, place: "start" | "end"): void {
    this.#held = place;
    this.#lowered = false;
    port.to(place === "start" ? 0 : port.scrolled() + port.below());
    this.#last = port.scrolled();
    this.follows = place === "end" || port.below() <= NEAR;
    if (this.follows) this.below = 0;
    this.#keep(port);
    this.look(port);
  }

  /** The person moves the page again, or a glide that began before the jump is over. */
  freed(): void {
    this.#held = null;
  }

  /** Goes to the end, and follows it. */
  toEnd(): void {
    this.follows = true;
    this.#lowered = false;
    this.below = 0;
  }

  /** Stays where the window stands now, as for a text at the end that the person opens to read. */
  stay(port: Port): void {
    this.follows = false;
    this.#lowered = false;
    this.#keep(port);
  }

  /** Goes to the start of a row, where it starts above the window: as one that was folded. */
  toRow(row: number): void {
    if (this.#at.row === row && this.#at.into > 0) this.#at = { row, into: 0 };
  }

  /** Whether the page stands at its very top, over the first row, and no row came before that one. */
  #atTop(port: Port): boolean {
    return port.scrolled() <= 0 && this.#at.into < 0 && this.#at.row === this.heights.first;
  }

  /** The place of the person, from the start of the list. The window may start above the list. */
  #place(): number {
    const { row, into } = this.#at;
    return this.heights.top(row) + (into < 0 ? into : Math.min(into, Math.max(0, this.heights.height(row) - 1)));
  }

  /** Takes the shape of the page, and whether its end came up to a person who stands above it. Gives how far the
   * browser may have moved the page up by itself since it was looked at last. It does so only where the end of the
   * page came nearer than the page stands: not at all where the shape is the same and nothing `changed` since, and
   * else by no more than what stood outside the list, all of which may have gone, and what the window grew by. The
   * rows of the list are no part of it: they are measured in the turn in which they are drawn, and the place that
   * the browser gives the page then is taken there (`settle`). */
  #looks(port: Port, changed = false): number {
    const [before, height] = [this.#shape, port.height()];
    const [start, end] = [port.scrolled() + port.start(), port.scrolled() + port.below()];
    const rows = this.heights.top(this.heights.end);
    if (port.below() > NEAR || port.scrolled() > this.#last) this.#lowered = false;
    else if (!this.follows && end <= before.end - 1 && Math.abs(before.end + before.height - before.outside - rows) < 1) this.#lowered = true;
    this.#shape = { start, end, height, outside: end + height - rows };
    const same = !changed && Math.abs(start - before.start) < 1 && Math.abs(end - before.end) < 1;
    return same ? 0 : before.outside + Math.max(0, height - before.height);
  }

  #keep(port: Port): void {
    if (this.heights.end === this.heights.first) return;
    const y = -port.start();
    const row = this.heights.rowAt(y);
    this.#at = { row, into: y - this.heights.top(row) };
  }
}
