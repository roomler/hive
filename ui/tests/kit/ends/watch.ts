// The watch over the process of the flows, for the case that the bound of a flow (`./bound.ts`) cannot
// end: the bound is a timer of the thread that runs the flows, so a flow that never gives that thread
// its turn holds the bound as well. A thread of its own (`./watch-thread.ts`) looks whether the thread
// of the flows still takes its turns, and ends the process where it takes none for a whole bound.
//
// The thread of the flows counts its turns in memory that both see, and sends the name of the flow, of
// each step as it begins and why a flow was red, so the other one knows them without asking. Neither
// keeps the process alive.

import { Worker } from "node:worker_threads";

/** How many looks the watch takes in its bound. */
export const LOOKS = 20;

/** How long the thread of the flows may take to hear the debugger, in milliseconds. `HIVE_HEARS_MS` sets
 * it for the test of a flow that never hears it. */
const HEARS_MS = Number(process.env.HIVE_HEARS_MS ?? 2_000);

/** What the thread is given as it starts. */
export interface Watched {
  /** The turns that the thread of the flows took, in shared memory. */
  turns: Int32Array;
  /** The bound, in milliseconds. */
  ms: number;
  /** `HEARS_MS`. */
  hears: number;
}

/** What the watch is told: where the flows are, why one of them was red, or its bound from now on. */
export type News = { flow: string; step: string } | { red: string } | { still: number };

/** What the watch needs of its thread. */
export interface Hands {
  /** Calls `act` once in `ms` milliseconds, and gives what calls that off. */
  in(ms: number, act: () => void): () => void;
  /** Says a sentence at once. */
  say(what: string): void;
  /** Stops the script of the thread of the flows, says where it is, and has it end the process. */
  stops(): void;
  /** Ends what the process started, and then the process. */
  kills(): void;
}

/** What the watch decides. */
export class Watch {
  #ms: number;
  readonly #hears: number;
  readonly #hands: Hands;
  readonly #reds: string[] = [];
  #flow = "none";
  #step = "none";
  #seen = 0;
  #quiet = 0;
  #off: () => void = () => undefined;

  constructor(ms: number, hears: number, hands: Hands) {
    this.#ms = ms;
    this.#hears = hears;
    this.#hands = hands;
  }

  told(news: News): void {
    if ("red" in news) this.#reds.push(news.red);
    else if ("still" in news) {
      this.#ms = news.still;
      this.#quiet = 0;
    } else ({ flow: this.#flow, step: this.#step } = news);
  }

  /** Looks at the number of the turns, and gives whether that was the last look, since the run ends. The
   * looks are counted, and not the time, since a machine that slept gave neither thread a turn. */
  looks(turns: number): boolean {
    this.#quiet = turns === this.#seen ? this.#quiet + 1 : 0;
    this.#seen = turns;
    if (this.#quiet < LOOKS) return false;
    this.#off = this.#hands.in(this.#hears, () => this.#kills("It is in no script, but in a call that did not come back."));
    try {
      for (const red of this.#reds) this.#hands.say(red);
      this.#hands.say(`The flow ${JSON.stringify(this.#flow)} gave its process no turn for ${this.#ms / 1_000} s, so nothing else could end it. The last step that it began was ${this.#step}. The run ends here.`);
      this.#hands.stops();
    } catch (error) {
      this.fails(error);
    }
    return true;
  }

  /** The script could not be stopped, or not be told to end the process. */
  fails(error: unknown): void {
    this.#off();
    this.#kills(`The watch could not stop its script: ${String(error)}`);
  }

  #kills(why: string): void {
    try {
      this.#hands.say(why);
    } finally {
      this.#hands.kills();
    }
  }
}

/** Counts the turns of this thread, one at the most in each of the looks of a bound of `ms` milliseconds. */
export function counts(ms: number): Int32Array {
  const turns = new Int32Array(new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT));
  setInterval(() => void Atomics.add(turns, 0, 1), ms / LOOKS).unref();
  return turns;
}

/** Begins to watch this thread, which has to take a turn within each `ms` milliseconds, and gives what
 * tells the watch. */
export function watch(ms: number): (news: News) => void {
  // Without the arguments of the runner, which would have the thread run the tests.
  const thread = new Worker(new URL("./watch-thread.ts", import.meta.url), { workerData: { turns: counts(ms), ms, hears: HEARS_MS } satisfies Watched, execArgv: [] });
  thread.unref();
  return (news) => thread.postMessage(news);
}
