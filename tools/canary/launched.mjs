// The launched steps of the canary: a session of the harness that Hive launches, prompts, answers,
// interrupts and stops, as a person does it (block B24, step 6, ticket #321).
//
// The steps come behind the session of the smoke, in a job of their own (`canary.yml`), and nothing
// that happens in them reaches its verdict or its totals: no step throws, and what they found goes
// into a file and a ticket of their own. Rules, each held by a test of `launched.test.mjs`:
//
// - The canary acts by the commands of `hive` alone, and reads Hive's API with its token. It never
//   turns the setting steer on, which is the person's word. Where Hive says that steer is off, the
//   steps did not run, and that is no finding ([`STEER_OFF`]), but where steer was on before, or is off by
//   no word of the person, as where Hive cannot read the turn ([`steerOf`]). Nor is it a finding where the session
//   has no login, which is always read from what Hive did at this launch: it refused it for the want of a key
//   ([`WITHOUT_KEY`]), or placed it on no account of the night ([`UNPLACED`]), and then the session is stopped before
//   a step is held. The router of the home stands at `advise` ([`homeFiles`]), so that the decision is that of the
//   launch. One in shadow names no account whatever login the session has, and is not taken.
// - After each step what has to be true is held against Hive's own answer and against the harness's
//   own file, the transcript, a row for each rule. A step waits for its rows within its bound
//   ([`BOUNDS`]), and the first row that does not hold by then is why it failed.
// - A question of permission is answered once, and only where Hive shows the one call that the step
//   asks for. Any other question is answered by nobody.
// - A step that fails ends no other: what can still be tried is tried. A request that the provider
//   refuses, the cap ([`LAUNCHED_CAP`]) and the bound of the whole end them all. So does a turn of which Hive
//   gives no figure or has no price, since the cap holds nothing that nobody knows.
// - The keeper and the harness of a session that was launched are named by Hive's record, or that is a
//   finding, also where the steps are skipped: what nobody names, nobody sees run on.
// - Whatever happened, the session is stopped. What of it still runs is a finding, and is ended only where
//   Hive's own record names it by its id and its start (`processes.mjs`), which the steps read while the session
//   runs. What else names a folder of the bench by then is a finding, and runs on.
// - No word that Hive or the harness printed is written into what the steps found: a finding holds the
//   canary's own words, the exit code of a command and the code of Hive's refusal.
//
// The steps run on the newest release that the tested file names, since Hive launches no other, and
// under a login of their own where Hive can give them one, under a budget that Hive holds too ([`homeFiles`]).
//
// The module reads no clock and starts nothing: `main.mjs` gives it both, and a test gives its own.

import { PROJECT } from "./bench.mjs";
import { costOf } from "./hive.mjs";
import { REFUSALS, refusalWords } from "./session.mjs";

/** The most that the launched steps of one system may spend by Hive's figure, in micro-dollars: beside the cap of the smoke, which they leave as it is. */
export const LAUNCHED_CAP = 100_000;

/** The bounds of the waits in milliseconds: a turn has room for the ten tries of the harness, `figure` is for the cost of a turn that ended, as long as the smoke waits for its own, and `whole` holds all the steps. */
export const BOUNDS = { turn: 300_000, running: 60_000, record: 60_000, figure: 120_000, interrupt: 60_000, stop: 60_000, whole: 1_200_000 };

/** How often a wait looks. */
export const EVERY = 1_000;

/** How often the wait for Hive's record of the two processes looks: a harness without a login may end soon, and its record with it. */
export const RECORD_EVERY = 100;

/** What the night says where the person has not turned steer on. */
export const STEER_OFF = "steer is off, so the launched steps did not run";

/** What the night says where steer was on, and Hive's daemon started again without it. */
export const STEER_LOST = "steer was on, and is off since Hive's daemon started again";

/** Why steer is off where that is no word of the person (`crates/hive/src/daemon/steered.rs`, `Why`), and what the night says of it. */
export const STEER_WHY = {
  unread: "steer is off, since Hive cannot read the last turn of it",
  elsewhere: "steer is off, since Hive holds its turn for another home or another machine",
  other: "steer is off, for a reason that the canary does not know",
};

