// The bound of a flow, which holds every flow of the web UI and which no flow names. A wait for a
// state of the page ends by itself (`BOUND_MS`), but a script that a flow runs in the page, a loop of
// a flow and the end of a browser may each go on for ever, and the flows run in one process, one after
// the other: a flow that stands would hold every flow after it until the job is cut, which names none.
//
// The servers and the browser of a flow (`./servers.ts`, `./playwright.ts`) go through `stepsOf`, so
// each call that a flow waits for is a step that this module knows. A hook at the root of the tests
// begins the bound with each flow and ends it with the flow. Where the bound runs out:
//
// 1. The name of the flow and the step that it waits for are said at once, since the runner says why a
//    flow is red only after the last one.
// 2. That step fails, and so does each step that the flow begins from then on. A flow that waited for no
//    step fails as it ends, so that no flow that was cut is ever green.
// 3. The browser and the server are ended, whatever they do. The flow's own `finally` takes away the rest.
// 4. A flow that is not over `CUT_MS` later waits for something that is no step of the kit. The process
//    then says so and ends with 1. It does so as well at the flow number `CUTS` that was cut, so that a
//    fault that every flow meets does not take the time of a job either.
//
// What a flow left open may keep the process alive once the last flow is over. The process says that
// and ends with 1 after `CUT_MS`. Where the process ends itself in one of these ways, it says first why
// each other flow was red, which the runner then says no more.
//
// The start of a browser has a bound of its own within that of the flow, `START_MS`, and is tried once
// more (`Bound.starts`).
//
// Where the process began under a debugger, no flow has a bound, since a flow that is held at a breakpoint
// stands on purpose.
//
// A flow that never gives the process its turn, as an endless loop with no `await` or a call of the system
// that does not come back, holds this bound as well. A thread of its own ends it (`./watch.ts`).

import { writeSync } from "node:fs";
import { url } from "node:inspector";
import { after, afterEach, beforeEach } from "node:test";
import { inspect } from "node:util";

import { type News, watch } from "./watch.ts";

/** The bound of a flow, in milliseconds. The slowest flow takes 72 s in every engine, most of which it
 * waits on purpose, and the slowest of the others takes 50 s on a hosted runner of Windows. So the bound
 * leaves the slowest flow the room of a wait that runs out (`BOUND_MS`), which says more than this. */
export const FLOW_MS = 120_000;

/** How long a flow that was cut, and what the last flow left open, may take to end, in milliseconds. The
 * library kills a browser that does not close after 30 s. */
export const CUT_MS = 45_000;

/** How long a browser may take to start, in milliseconds. It takes a second or two, and at the second
 * start that stands the flow has half of its bound left. */
export const START_MS = 30_000;

/** The number of flows that are cut in one run before the run ends. */
export const CUTS = 3;

/** How long the flows may give their process no turn, in milliseconds: until a flow that does give it
 * would have been cut, and the process ended. */
const STILL_MS = FLOW_MS + CUT_MS;

/** What the bound needs of the process. */
export interface Machine {
  /** Calls `act` once in `ms` milliseconds, where something else keeps the process alive for as long, and gives
   * what calls that off. */
  in(ms: number, act: () => void): () => void;
  /** The time since some moment, in milliseconds. */
  now(): number;
  /** Is told of each flow and each step as it begins, and why a flow was red. */
  tells(news: News): void;
  /** Says a sentence at once. */
  say(what: string): void;
  /** Ends the process with 1. */
  end(): void;
}

/** Whether a debugger may hold the flows. */
const HELD = url() !== undefined;

/** Tells the watch, which begins with the first flow. */
let watched: ((news: News) => void) | null = null;

const OWN: Machine = {
  tells(news) {
    if (!HELD) (watched ??= watch(STILL_MS))(news);
  },
  in(ms, act) {
    if (HELD) return () => undefined;
    const timer = setTimeout(act, ms);
    timer.unref();
    return () => clearTimeout(timer);
  },
  now: () => performance.now(),
  // Written before this returns, since what waits to be written is lost with the process.
  say: (what) => void writeSync(2, `\n${what}\n`),
  end: () => process.exit(1),
};

