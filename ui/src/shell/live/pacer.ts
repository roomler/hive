// The pace of loads: one load at a time, and the next starts no sooner than `RELOAD_GAP_MS` after
// the start of the one before, as in the terminal cockpit (B16). What is marked stale while a load
// runs or waits is joined into one mark, so a burst of events gives one load and not one each,
// and nothing marked is lost. A load that fails is the tab's to report; the pacer goes on.

import type { PageClock } from "../clock.ts";
import { any, join, type Mark, none } from "./marks.ts";

/** The least time between the starts of two loads, in milliseconds. */
export const RELOAD_GAP_MS = 250;

/** Runs a load for what is stale, at the pace of the rule above. */
export class Pacer {
  readonly #clock: PageClock;
  readonly #load: (mark: Mark) => Promise<void>;
  #waiting: Mark = none();
  #running = false;
  #lastStart: number | null = null;
  #cancel: (() => void) | null = null;

  constructor(clock: PageClock, load: (mark: Mark) => Promise<void>) {
    this.#clock = clock;
    this.#load = load;
  }

  /** Marks something stale: a load follows, at the pace of the rule. */
  want(mark: Mark): void {
    this.#waiting = join(this.#waiting, mark);
    this.#next();
  }

  /** Whether a load runs or waits. */
  get busy(): boolean {
    return this.#running || any(this.#waiting);
  }

  /** Stops: a load that waits does not start. */
  stop(): void {
    this.#cancel?.();
    this.#cancel = null;
    this.#waiting = none();
  }

  #next(): void {
    if (this.#running || this.#cancel !== null || !any(this.#waiting)) return;
    const now = this.#clock.now();
    const wait = this.#lastStart === null ? 0 : Math.max(0, this.#lastStart + RELOAD_GAP_MS - now);
    this.#cancel = this.#clock.after(wait, () => {
      this.#cancel = null;
      const mark = this.#waiting;
      this.#waiting = none();
      this.#running = true;
      this.#lastStart = this.#clock.now();
      // A load says what went wrong itself: one that fails leaves the pace as it is.
      const done = (): void => {
        this.#running = false;
        this.#next();
      };
      this.#load(mark).then(done, done);
    });
  }
}