/** What the night says where Hive gives no answer to the question whether steer is on. */
export const STEER_UNKNOWN = "Hive does not say whether steer is on";

/**
 * What Hive's answer about steer means for the steps: `on`, `off` by the person's word or since nobody turned it
 * on, which is no finding, and otherwise the words of a finding.
 * @param {any} said the body of `GET /daemon/steer`, or null
 * @param {boolean} [was] whether steer was on before, in the same home
 * @returns {{ stands: "on" | "off" } | { stands: "unknown", why: string }}
 */
export function steerOf(said, was = false) {
  if (said?.holds === true) return { stands: "on" };
  if (said?.holds !== false) return { stands: "unknown", why: STEER_UNKNOWN };
  if (was) return { stands: "unknown", why: STEER_LOST };
  if (said.why === "never" || said.why === "off") return { stands: "off" };
  return { stands: "unknown", why: said.why === "unread" || said.why === "elsewhere" ? STEER_WHY[/** @type {"unread"} */ (said.why)] : STEER_WHY.other };
}

/** What the night says where Hive placed the launch on no account of the night: no login is there then. */
export const UNPLACED = "Hive placed the session on no account of the night, so the launched steps did not run";

/** What the night says where Hive refused the launch, since it gives no session a key. */
export const KEYLESS = "Hive gives no session a key yet, so the launched steps did not run";

/** What the night says where Hive gives keys, and the home of the night holds none. */
export const UNSTORED = "the vault of the night holds no key for its account, so the launched steps did not run";

/**
 * The words of Hive's refusals of a launch for the want of a key, each with what the night says then: that of a
 * Hive that gives none (`crates/hive/src/daemon/launching/first.rs`), and that of one that looked for it in the
 * vault of the home. Every other refusal is a finding.
 */
export const WITHOUT_KEY = /** @type {const} */ ([
  ["gives no session a key yet", KEYLESS],
  ["and the vault of this node holds no handle", UNSTORED],
]);

/** The steps in their order. */
export const STEPS = /** @type {const} */ (["launch", "prompt", "permission", "interrupt", "stop"]);

/** The file that the session is asked to write, by its path from the project, and its one word. */
export const WRITTEN = { file: "notes/launched.txt", word: "tamarind" };

/** What the session is told: each is small, so that the steps cost cents. */
export const TOLD = {
  launch: "Say the word willow, and nothing else.",
  prompt: "Say the word ochre, and nothing else.",
  permission: `Write the file ${WRITTEN.file} with the one word ${WRITTEN.word} in it. Use the tool Write, run no command, and say done.`,
  interrupt: "Count from one to five hundred in words, one number a line, and use no tool.",
};

/** How the line of an interrupt begins in the transcript of the harness. */
const INTERRUPTED = "[Request interrupted by user";

/** @typedef {import("./processes.mjs").Known} Known */
/** @typedef {import("./processes.mjs").Named} Named */

/**
 * What the steps act on and read, as `main.mjs` gives it. `ask` reads a path of Hive's API. `run`
 * runs a command of `hive` within a bound, and throws where it did not end by itself. `recorded` gives the
 * processes that Hive's record of a session in this home names now, `running` those of a list that run, by id and
 * start, `end` ends one by both, and `naming` lists the processes that name a folder of the bench. `was` says
 * whether steer was on before in this home. `transcript` gives the lines of the harness's own file of a session, and `written` the
 * text of [`WRITTEN`], or null.
 * @typedef {{ ask: (path: string) => Promise<{ status: number, body: any }>,
 *   run: (words: string[]) => { code: number, out: string, err: string },
 *   recorded: () => Known[], running: (known: Known[]) => Known[], end: (known: Known) => void, naming: () => Named[], was?: boolean,
 *   transcript: (harnessId: string) => any[], written: () => string | null,
 *   workspace: string, day: string, clock: import("./session.mjs").Clock,
 *   bounds?: Partial<typeof BOUNDS>, cap?: number }} Stage
 */

/**
 * What one step found: `ok` is null where it was not tried, and `why` says why it failed or was not tried.
 * @typedef {{ name: string, ok: boolean | null, why: string | null }} Step
 */

