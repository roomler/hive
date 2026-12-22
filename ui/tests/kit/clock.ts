// A clock of the page that a test moves by hand: `now` reads what the test set, and a timer runs
// when the test moves the clock past it, in the order of their times. A frame is drawn as the clock
// moves, by any time and by none. Its wall clock moves with it, and alone where the test lets the
// system sleep.

import type { PageClock } from "../../src/shell/clock.ts";

export class HandClock implements PageClock {
  #now = 0;
  #wall = 0;
  #timers: { at: number; run: () => void; seq: number }[] = [];
  #seq = 0;

  now(): number {
    return this.#now;
  }

  wall(): number {
    return this.#wall;
  }

  after(ms: number, run: () => void): () => void {
    const timer = { at: this.#now + ms, run, seq: this.#seq++ };
    this.#timers.push(timer);
    return () => {
      this.#timers = this.#timers.filter((other) => other !== timer);
    };
  }

  frame(run: () => void): () => void {
    return this.after(0, run);
  }

  /** Moves the clock on by `ms`, and the wall clock with it, running every timer that falls due,
   * each at its own time. */
  move(ms: number): void {
    const end = this.#now + ms;
    for (;;) {
      this.#timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
      const next = this.#timers[0];
      if (next === undefined || next.at > end) break;
      this.#timers.shift();
      this.#wall += next.at - this.#now;
      this.#now = next.at;
      next.run();
    }
    this.#wall += end - this.#now;
    this.#now = end;
  }

  /** Moves the wall clock alone by `ms`: the system slept, and the clock of the page and its timers
   * stood still, as `performance.now` does on Linux and macOS. A negative `ms` sets the wall clock
   * back, as the person may. */
  sleep(ms: number): void {
    this.#wall += ms;
  }

  /** How many timers wait. */
  get waiting(): number {
    return this.#timers.length;
  }
}
