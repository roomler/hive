// The clock of the page: the one place that reads the time of the browser or waits on it.
//
// The page shows a time as the `at` of the answer that it came with, moved on by what the clock
// of the page counted since that answer came, so that the clock of the browser and that of the
// daemon need not agree. The clock counts with `performance.now`, which no change of the time of
// the system moves. A test gives the page a clock that it moves by hand
// (`tests/kit/clock.ts`), and a check of the sources holds that no other module reads the time or
// sets a timer (`tests/shell/rules.test.ts`).
//
// On Linux and macOS `performance.now` stands still while the system sleeps, and a stream over the
// loopback to a daemon on the same node lives through a sleep, since both sides stop: no break
// tells the page, and the time that it shows stays behind by the length of the sleep. So the page
// also reads the wall clock, `Date.now`, which runs on through a sleep, and at each tick of the
// minute compares what each clock ran since the tick before (`slept`). Where the wall clock ran
// ahead by more than `SLEEP_MS`, the tab loads its lists again, and their answers anchor its time
// anew, as the terminal cockpit does (B16, D35). The page shows no time by the wall clock.

/** The clock of the page. */
export interface PageClock {
  /** Milliseconds from an origin of the clock's own, never going back. */
  now(): number;
  /** Milliseconds since 1970 by the wall clock of the system, which runs on while the system
   * sleeps and which a change of the time of the system moves. `slept` reads it, and the id of a command
   * (`../api/command.ts`). */
  wall(): number;
  /** Runs `run` once, `ms` from now, and gives what cancels it. */
  after(ms: number, run: () => void): () => void;
  /** Runs `run` once, after the browser drew the page next, and gives what cancels it. */
  frame(run: () => void): () => void;
}

/** The clock of the browser. */
export const browserClock: PageClock = {
  now: () => performance.now(),
  wall: () => Date.now(),
  after(ms, run) {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
  // The browser runs what waits for a frame, lays the page out, asks the observers of sizes, which may
  // change it once more, and draws it, all before the next timer.
  frame(run) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const frame = requestAnimationFrame(() => (timer = setTimeout(run)));
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
    };
  },
};

/** A time that an answer gave, moved on by the clock: `at` of the answer plus what the clock
 * counted since `taken`, the reading of the clock when the answer came. In milliseconds since
 * 1970, as a figure is computed from. */
export function shownNow(at: string, taken: number, clock: PageClock): number {
  return Date.parse(at) + Math.max(0, clock.now() - taken);
}

/** How far the wall clock may run ahead of the clock of the page between two readings before the
 * page takes the difference for a sleep of the system: a few seconds, more than a busy page or a
 * step of the system's time that sets it right gives. */
export const SLEEP_MS = 5_000;

/** The two clocks, read together. */
export interface Reading {
  page: number;
  wall: number;
}

/** Reads the clock of the page and the wall clock. */
export function read(clock: PageClock): Reading {
  return { page: clock.now(), wall: clock.wall() };
}

/** Whether the system slept between two readings: the wall clock ran ahead of the clock of the
 * page by more than `SLEEP_MS`. A wall clock that ran behind, set back by the person or the
 * system, is no sleep. */
export function slept(before: Reading, after: Reading): boolean {
  return after.wall - before.wall - (after.page - before.page) > SLEEP_MS;
}