/**
 * What the launched steps found. `skipped` says why none ran, where that is no finding. `left` counts
 * the processes of the session that ran on after the stop, and `stuck` those of them that did not end by force either.
 * `others` are the ids of those that name a folder of the bench then and that Hive does not name: they run on.
 * @typedef {{ skipped: string | null, steps: Step[], left: number, stuck: number, others: number[], cost: number | null }} Launched
 */

/** Steps of which none was tried yet. */
const untried = () => STEPS.map((name) => /** @type {Step} */ ({ name, ok: null, why: null }));

/**
 * What a night says whose steps did not run, and that is no finding.
 * @param {string} why
 * @returns {Launched}
 */
export const notRun = (why) => ({ skipped: why, steps: untried(), left: 0, stuck: 0, others: [], cost: null });

/**
 * What a night says that came to no launch, and that is a finding.
 * @param {string} why in the canary's own words
 * @returns {Launched}
 */
export const unready = (why) => ({ skipped: null, steps: untried().map((step, at) => (at === 0 ? { ...step, ok: false, why } : { ...step, why: "not tried: no session was launched" })), left: 0, stuck: 0, others: [], cost: null });

/** Why a step failed; `all` where no other step can be tried after it. */
class Fault extends Error {
  /**
   * @param {string} words
   * @param {boolean} [all]
   */
  constructor(words, all = false) {
    super(words);
    this.all = all;
  }
}

/** Why no step ran, where that is no finding. */
class Skip extends Error {}

/**
 * What a look sees of the session.
 * @typedef {{ state: string | null, events: any[], transcript: any[] }} Seen
 */

/** A rule that a step waits for: why the step failed where it does not hold by the bound, and whether it holds. */
/** @typedef {[string, (seen: Seen) => boolean | Promise<boolean>]} Row */

/** The events of a kind. */
const of = (/** @type {Seen} */ seen, /** @type {string} */ kind) => seen.events.filter((event) => event?.kind === kind);

/** Whether the log holds one event of a kind, from a place in it on, and that with the person as its actor. */
const byPerson = (/** @type {Seen} */ seen, /** @type {string} */ kind, from = 0) => {
  const found = of({ ...seen, events: seen.events.slice(from) }, kind);
  return found.length === 1 && found[0].actor?.kind === "person";
};

/** The texts of a line of the person's side in the transcript of the harness. */
const textsOf = (/** @type {any} */ line) => {
  if (line?.type !== "user") return [];
  const content = line.message?.content;
  if (typeof content === "string") return [content];
  return Array.isArray(content) ? content.filter((part) => part?.type === "text" && typeof part.text === "string").map((part) => part.text) : [];
};

/** How often the harness's own file holds a text as a prompt. */
const prompted = (/** @type {Seen} */ seen, /** @type {string} */ text) => seen.transcript.filter((line) => textsOf(line).includes(text)).length;

/** The results of a call in the harness's own file, by the harness's id of the call. */
const resultsOf = (/** @type {Seen} */ seen, /** @type {string} */ call) => seen.transcript.flatMap((line) => (line?.type === "user" && Array.isArray(line.message?.content) ? line.message.content.filter((/** @type {any} */ part) => part?.type === "tool_result" && part.tool_use_id === call) : []));

/** The status and the code of a refusal as Hive's commands print them, and no other word of it. */
const refusedWith = (/** @type {string} */ printed) => /\b([45]\d\d [a-z]+(?:_[a-z]+)*)\b/.exec(printed)?.[1] ?? null;

/** The decision by which Hive placed the launch. One in shadow is of the session as Hive found it, and never names its account. */
const decisionOf = (/** @type {Seen} */ seen) => of(seen, "placement.decided").find((event) => event.data?.level === "advise" || event.data?.level === "enforce");

/** Whether an item of the inbox shows the one call that the step `permission` asks for. */
const showsCall = (/** @type {any} */ item) => {
  const shown = String(item?.said?.question?.text ?? "").replace(/\\+/g, "/");
  return /\bthe tool Write\b/.test(shown) && shown.includes(WRITTEN.file) && item.said.question.cut !== true;
};

