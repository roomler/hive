// A process whose time a test of the kit moves by hand, for the bound of a flow (`./bound.ts`).

import type { Machine } from "./bound.ts";

export class Hand implements Machine {
  #now = 0;
  readonly #timers = new Set<{ at: number; act: () => void }>();
  /** What was said, in its order. */
  readonly said: string[] = [];
  /** How often the process was ended. */
  ended = 0;

  in(ms: number, act: () => void): () => void {
    const timer = { at: this.#now + ms, act };
    this.#timers.add(timer);
    return () => void this.#timers.delete(timer);
  }
  now(): number {
    return this.#now;
  }
  tells(): void {}
  say(what: string): void {
    this.said.push(what);
  }
  end(): void {
    this.ended += 1;
  }
  passes(ms: number): void {
    this.#now += ms;
    for (const timer of [...this.#timers]) {
      if (timer.at > this.#now) continue;
      this.#timers.delete(timer);
      timer.act();
    }
  }
}