/** Gives the watch another bound from here on, for its own test: a flow that stands on purpose asks for a
 * short one right before it stands, so that no step before is held to it. It is for such a flow alone,
 * since the turns of this thread are still counted in the pace of the bound before. */
export const still = (ms: number): void => OWN.tells({ still: ms });

/** A step that is under way. */
interface Step {
  name: string;
  since: number;
  fail(error: Error): void;
}

/** A start that is under way. */
export interface Begun<T> {
  /** What was started, once it is there. */
  comes: Promise<T>;
  /** Ends it with its processes, and also where it comes later, and gives what is known of it, for the
   * message. */
  end(): string;
}

/** The longest name of a step in a message. */
const NAME = 300;

/** The names of the calls that end what a flow started, and which a flow that was cut still makes. */
const ENDS: ReadonlySet<PropertyKey> = new Set(["close", "stop"]);

export class Bound {
  readonly #machine: Machine;
  /** The flow that runs, or `null`. A part of a flow that is a test of its own is a part of it. */
  #flow: string | null = null;
  #depth = 0;
  readonly #steps = new Set<Step>();
  #begun = 0;
  #last = "none";
  /** What the flows started and did not end yet. */
  readonly #things = new Set<{ name: string; end: () => void }>();
  /** Why each flow that was not cut was red. */
  readonly #reds: string[] = [];
  #cut: Error | null = null;
  #cuts = 0;
  #off: () => void = () => undefined;

  constructor(machine: Machine = OWN) {
    this.#machine = machine;
  }

  /** A flow begins, or a part of the one that runs. */
  begins(flow: string): void {
    this.#depth += 1;
    if (this.#depth > 1) return;
    this.#flow = flow;
    // A step that a flow before it left behind is none of this one.
    this.#steps.clear();
    this.#begun = 0;
    this.#last = "none";
    this.#cut = null;
    this.#machine.tells({ flow, step: this.#last });
    this.#off = this.#machine.in(FLOW_MS, () => this.#runsOut());
  }

  /** The flow is over, or that part of it, which failed with `error` where it is given. Fails where the
   * flow was cut, so that it is red whatever it waited for. */
  ends(part = "", error?: unknown): void {
    const cut = this.#cut;
    if (cut === null && error !== undefined && error !== null) {
      const red = `The flow ${JSON.stringify(part)} was red: ${inspect(error)}`;
      this.#reds.push(red);
      this.#machine.tells({ red });
    }
    this.#depth -= 1;
    if (this.#depth === 0) {
      this.#off();
      this.#flow = null;
      this.#cut = null;
    }
    if (cut !== null) throw cut;
  }

  /** The last flow is over, so nothing keeps the process alive but what a flow left open. */
  over(): void {
    this.#machine.in(CUT_MS, () => {
      const open = [...this.#things, ...this.#steps].map(({ name }) => name).join(", ");
      this.#stops(`The flows are over, and something that one of them left open kept their process alive for ${CUT_MS / 1_000} s.${open === "" ? "" : ` The kit did not see the end of: ${open}.`}`);
    });
  }