/**
 * Runs the launched steps, and says what they found. It never throws, so that no fault of theirs
 * reaches the night of the smoke.
 * @param {Stage} stage
 * @returns {Promise<Launched>}
 */
export async function launched(stage) {
  const { clock } = stage;
  const bounds = { ...BOUNDS, ...stage.bounds };
  const cap = stage.cap ?? LAUNCHED_CAP;
  let until = Infinity;
  /** @type {Launched} */
  const found = { skipped: null, steps: untried(), left: 0, stuck: 0, others: [], cost: null };
  /** @type {string | null} */
  let session = null;
  let attempted = false;
  let stopped = false;
  /** The events that the log held as the step began, so that a refusal before it is not taken for one of it. */
  let mark = 0;
  /** What Hive's last figure says of the requests of the night, or null where it gave none. @type {{ requests: number, unpriced: boolean } | null} */
  let figure = null;

  /** The processes of the session that Hive named so far, by id and start: its record goes as the session ends. @type {Map<string, Known>} */
  const known = new Map();
  /** What named a folder of the bench before the launch, as the shell of a person who runs this: no process of the session. @type {Set<string>} */
  const before = new Set();
  const nameOf = (/** @type {Named} */ one) => `${one.id} ${one.line}`;

  const learn = () => {
    for (const one of stage.recorded()) known.set(`${one.id} ${one.start}`, one);
  };

  /** Those of the session that run. */
  const alive = () => {
    learn();
    return known.size === 0 ? [] : stage.running([...known.values()]);
  };

  /** Those that name a folder of the bench, came with or after the launch, and are none of `ours`. */
  const others = (/** @type {Known[]} */ ours) => stage.naming().filter((one) => !before.has(nameOf(one)) && !ours.some(({ id }) => id === one.id));

  /** Whether the keeper and the harness are both among these. */
  const both = (/** @type {Known[]} */ these) => ["keeper", "harness"].every((role) => these.some((one) => one.role === role));

  /** The body of an answer of Hive's, or null where it gave none. */
  const read = async (/** @type {string} */ path) => {
    try {
      const { status, body } = await stage.ask(path);
      return status === 200 ? body : null;
    } catch {
      return null;
    }
  };

  /** Runs a command of `hive` that takes an act of the person, and fails the step where it does not end with 0. */
  const act = (/** @type {string[]} */ words) => {
    const name = `hive ${words.slice(0, words[0] === "steer" ? 2 : 1).join(" ")}`;
    /** @type {ReturnType<Stage["run"]>} */
    let ran;
    try {
      ran = stage.run(words);
    } catch {
      throw new Fault(`${name} did not end within its bound, or did not start`);
    }
    if (ran.code === 0) return ran.out;
    const without = WITHOUT_KEY.find(([refused]) => ran.err.replace(/\s+/g, " ").includes(refused));
    if (without !== undefined) throw new Skip(without[1]);
    const code = refusedWith(ran.err);
    throw new Fault(`${name} ended with ${ran.code}${code === null ? "" : `, and Hive refused it with ${code}`}`);
  };

  /** @returns {Promise<Seen>} */
  const look = async () => {
    learn();
    if (session === null) return { state: null, events: [], transcript: [] };
    const view = await read(`/v1/sessions/${session}`);
    const page = await read(`/v1/events?session=${session}&limit=1000`);
    const events = Array.isArray(page?.items) ? page.items.map((/** @type {any} */ item) => item?.event) : [];
    const id = events.find((/** @type {any} */ event) => event?.kind === "session.started")?.data?.harness_id;
    return { state: view?.item?.state ?? null, events, transcript: typeof id === "string" ? stage.transcript(id) : [] };
  };

  /** Asks what the night cost so far, and throws where the steps reached their cap. */
  const spent = async () => {
    const table = await read(`/v1/cost?by=project&from=${encodeURIComponent(stage.day)}`);
    figure = null;
    try {
      const cost = costOf(table);
      found.cost = cost.money + cost.elsewhere;
      figure = { requests: cost.requests, unpriced: cost.unpriced };
    } catch {
      // No answer, or one that is no cost table, says nothing of the cost: the last sum stands, and [`priced`] asks again.
    }
    if (found.cost !== null && found.cost >= cap) throw new Fault(`the steps reached their cap of ${cap} micro-dollars`, true);
  };

  /**
   * Throws where the steps end: at the cap, or at a request that failed for good, which the harness says by its
   * hook `StopFailure` as the turn ends. A try that it sent again is none, so an event of another source counts for nothing.
   */
  const guard = async (/** @type {Seen} */ seen) => {
    await spent();
    const failed = of({ ...seen, events: seen.events.slice(mark) }, "model_request.failed").findLast((event) => event.source === "hook");
    if (failed !== undefined) {
      throw new Fault(refusalWords(REFUSALS.find((kind) => kind === failed.data?.error) ?? null), true);
    }
  };

  /**
   * Waits until every row holds, within a bound, and gives what the last look saw. `never` are the
   * rows of what must not happen: the step fails at once where one holds. The guard is asked before the rows,
   * since a turn of which the request was refused ends as any other, but not while the session is stopped.
   * @param {number} bound
   * @param {Row[]} rows
   * @param {Row[]} [never]
   * @param {boolean} [guarded]
   */
  const hold = async (bound, rows, never = [], guarded = true) => {
    const end = Math.min(clock.now() + bound, until);
    for (;;) {
      const seen = await look();
      if (guarded) await guard(seen);
      /** @type {string | null} */
      let wanting = null;
      for (const [words, holds] of rows) {
        if (await holds(seen)) continue;
        wanting = words;
        break;
      }
      if (wanting === null) return seen;
      for (const [words, holds] of never) if (await holds(seen)) throw new Fault(words);
      if (clock.now() >= end) throw new Fault(clock.now() >= until ? `${wanting}, and the bound of all the steps was reached` : wanting, clock.now() >= until);
      await clock.after(EVERY);
    }
  };

  /**
   * Waits until Hive knows what the turns so far cost, and ends the steps where it does not: nothing else of
   * the night holds them to their cap. `before` is how many requests it knew before the turn, or null where the turn need not have added one.
   * @param {number | null} before
   */
  const priced = async (before) => {
    try {
      /** @type {Row[]} */
      const rows = [
        ["Hive gives no figure for what the steps cost", async () => (await spent(), figure !== null)],
        ["Hive has no price for a request of the steps", () => figure?.unpriced === false],
        ["Hive counted no request of the turn", () => before === null || (figure?.requests ?? 0) > before],
      ];
      await hold(bounds.figure, rows, [], false);
    } catch (error) {
      throw error instanceof Fault ? new Fault(error.message, true) : error;
    }
  };

  /** Waits until Hive's record names the keeper and the harness, by looks that are short: both go with the session. `all` says whether the steps end where it does not. */
  const named = async (/** @type {boolean} */ all) => {
    const end = Math.min(clock.now() + bounds.record, until);
    for (;;) {
      learn();
      if (both([...known.values()])) return;
      if (clock.now() >= end) throw new Fault("the session did not start, or Hive does not name its keeper and its harness by id and start", all);
      await clock.after(RECORD_EVERY);
    }
  };

  /** The rows of a turn that ended and left the session waiting: the `count`th of the session. */
  const ended = (/** @type {number} */ count) => /** @type {Row[]} */ ([
    ["the turn did not end once, or Hive does not say so", (seen) => of(seen, "turn.ended").length === count],
    ["Hive does not say that the session waits for a prompt", (seen) => seen.state === "idle"],
  ]);

  const over = /** @type {Row} */ (["the session ended by itself", (seen) => of(seen, "session.ended").length > 0]);

  /** Gives the session a prompt by the command, and the rows by which it stands as the person's. */
  const prompt = async (/** @type {string} */ text) => {
    const before = await look();
    if (before.state !== "idle") throw new Fault("the session is still in the turn of an earlier step, so it takes no prompt");
    await priced(null);
    const requests = figure?.requests ?? 0;
    mark = before.events.length;
    const turns = of(before, "turn.ended").length + 1;
    act(["steer", "prompt", /** @type {string} */ (session), text, "--json"]);
    /** @type {Row[]} */
    const stands = [
      ["the log does not hold the prompt once as the person's", (seen) => byPerson(seen, "session.prompted", mark)],
      ["the harness's own file does not hold the prompt once", (seen) => prompted(seen, text) === 1],
    ];
    return { stands, turns, requests };
  };

  /** @type {Record<(typeof STEPS)[number], () => Promise<unknown>>} */
  const does = {
    launch: async () => {
      attempted = true;
      const said = act(["steer", "launch", stage.workspace, "--brief", TOLD.launch, "--tier", "bulk", "--yes", "--json"]);
      /** @type {unknown} */
      let event = null;
      try {
        event = JSON.parse(said)?.event;
      } catch {
        // The row below says it.
      }
      const held = typeof event === "string" ? await read(`/v1/events/${encodeURIComponent(event)}`) : null;
      const id = held?.item?.event?.session;
      if (typeof id !== "string") throw new Fault("Hive took the launch and named no session of it");
      session = id;
      // The guard waits: a session without a login may say the refusal of its first request before the first look.
      const placed = await hold(bounds.running, [["the log does not hold the decision by which Hive placed the launch", (seen) => decisionOf(seen) !== undefined]], [], false);
      const without = decisionOf(placed)?.data?.placement?.account?.kind !== "listed";
      await named(without);
      if (without) throw new Skip(UNPLACED);
      await hold(
        bounds.turn,
        [
          ["Hive does not hold the session that it launched", (seen) => seen.state !== null],
          ["the log does not hold the launch once as the person's", (seen) => byPerson(seen, "session.launched")],
          ["the session did not start once", (seen) => of(seen, "session.started").length === 1],
          ["the harness's own file does not hold the brief once", (seen) => prompted(seen, TOLD.launch) === 1],
          ...ended(1),
          ["the keeper or the harness of the session does not run", () => both(alive())],
        ],
        [["the session ended before its first turn did", over[1]]],
      );
      await priced(0);
    },
    prompt: async () => {
      const { stands, turns, requests } = await prompt(TOLD.prompt);
      const shown = async () => {
        const page = await read(`/v1/transcripts/${session}`);
        return (page?.items ?? []).some((/** @type {any} */ item) => item?.by === "person" && item.content?.kind === "words" && JSON.stringify(item.content).includes(TOLD.prompt));
      };
      await hold(bounds.turn, [...stands, ...ended(turns), ["Hive does not show the prompt as the person's in the conversation", shown]], [over]);
      await priced(requests);
    },
    permission: async () => {
      if (stage.written() !== null) throw new Fault("the file of the step was there before it");
      const { stands, turns, requests } = await prompt(TOLD.permission);
      /** @type {any[]} */
      let items = [];
      const asked = async () => {
        const page = await read("/v1/inbox");
        items = (page?.items ?? []).filter((/** @type {any} */ item) => item?.session === session && item.state === "open" && item.kind?.kind === "permission");
        return items.length > 0;
      };
      await hold(
        bounds.turn,
        [...stands, ["Hive shows no question of permission of the session", asked]],
        [over, ["the file was written and nobody was asked", () => stage.written() !== null], ["the turn ended and nobody was asked", (seen) => of(seen, "turn.ended").length >= turns]],
      );
      const [item] = items;
      if (items.length > 1 || !showsCall(item)) throw new Fault("the question that Hive shows is not that of the one call that the step asks for, so the canary answered nothing");
      if (stage.written() !== null) throw new Fault("the file was written before the permission was given");
      act(["answer", item.item, "yes", "--yes"]);
      /** The harness's id of the call that was asked, which the log holds with the question. */
      const call = (/** @type {Seen} */ seen) => of(seen, "permission.requested").at(-1)?.data?.harness_id ?? "";
      const given = async () => {
        const answer = (await read(`/v1/inbox/${item.item}`))?.item;
        return answer?.state === "answered" && answer.answer?.by?.kind === "person" && answer.answer.went?.kind === "reached";
      };
      await hold(
        bounds.turn,
        [
          ["Hive does not say that the person's answer reached the session", given],
          ["the file of the step does not hold its word", () => (stage.written() ?? "").trim() === WRITTEN.word],
          ...ended(turns),
          ["the harness's own file does not hold one result of the call, and that without an error", (seen) => resultsOf(seen, call(seen)).length === 1 && resultsOf(seen, call(seen))[0].is_error !== true],
          ["the log does not hold one question of permission and one answer of the person", (seen) => of(seen, "permission.requested").length === 1 && byPerson(seen, "needs_you.answered")],
        ],
        [over, ["the session asked for a permission again after the answer", async () => (await asked()) && items.some((one) => one.item !== item.item)]],
      );
      await priced(requests);
    },
    interrupt: async () => {
      let before = await look();
      // A turn that an earlier step left open is the one to interrupt.
      if (before.state === "idle") {
        const { stands, turns } = await prompt(TOLD.interrupt);
        before = await hold(bounds.running, [...stands, ["Hive does not say that the session is at work", (seen) => seen.state === "running"]], [over, ["the turn ended before the canary could interrupt it", (seen) => of(seen, "turn.ended").length >= turns]]);
      }
      const turns = of(before, "turn.ended").length + 1;
      act(["steer", "pause", /** @type {string} */ (session), "--json"]);
      await hold(
        bounds.interrupt,
        [
          ["the log does not hold the interrupt once as the person's", (seen) => byPerson(seen, "session.interrupted")],
          ...ended(turns),
          ["the log does not say that the turn was interrupted", (seen) => of(seen, "turn.ended").at(-1)?.data?.cause?.kind === "interrupted"],
          ["the harness's own file does not hold the interrupt", (seen) => seen.transcript.some((line) => textsOf(line).some((text) => text.startsWith(INTERRUPTED)))],
          ["the keeper or the harness of the session does not run after the interrupt", () => both(alive())],
        ],
        [["the interrupt ended the session", over[1]]],
      );
      // A turn that is cut off may leave no request that Hive counts.
      await priced(null);
    },
    stop: async () => {
      act(["steer", "stop", /** @type {string} */ (session), "--yes", "--json"]);
      /** @type {Row[]} */
      const rows = [
        ["Hive does not say that the session ended", (seen) => seen.state === "ended"],
        ["the log does not hold one end of the session as a stop of the person", (seen) => byPerson(seen, "session.ended") && of(seen, "session.ended")[0].data?.cause?.kind === "stopped"],
        ["the keeper or the harness of the session runs on after the stop", () => alive().length === 0],
        ["a process that names a folder of the bench, and that Hive does not name, runs on after the stop", () => others(alive()).length === 0],
      ];
      await hold(bounds.stop, rows, [], false);
      stopped = true;
    },
  };

  /** Waits until no process of the session and no other of the bench runs, and gives those that still do at the bound. */
  const gone = async () => {
    const end = clock.now() + bounds.stop;
    for (;;) {
      const ours = alive();
      const left = { ours, others: others(ours) };
      if (ours.length + left.others.length === 0 || clock.now() >= end) return left;
      await clock.after(EVERY);
    }
  };

  /** Stops whatever a launch left, also one that no answer named, and ends by force what Hive's record names of it. */
  const cleared = async () => {
    learn();
    try {
      stage.run(["steer", "stop", "--all", "--yes"]);
    } catch {
      // What runs on is ended below.
    }
    const left = await gone();
    found.left = left.ours.length;
    for (const one of left.ours) stage.end(one);
    const after = left.ours.length > 0 ? await gone() : left;
    found.stuck = after.ours.length;
    found.others = after.others.map(({ id }) => id);
  };

  /** @type {string | null} */
  let none = null;
  try {
    until = clock.now() + bounds.whole;
    const steer = steerOf(await read("/daemon/steer"), stage.was);
    if (steer.stands === "off") return notRun(STEER_OFF);
    if (steer.stands === "unknown") none = steer.why;
    else for (const one of stage.naming()) before.add(nameOf(one));
    for (const step of found.steps) {
      if (none !== null) {
        step.why = `not tried: ${none}`;
        continue;
      }
      mark = session === null ? 0 : (await look()).events.length;
      try {
        await does[/** @type {(typeof STEPS)[number]} */ (step.name)]();
        step.ok = true;
      } catch (error) {
        if (error instanceof Skip) return Object.assign(found, { skipped: error.message });
        // Only the canary's own words are written down: another error is named, and not quoted.
        step.ok = false;
        step.why = error instanceof Fault ? error.message : "the canary itself failed in this step";
        if (session === null) none = "no session was launched";
        else if (error instanceof Fault && error.all) none = "the steps ended before it";
      }
    }
    if (found.steps[0].ok === null) [found.steps[0].ok, found.steps[0].why] = [false, none];
  } catch {
    found.steps[0].ok = false;
    found.steps[0].why ??= "the canary itself failed in these steps";
  } finally {
    if (attempted && !stopped) {
      try {
        await cleared();
      } catch {
        found.stuck = Math.max(found.stuck, 1);
      }
    }
  }
  return found;
}

