// Which lines of the texts of a dialog the person has had in sight. A line counts once the whole of it
// rested inside every box that clips it and inside the window: it was drawn, and stood still for a
// moment. What only flew past, as where one key scrolls to the end, does not count. A page that is zoomed
// in the engine has a smaller window, and one that is zoomed by two fingers shows a part of its window:
// the line has to lie in that part.

import type { PageClock } from "../../../shell/clock.ts";

/** How long a line has to rest in sight, in milliseconds. */
export const RESTS_MS = 250;

/** A side of a text and of what clips it. */
interface Box {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

/** The lines of a text that rested in sight, of `count`, at the size that it had then. */
interface Seen {
  width: number;
  height: number;
  count: number;
  lines: Set<number>;
}

/** The lines, by their places from 0, of a text that is `text` and has `count` lines, that lie inside
 * `sight`. A half pixel of a rounded edge is no line. */
export function inside(text: Box, count: number, sight: Box): number[] {
  if (text.left < sight.left - 1 || text.right > sight.right + 1) return [];
  const each = (text.bottom - text.top) / count;
  return Array.from({ length: count }, (_, line) => line).filter((line) => text.top + line * each >= sight.top - 1 && text.top + (line + 1) * each <= sight.bottom + 1);
}

/** What of the page may be seen where a text stands, and the most that a scroll may show of it at once. */
interface View extends Box {
  width: number;
  height: number;
}

/** What of the page may be seen where `text` stands: the part that no box around it clips, and that the
 * window shows. */
function sightOf(text: Element): View {
  const view = window.visualViewport;
  const sight: Box = view === null
    ? { top: 0, left: 0, bottom: window.innerHeight, right: window.innerWidth }
    : { top: view.offsetTop, left: view.offsetLeft, bottom: view.offsetTop + view.height, right: view.offsetLeft + view.width };
  let [width, height] = [sight.right - sight.left, sight.bottom - sight.top];
  for (let around = text.parentElement; around !== null; around = around.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(around);
    if (overflowX !== "visible" || overflowY !== "visible") {
      const box = around.getBoundingClientRect();
      const [top, left] = [box.top + around.clientTop, box.left + around.clientLeft];
      sight.top = Math.max(sight.top, top);
      sight.left = Math.max(sight.left, left);
      sight.bottom = Math.min(sight.bottom, top + around.clientHeight);
      sight.right = Math.min(sight.right, left + around.clientWidth);
      width = Math.min(width, around.clientWidth);
      height = Math.min(height, around.clientHeight);
    }
    // A dialog over the page is clipped by nothing around it.
    if (around instanceof HTMLDialogElement) break;
  }
  return { ...sight, width, height };
}

/** How many lines a text has, by the height of a line of its font. */
function linesOf(text: Element, height: number): number {
  const style = getComputedStyle(text);
  const line = Number.parseFloat(style.lineHeight) || 1.2 * Number.parseFloat(style.fontSize);
  return Math.max(1, Math.round(height / line));
}

/** Where the first line of a text lies that did not rest in sight yet: `wide` is a line that no place of
 * the page shows whole, and `here` one that is in sight and has to rest there. */
export type Lies = "above" | "below" | "beside" | "wide" | "here";

/** Where a text stands, and which of its lines are in sight there. */
interface Stands {
  text: Element;
  box: DOMRect;
  lines: number[];
}

/** Which lines of the texts rested in sight. */
export class Sight {
  readonly #clock: PageClock;
  readonly #texts: () => readonly Element[];
  readonly #told: () => void;
  #seen = new Map<Element, Seen>();
  #stop: (() => void) | null = null;

  /** `texts` gives the texts that are read, and `told` runs as more or fewer lines count. */
  constructor(clock: PageClock, texts: () => readonly Element[], told: () => void) {
    this.#clock = clock;
    this.#texts = texts;
    this.#told = told;
  }

  /** Nothing was in sight yet, as after a new size of the window. */
  forgets(): void {
    this.#seen = new Map();
  }

  /** Something moved, so that what is in sight begins its rest: the lines count that the next drawing
   * shows and that stay where they are for `RESTS_MS`. */
  look(): void {
    this.ends();
    this.#told();
    this.#stop = this.#clock.frame(() => {
      const before = this.#stands();
      this.#stop = this.#clock.after(RESTS_MS, () => this.#counts(before));
    });
  }

  /** Nothing is read any more. */
  ends(): void {
    this.#stop?.();
    this.#stop = null;
  }

  /** Where the first line of `text` lies that did not rest in sight yet, or `null` where each did. */
  unseen(text: Element): Lies | null {
    const box = text.getBoundingClientRect();
    const { lines, count } = this.#of(text, box);
    if (lines.size === count) return null;
    const sight = sightOf(text);
    const each = box.height / count;
    if (box.width > sight.width + 2 || each > sight.height + 2) return "wide";
    const first = Array.from({ length: count }, (_, line) => line).find((line) => !lines.has(line))!;
    if (box.top + first * each < sight.top - 1) return "above";
    if (box.top + (first + 1) * each > sight.bottom + 1) return "below";
    return box.left < sight.left - 1 || box.right > sight.right + 1 ? "beside" : "here";
  }

  #stands(): Stands[] {
    return this.#texts().map((text) => {
      const box = text.getBoundingClientRect();
      return { text, box, lines: inside(box, this.#of(text, box).count, sightOf(text)) };
    });
  }

  /** Counts the lines that were in sight before and are now, or lets them rest anew where a text moved. */
  #counts(before: readonly Stands[]): void {
    const now = this.#stands();
    const still = (one: Stands, was: Stands | undefined): boolean =>
      was !== undefined && was.text === one.text && (["top", "left", "width", "height"] as const).every((side) => Math.abs(was.box[side] - one.box[side]) <= 1);
    if (now.length !== before.length || !now.every((one, place) => still(one, before[place]))) {
      this.look();
      return;
    }
    this.#stop = null;
    now.forEach(({ text, box, lines }, place) => {
      for (const line of lines) if (before[place]!.lines.includes(line)) this.#of(text, box).lines.add(line);
    });
    this.#told();
  }

  /** What rested in sight of a text of this size. One that has another size than before is read anew,
   * since its lines stand elsewhere. */
  #of(text: Element, { width, height }: DOMRect): Seen {
    let seen = this.#seen.get(text);
    if (seen === undefined || Math.abs(seen.width - width) > 1 || Math.abs(seen.height - height) > 1) {
      seen = { width, height, count: linesOf(text, height), lines: new Set() };
      this.#seen.set(text, seen);
    }
    return seen;
  }
}