  /** Ends the process, and says why, and why each flow before was red. */
  #stops(why: string): void {
    for (const said of [...this.#reds, why]) this.#machine.say(said);
    this.#machine.end();
  }

  /** Fails where the flow was cut, which then does nothing more but end what it started. */
  goesOn(): void {
    if (this.#cut !== null) throw this.#cut;
  }

  /** Waits for `waited`, a step of the flow, and fails where the flow is cut meanwhile. */
  step<T>(name: string, waited: Promise<T>): Promise<T> {
    const shown = name.length > NAME ? `${name.slice(0, NAME)}…` : name;
    this.#begun += 1;
    this.#last = shown;
    if (this.#flow !== null) this.#machine.tells({ flow: this.#flow, step: shown });
    return new Promise<T>((done, fail) => {
      const step: Step = { name: shown, since: this.#machine.now(), fail };
      this.#steps.add(step);
      waited.then(
        (value) => {
          this.#steps.delete(step);
          done(value);
        },
        (error: unknown) => {
          this.#steps.delete(step);
          fail(error);
        },
      );
    });
  }

  /** Has `end`, which ends the thing `name`, called where the flow is cut, or at once where it is cut
   * already, and gives what takes it back once the thing has ended. */
  started(name: string, end: () => void): () => void {
    if (this.#cut !== null) end();
    const thing = { name, end };
    this.#things.add(thing);
    return () => void this.#things.delete(thing);
  }

  /** Starts `name` and gives it once it is there. A start that stands for `START_MS` is ended, which is
   * said, and is tried once more, and the second one that stands fails. A start that fails by itself is
   * not tried again. Where the flow is cut meanwhile, the start is ended and this fails. */
  async starts<T>(name: string, begin: () => Begun<T>): Promise<T> {
    const flow: { cut: Error | null } = { cut: null };
    for (let again = false; ; again = true) {
      const { comes, end } = begin();
      let stood: (nothing: null) => void = () => undefined;
      const stands = new Promise<null>((done) => (stood = done));
      const off = this.#machine.in(START_MS, () => stood(null));
      const forget = this.started(name, () => {
        flow.cut = this.#cut;
        stood(null);
        end();
      });
      try {
        const came = await Promise.race([comes.then((thing) => ({ thing })), stands]);
        if (flow.cut !== null) throw flow.cut;
        if (came !== null) return came.thing;
      } finally {
        off();
        forget();
      }
      const known = end();
      if (again) throw new Error(`${name} did not start: it stood for ${START_MS / 1_000} s, as it did the first time, and was ended. ${known}`);
      this.#machine.say(`In the flow ${JSON.stringify(this.#flow)}, ${name} stood for ${START_MS / 1_000} s as it started and was ended. It is started once more. ${known}`);
    }
  }

  #runsOut(): void {
    const bound = `The flow ${JSON.stringify(this.#flow)} did not end within ${FLOW_MS / 1_000} s.`;
    const now = this.#machine.now();
    const waits = [...this.#steps].map(({ name, since }) => `It waited for ${name}, which began ${Math.round((now - since) / 1_000)} s before.`);
    const why = [bound, ...(waits.length > 0 ? waits : [`It waited for no step of the kit. The last was ${this.#last}.`]), `Steps that it began: ${this.#begun}.`].join(" ");
    this.#machine.say(why);
    this.#cut = new Error(why);
    this.#cuts += 1;
    if (this.#cuts === CUTS) {
      this.#stops(`It is the flow number ${CUTS} that was cut in this run, which ends here.`);
      return;
    }
    const flow = JSON.stringify(this.#flow);
    this.#off = this.#machine.in(CUT_MS, () => this.#stops(`The flow ${flow} was cut, and did not end within another ${CUT_MS / 1_000} s.`));
    for (const step of [...this.#steps]) step.fail(this.#cut);
    for (const { end } of [...this.#things]) end();
  }
}

/** The bound of the flows of this process. */
export const bound = new Bound();
// A program that starts a server of the kit and is no test, as `../../graph/record.ts`, has no flows: a
// hook alone would have the runner print its summary. The runner starts a process for the tests of a file
// with the variable, and runs them in its own where it was told so.
if (process.env.NODE_TEST_CONTEXT !== undefined || process.execArgv.includes("--test")) {
  beforeEach((flow) => bound.begins(flow.name));
  afterEach((flow) => {
    const error = "error" in flow ? flow.error : null;
    bound.ends(flow.name, error instanceof Error ? (error.cause ?? error) : error);
  });
  after(() => bound.over());
}

/** `thing` as it is, but that each of its calls that is waited for is a step of the flow, under the name
 * `name` and that of the call. */
export function stepsOf<T extends object>(name: string, thing: T, of: Bound = bound): T {
  return new Proxy(thing, {
    get(target, key) {
      const value: unknown = Reflect.get(target, key, target);
      if (typeof value !== "function") return value;
      return (...given: unknown[]): unknown => {
        if (!ENDS.has(key)) of.goesOn();
        const gives: unknown = Reflect.apply(value, target, given);
        return gives instanceof Promise ? of.step(`${name}.${String(key)}(${given.map(said).join(", ")})`, gives) : gives;
      };
    },
  });
}

/** What a call was given, for its name. */
function said(given: unknown): string {
  return typeof given === "function" ? given.toString() : (JSON.stringify(given) ?? String(given));
}