/**
 * Whether the launched steps are a finding: a step failed, or something of the session ran on. Steps
 * that were skipped are none by themselves.
 * @param {Launched} found
 * @returns {boolean}
 */
export const isFinding = (found) => found.left > 0 || found.stuck > 0 || found.others.length > 0 || found.steps.some((step) => step.ok === false);

/**
 * What the launched steps found, a line each, in the canary's own words.
 * @param {Launched} found
 * @returns {string[]}
 */
export function linesOf(found) {
  const lines = found.skipped !== null ? [found.skipped] : found.steps.map((step) => `${step.name}: ${step.ok === true ? "as it has to be" : step.ok === false ? `failed: ${step.why}` : step.why}`);
  if (found.left > 0) lines.push(`${found.left} ${found.left === 1 ? "process" : "processes"} of the session ran on after the stop, and the canary ended ${found.left === 1 ? "it" : "them"} by force`);
  if (found.stuck > 0) lines.push(`${found.stuck} of what the session started may still run`);
  if (found.others.length > 0) lines.push(`what names a folder of the bench, and is not named by Hive, runs on, and the canary ended none of it: the ${found.others.length === 1 ? "process" : "processes"} ${found.others.join(", ")}`);
  return lines;
}

/** The account of the night, by an invented id: it pays by a key, as the canary never uses a subscription. */
const ACCOUNT = "01938000-0000-7000-8000-0000000c4a78";

