// The items of a conversation that the page holds, in the order of the file, each once by its id.
//
// An item that comes again takes the place of the one of its id, where that one stood: the server may know
// it better by then, as a line that it could not read before, or a word that was put into the vault since.
// Such items come in a frame of their own (`again`). One among them that is not held, as the second of a line
// that gave one item before, stands after the one before it in that frame. Where that one is not held
// either, the line is older than what is held, and its page gives it.
//
// Each has a number: the first page starts at 0, what comes after it counts up, and what is older counts
// down from -1. So a place in the list stays the same while lines come on both ends. An item that comes
// between two others alone moves those after it on by one, and `inserted` says so. A line that comes costs the work of that line alone, however many are held.

import type { Shown, TranscriptItem } from "../../api/generated.ts";

export class Held {
  /** The items held, oldest first. Item `n` stands at `n - first`. */
  #items: TranscriptItem[] = [];
  /** The number of each item, by its id. */
  #numbers = new Map<string, number>();
  /** The tool of each call, by the harness's id of the call, which its result names. It stays after its call
   * was dropped, until the result is dropped as well. */
  #tools = new Map<string, Shown>();
  #first = 0;
  #epoch = 0;
  #inserted: number[] = [];

  /** The number of the oldest item. */
  get first(): number {
    return this.#first;
  }

  /** The number after that of the newest item. */
  get end(): number {
    return this.#first + this.#items.length;
  }

  /** How often everything was dropped: numbers of another epoch name other items. */
  get epoch(): number {
    return this.#epoch;
  }

  has(id: string): boolean {
    return this.#numbers.has(id);
  }

  /** The item of a number that is held. */
  at(n: number): TranscriptItem {
    return this.#items[n - this.#first]!;
  }

  /** The tool of the call of a result, where that call is held. */
  toolOf(item: TranscriptItem): Shown | null {
    const { content } = item;
    return content.kind === "result" && content.call != null ? (this.#tools.get(content.call) ?? null) : null;
  }

  /** Adds what follows, puts what comes again in its place, and gives how many were added. */
  append(items: readonly TranscriptItem[]): number {
    const before = this.end;
    for (const item of items) {
      if (this.#again(item)) continue;
      this.#numbers.set(item.id, this.end);
      this.#items.push(item);
      this.#names(item);
    }
    return this.end - before;
  }

  /** Takes the items of a frame of what comes again. */
  again(items: readonly TranscriptItem[]): void {
    let before: number | undefined;
    for (const item of items) {
      if (!this.#again(item) && before !== undefined) this.#insert(before + 1, item);
      before = this.#numbers.get(item.id);
    }
  }

  /** The number that each item had which came between two others since this was asked last, in the order in
   * which they came. */
  inserted(): number[] {
    const inserted = this.#inserted;
    this.#inserted = [];
    return inserted;
  }

  /** Adds what stands before, in the order of the file. An item that is held stays as it is: the page may
   * have been asked for before the item came again. */
  prepend(items: readonly TranscriptItem[]): void {
    const fresh = items.filter((item) => !this.#numbers.has(item.id));
    this.#items = [...fresh, ...this.#items];
    this.#first -= fresh.length;
    for (const [n, item] of fresh.entries()) {
      this.#numbers.set(item.id, this.#first + n);
      this.#names(item);
    }
  }

  /** Drops the items before the number `first`. Those after it keep their numbers. */
  drop(first: number): void {
    for (const item of this.#items.splice(0, first - this.#first)) {
      this.#numbers.delete(item.id);
      const { content } = item;
      if (content.kind === "result" && content.call != null) this.#tools.delete(content.call);
    }
    this.#first = first;
  }

  /** The number of an item, or `undefined` where it is not held. */
  numberOf(id: string): number | undefined {
    return this.#numbers.get(id);
  }

  /** Drops everything. */
  clear(): void {
    this.#items = [];
    this.#numbers.clear();
    this.#tools.clear();
    this.#first = 0;
    this.#inserted = [];
    this.#epoch += 1;
  }

  #insert(number: number, item: TranscriptItem): void {
    this.#items.splice(number - this.#first, 0, item);
    for (let n = number; n < this.end; n += 1) this.#numbers.set(this.at(n).id, n);
    this.#names(item);
    this.#inserted.push(number);
  }

  /** Puts an item in the place of the one of its id, where one is held, and gives whether one is. */
  #again(item: TranscriptItem): boolean {
    const number = this.#numbers.get(item.id);
    if (number === undefined) return false;
    const { content } = this.at(number);
    if (content.kind === "call" && content.call != null) this.#tools.delete(content.call);
    this.#items[number - this.#first] = item;
    this.#names(item);
    return true;
  }

  /** Keeps the name of the tool of a call. */
  #names({ content }: TranscriptItem): void {
    if (content.kind === "call" && content.call != null) this.#tools.set(content.call, content.tool);
  }
}