/** The cap of the steps as Hive's files write it. */
const DOLLARS = LAUNCHED_CAP / 1_000_000;

/**
 * The files of the home of Hive on the bench, by their paths in it:
 * - the project, which declares the workspace, since a launch into any other folder is refused. It is in the home
 *   alone, and its budget of a day is the cap of the steps, which Hive gives the harness as the harness's own;
 * - the accounts: one, whose key the file names by its handle alone, under the same budget;
 * - the rules, which set the router to `advise`. A home begins in shadow, where nothing is launched under a budget
 *   and the decision of a launch names no account.
 * @param {string} workspace by its real path: Hive gives a key to no folder that is named through a link
 * @param {string} profile the profile of the harness on the bench
 * @returns {{ path: string, text: string }[]}
 */
export const homeFiles = (workspace, profile) => [
  { path: `projects/${PROJECT.name}/project.toml`, text: `# The project of the canary's bench. Its id is invented.\nid = "${PROJECT.id}"\n\n[[workspace]]\npath = '${workspace.replace(/\\/g, "/")}'\n\n[limits]\nbudget_per_day_usd = ${DOLLARS}\n` },
  { path: "accounts.toml", text: accountsFile(profile) },
  { path: "rules.toml", text: '[router]\nlevel = "advise"\n' },
];

/** The accounts file of the bench. Its one profile is that of the bench, named whole. */
const accountsFile = (/** @type {string} */ profile) => `[[account]]\nid = "${ACCOUNT}"\nname = "canary"\nprovider = "anthropic"\nkind = "api"\nkey = "vault:anthropic/canary"\nbudget_per_day_usd = ${DOLLARS}\n\n  [[account.profile]]\n  harness = "claude-code"\n  config_dir = '${profile.replace(/\\/g, "/")}'\n`;
