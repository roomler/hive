#!/usr/bin/env node
// Usage: node tools/recount/main.mjs <command> [flags]
//
// The recount of the acceptance of phase 1: an independent count of a run's cost from the harness's
// own transcripts, held against what Hive shows. It runs on the person's node and reads files there.
// Nothing that it reads leaves the node; the one text that may is `published.md`, and only once the
// gate of `publish.mjs` has passed it.
//
// Commands:
//   recount  --session <id> [--session <id>]... [--projects <dir>] [--prices <toml>]... [--out <dir>]
//            The recount alone, from the transcripts of the given root sessions, by the harness's
//            ids of them, and of their workers.
//   compare  --run <id or name> [--projects <dir>] [--prices <toml>]... [--out <dir>]
//            The recount and Hive's side of the run, compared. The root sessions are those of the
//            run's tree whose transcripts lie under the folder of projects.
//   measure  --project <path or id> [--project ...]... [--repository <folder>] [--from <day>]
//            [--matches <json>] [--titles yes] [--finished <Bnn,Bnn>] [--plan <page>]
//            [--pause <ms>] [--format text|json]
//            The agent-hours and the cost of each block of the build, from the runs that Hive holds of
//            the projects, and the constants of the plan that would follow (`measure.mjs`). It reads
//            no transcript and writes no file, and it changes nothing of the plan: what it says goes to
//            the terminal, and holds numbers, days, the numbers of blocks and the names of tiers and
//            models. `--matches` is an object of JSON that gives a block for the harness's id of a
//            worker or a session, or for Hive's id of an agent, each id once and each block one of the
//            plan's: any other file is refused. `--finished` names the blocks that are
//            finished, without which no agent-hours of a unit are proposed; they are proposed where the
//            hours of those blocks are at least 80 % of themselves and of what is of no block.
//            `--titles yes` reads the titles of the sessions too; the daemon refuses them to an
//            agent, so a person calls it. `--from` leaves out the runs that started before the day,
//            and where it leaves out any, no agent-hours of a unit are proposed, since each block may
//            have begun in one. `--repository` leaves out the runs that were in checkouts of other
//            repositories alone, where a project holds such too; a run for a folder of which Hive
//            recorded no repository stays, as of no block but where a match names it.
//            `--pause` is the time before each request, 500 ms without it, so that the daemon answers
//            its hooks in between.
//
// `--projects` is the folder `projects/` of the harness: by default that of `CLAUDE_CONFIG_DIR`, or
// of `.claude` in the user's home folder. Without `--prices` the table that the checkout ships is
// read, with `prices.toml` of Hive's home laid over it where there is one, as Hive lays them; each
// `--prices` is laid over the one before it, the first over nothing.
//
// The results go to `<home>/recount/<n>/`, a new folder for each call, or to the folder that
// `--out` names, which is under Hive's home once both are resolved through every link and
// junction, or refused: `recount.json`, and for a comparison `hive.json`, `comparison.json` and
// `differences.jsonl`, which name what they read and stay in the home on the node, and
// `published.md`, which names nothing.
//
// What it says on the terminal names no path, id or name either: the home is `<home>`, a route of
// the API is its template, a code of a refusal of the API is one that the API document names or
// `unknown`, a file that does not read is named by its kind and its ordinal, and a table that does
// not read by its kind and its line, never by its text. What it may still repeat is the caller's
// own: the names of an `--out` folder under the home, which the caller typed.
//
// `measure` exits 0 where a block was matched, 1 where none was, and 2 and 3 as the others.
//
// The others exit 0 where the verdict is `within`, 1 where it is `outside`, `unexplained` or
// `nothing_compared`, 2 on a wrong call, 3 where a side could not be read: no daemon of the user's
// own, a session whose transcript is missing or found twice, a file or a table that does not read,
// results that could not be written, and 4 where the gate refused the published table, which is
// then not written, and the verdict is said all the same.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { NotTable, laidOver, readTable } from "./prices.mjs";
import { filesOf, findSessions, projectsOf, readText } from "./files.mjs";
import { recount } from "./recount.mjs";
import { NotAnswered, client, doorOf, historyOf, homeOf, sideOf, whoAmI } from "./hive.mjs";
import { NotPlan, measure, planOf, proposal, says } from "./measure.mjs";
import { compare } from "./compare.mjs";
import { hold, namesOf, table } from "./publish.mjs";

/** The ways that the program ends. */
export const EXIT = { within: 0, outside: 1, usage: 2, unread: 3, refused: 4 };

/** The commands, with the flags that each takes and those that it needs. */
export const COMMANDS = {
  recount: { takes: ["session", "projects", "prices", "out"], needs: ["session"] },
  compare: { takes: ["run", "projects", "prices", "out"], needs: ["run"] },
  measure: { takes: ["project", "repository", "from", "matches", "titles", "finished", "plan", "pause", "format"], needs: ["project"] },
};

/** The table that the checkout ships (decision D10 of #26). */
export const SHIPPED = new URL("../../crates/hive-registry/src/kinds/prices/shipped.toml", import.meta.url);

/** The plan's page, which holds the size of each block and the constants of now. */
export const PLAN = new URL("../../docs/plan.md", import.meta.url);

/** The pause before each request of `measure`, in milliseconds. */
export const PAUSE_MS = 500;

/** The usage, for a wrong call. */
const USAGE = "Usage: node tools/recount/main.mjs recount --session <id>... | compare --run <id or name>, with [--projects <dir>] [--prices <toml>]... [--out <dir>] | measure --project <path or id>... [--repository <folder>] [--from <day>] [--matches <json>] [--titles yes] [--finished <Bnn,Bnn>] [--plan <page>] [--pause <ms>] [--format text|json]\n";

/**
 * The flags of a call, as `--name value` pairs, a flag that is given twice kept in order.
 * @param {string[]} argv
 * @returns {{ command: keyof typeof COMMANDS | null, flags: Record<string, string[]>, wrong: string[] }}
 */
export function parse(argv) {
  const [command = "", ...rest] = argv;
  /** @type {Record<string, string[]>} */
  const flags = {};
  /** @type {string[]} */
  const wrong = [];
  const known = Object.hasOwn(COMMANDS, command) ? COMMANDS[/** @type {keyof typeof COMMANDS} */ (command)] : null;
  for (let at = 0; at < rest.length; at += 2) {
    const name = rest[at];
    const value = rest[at + 1];
    if (!name.startsWith("--") || value === undefined || value.startsWith("--")) {
      wrong.push(name);
      at -= 1;
      continue;
    }
    if (known !== null && !known.takes.includes(name.slice(2))) {
      wrong.push(name);
      continue;
    }
    (flags[name.slice(2)] ??= []).push(value);
  }
  if (known !== null) for (const need of known.needs) if (!flags[need]) wrong.push(`--${need}`);
  return { command: known === null ? null : /** @type {keyof typeof COMMANDS} */ (command), flags, wrong };
}

/** JSON with every bigint as its text, and a map as an object. */
const json = (/** @type {unknown} */ value) => JSON.stringify(value, (_, v) => (typeof v === "bigint" ? v.toString() : v instanceof Map ? Object.fromEntries(v) : v instanceof Set ? [...v] : v), 2);

/**
 * A new folder for the results of one call under `<home>/recount/`, numbered after the last.
 * @param {string} home
 */
export function newFolder(home) {
  const under = path.join(home, "recount");
  fs.mkdirSync(under, { recursive: true });
  const last = fs
    .readdirSync(under)
    .filter((name) => /^\d+$/.test(name))
    .reduce((n, name) => Math.max(n, Number(name)), 0);
  const folder = path.join(under, String(last + 1));
  fs.mkdirSync(folder);
  return folder;
}

/** What a table that does not read is said to be, without the reader's why, which may quote its text. */
export const NO_TABLE = "it does not read as a price table";

/** A file that does not read, said by its kind and its ordinal, with what went wrong and no path. */
class Unread extends Error {
  /**
   * @param {string} what such as "the home's table" or "transcript 3 of 40"
   * @param {unknown} error
   */
  constructor(what, error) {
    const line = error instanceof NotTable && error.line !== null ? `, line ${error.line}` : "";
    super(`${what}${line}: ${error instanceof NotTable ? NO_TABLE : kindOf(error)}`);
  }
}

/**
 * What went wrong, by its code alone, never by a message that may hold a path.
 * @param {unknown} error
 */
function kindOf(error) {
  const code = /** @type {{ code?: unknown }} */ (error)?.code;
  return typeof code === "string" ? code : "it is no plain file, or it does not open";
}

/**
 * The table of the call: the given files laid over each other, or the shipped table with the home's.
 * @param {string[] | undefined} given
 * @param {string} home
 */
function tableOf(given, home) {
  const own = path.join(home, "prices.toml");
  const files =
    given?.map((file, index) => ({ file, what: `the table of --prices number ${index + 1}` })) ??
    [{ file: fileURLToPath(SHIPPED), what: "the shipped table" }, ...(fs.existsSync(own) ? [{ file: own, what: "the home's table" }] : [])];
  return files
    .map(({ file, what }) => {
      try {
        return readTable(fs.readFileSync(file, "utf8"), file);
      } catch (error) {
        throw new Unread(what, error);
      }
    })
    .reduce((under, over) => laidOver(over, under));
}

/**
 * A folder of the results as the terminal may say it: under `<home>`, with `/` between its names.
 * @param {string} home
 * @param {string} folder
 */
const said = (home, folder) => ["<home>", ...path.relative(home, folder).split(path.sep)].join("/");

/**
 * The real path of a folder, whether it is there or not: the nearest of its folders that is there,
 * resolved through every link and junction, and after it the names that are not there, which hold
 * no link. A link that leads nowhere is not followed but refused, with the error of the system.
 * @param {string} folder
 * @returns {string}
 */
export function realOf(folder) {
  const whole = path.resolve(folder);
  /** @type {string[]} */
  const rest = [];
  for (let at = whole; ; ) {
    try {
      return path.join(fs.realpathSync.native(at), ...rest);
    } catch (error) {
      const code = /** @type {{ code?: unknown }} */ (error)?.code;
      if (code !== "ENOENT" || fs.lstatSync(at, { throwIfNoEntry: false }) !== undefined) throw error;
      const up = path.dirname(at);
      if (up === at) return whole;
      rest.unshift(path.basename(at));
      at = up;
    }
  }
}

/**
 * The real paths of the home and of a folder, where the folder is under the home and not the home
 * itself once both are resolved through every link and junction; null where it is not, or where
 * either does not resolve.
 * @param {string} home
 * @param {string} folder
 * @returns {{ home: string, folder: string } | null}
 */
function underHome(home, folder) {
  let real;
  try {
    real = { home: realOf(home), folder: realOf(folder) };
  } catch {
    return null;
  }
  const rel = path.relative(real.home, real.folder);
  return rel !== "" && !path.isAbsolute(rel) && rel !== ".." && !rel.startsWith(`..${path.sep}`) ? real : null;
}

/** What is said where the home holds no door of the user's own. */
const NO_DOOR = "there is no daemon of the user's own: no api.json of the user's own in Hive's home\n";

/** Why Hive's side does not read, without a name, a path or an id. */
const notRead = (/** @type {unknown} */ error) =>
  error instanceof NotAnswered ? `${routeOf(error.route)}: ${error.why}` : `an answer of another shape than the API document gives (${error instanceof Error ? error.name : typeof error})`;

/** A route of the API as the terminal may say it: the run by its template. */
const routeOf = (/** @type {string} */ route) => route.replace(/^\/v1\/runs\/[^/?]+/, "/v1/runs/{run}");

/**
 * What a caller's matches say, by id, or null where they do not read as such or name an id twice.
 * @param {string} text
 * @returns {Record<string, string> | null}
 */
function matchesIn(text) {
  try {
    const given = JSON.parse(text);
    const fits = typeof given === "object" && given !== null && !Array.isArray(given) && Object.values(given).every((block) => typeof block === "string" && /^B\d{2}$/.test(block));
    // Of an id that stands twice the last would win unsaid, so the keys of the text are counted: each
    // string of it, taken whole, behind which a colon stands.
    const keys = [...text.matchAll(/"(?:[^"\\]|\\.)*"(\s*:)?/g)].filter((one) => one[1] !== undefined);
    return fits && keys.length === Object.keys(given).length ? given : null;
  } catch {
    return null;
  }
}

/**
 * The command `measure`: reads Hive's history and says what it measured. It writes no file.
 * @param {Record<string, string[]>} flags
 * @param {Io} io
 * @returns {Promise<number>}
 */
async function measured(flags, io) {
  const one = (/** @type {string} */ name) => flags[name]?.[0];
  const finished = one("finished")?.split(",") ?? null;
  const pause = one("pause") ?? String(PAUSE_MS);
  const wrong = [
    one("from") !== undefined && !/^\d{4}-\d{2}-\d{2}$/.test(one("from") ?? "") && "--from",
    one("titles") !== undefined && one("titles") !== "yes" && "--titles",
    finished !== null && !finished.every((id) => /^B\d{2}$/.test(id)) && "--finished",
    !/^\d{1,5}$/.test(pause) && "--pause",
    !["text", "json"].includes(one("format") ?? "text") && "--format",
  ].filter((flag) => flag !== false);
  if (wrong.length > 0) {
    io.err(`${wrong.join(", ")} does not read\n${USAGE}`);
    return EXIT.usage;
  }
  let plan;
  /** @type {Record<string, string> | null} */
  let given = {};
  try {
    plan = planOf(fs.readFileSync(one("plan") ?? PLAN, "utf8"));
    const matches = one("matches");
    if (matches !== undefined) given = matchesIn(fs.readFileSync(matches, "utf8"));
  } catch (error) {
    io.err(`the plan's page or the file of matches does not read: ${error instanceof NotPlan ? error.message : kindOf(error)}\n`);
    return EXIT.unread;
  }
  if (given === null) {
    io.err("the file of matches is no object that gives each id, once, a block such as B08\n");
    return EXIT.unread;
  }
  const strange = (/** @type {string[]} */ blocks) => blocks.filter((block) => !Object.hasOwn(plan.blocks, block)).length;
  if (strange(Object.values(given)) > 0) {
    io.err(`${strange(Object.values(given))} of the given matches name a block that the plan does not hold\n`);
    return EXIT.unread;
  }
  if (strange(finished ?? []) > 0) {
    io.err(`--finished names ${strange(finished ?? [])} blocks that the plan does not hold\n`);
    return EXIT.usage;
  }
  const door = doorOf(homeOf(io.env, io.userHome), io.uid === undefined ? undefined : { uid: io.uid });
  if (door === null) {
    io.err(NO_DOOR);
    return EXIT.unread;
  }
  let history;
  try {
    history = await historyOf(client(door), { projects: flags.project, repository: one("repository") ?? null, from: one("from") ?? null, titles: one("titles") === "yes", ids: one("matches") !== undefined, pause: () => new Promise((done) => setTimeout(done, Number(pause))) });
  } catch (error) {
    io.err(`Hive's side does not read: ${notRead(error)}\n`);
    return EXIT.unread;
  }
  const result = measure(history.runs, plan, given, history);
  const proposed = proposal(result, plan, finished);
  io.out(one("format") === "json" ? json({ measured: result, proposal: proposed }) + "\n" : says(result, proposed, plan));
  return Object.keys(result.blocks).length > 0 ? EXIT.within : EXIT.outside;
}

/** @typedef {{ env: Record<string, string | undefined>, userHome: string, out: (s: string) => void, err: (s: string) => void, uid?: number | null }} Io */

/**
 * Runs one call and gives its exit code.
 * @param {string[]} argv
 * @param {Io} io
 * @returns {Promise<number>}
 */
export async function main(argv, io) {
  const call = parse(argv);
  if (!call.command || call.wrong.length) {
    io.err(USAGE);
    return EXIT.usage;
  }
  if (call.command === "measure") return measured(call.flags, io);
  const home = homeOf(io.env, io.userHome);
  const given = call.flags.out === undefined ? null : underHome(home, call.flags.out[0]);
  if (call.flags.out !== undefined && given === null) {
    io.err("--out names a folder under Hive's home: the results stay in the home on the node\n");
    return EXIT.usage;
  }
  // Where the results go, and the home that the terminal says it under.
  const shown = given?.home ?? home;
  const projects = call.flags.projects?.[0] ?? projectsOf(io.env, io.userHome);
  let prices;
  try {
    prices = tableOf(call.flags.prices, home);
  } catch (error) {
    io.err(`the price table does not read: ${error instanceof Unread ? error.message : kindOf(error)}\n`);
    return EXIT.unread;
  }

  /** @type {import("./hive.mjs").Side | null} */
  let side = null;
  /** @type {string[]} */
  let sessions = call.flags.session ?? [];
  if (call.command === "compare") {
    const door = doorOf(home, io.uid === undefined ? undefined : { uid: io.uid });
    if (door === null) {
      io.err(NO_DOOR);
      return EXIT.unread;
    }
    try {
      side = await sideOf(client(door), call.flags.run[0]);
    } catch (error) {
      io.err(`Hive's side does not read: ${notRead(error)}\n`);
      return EXIT.unread;
    }
    sessions = side.sessions.map((view) => view?.session?.harness_id).filter((id) => typeof id === "string");
  }

  let found;
  /** @type {import("./files.mjs").File[]} */
  const files = [];
  /** @type {{ file: import("./files.mjs").File, text: string }[]} */
  const texts = [];
  try {
    found = findSessions(projects, sessions);
    for (const [index, file] of found.found.entries()) {
      try {
        files.push(...filesOf(file));
      } catch (error) {
        throw new Unread(`the transcript of session ${index + 1} of ${found.found.length}`, error);
      }
    }
    const workers = new Set(files.map((file) => file.worker));
    found.missing = found.missing.filter((id) => !workers.has(id));
    // A session of the run whose transcript is missing or found twice stops a comparison as it
    // stops a recount: the two sides would not be of the same requests.
    if (found.missing.length > 0 || found.twice.length > 0) {
      io.err(`${found.missing.length} sessions have no transcript and ${found.twice.length} have two under the folder of projects\n`);
      return EXIT.unread;
    }
    for (const [index, file] of files.entries()) {
      try {
        texts.push({ file, text: readText(file.path) });
      } catch (error) {
        throw new Unread(`transcript ${index + 1} of ${files.length}`, error);
      }
    }
  } catch (error) {
    io.err(`a transcript does not read: ${error instanceof Unread ? error.message : kindOf(error)}\n`);
    return EXIT.unread;
  }
  const counted = recount(texts, prices);
  /** @type {string} */
  let out;
  /** @type {import("./compare.mjs").Comparison | null} */
  let comparison = null;
  try {
    out = given === null ? newFolder(home) : given.folder;
    fs.mkdirSync(out, { recursive: true });
    fs.writeFileSync(path.join(out, "recount.json"), json({ ...counted, missing: found.missing, twice: found.twice }));
    if (side !== null) {
      comparison = compare(counted, side, prices);
      fs.writeFileSync(path.join(out, "hive.json"), json(side));
      fs.writeFileSync(path.join(out, "comparison.json"), json(comparison));
      fs.writeFileSync(path.join(out, "differences.jsonl"), comparison.differences.map((d) => JSON.stringify(d, (_, v) => (typeof v === "bigint" ? v.toString() : v))).join("\n") + (comparison.differences.length ? "\n" : ""));
    }
  } catch (error) {
    io.err(`the results could not be written in the home: ${kindOf(error)}\n`);
    return EXIT.unread;
  }
  if (side === null || comparison === null) {
    io.out(`${counted.total.requests} requests, ${counted.total.unpriced} of unknown cost, ${counted.total.micros} micro-dollars; the results are in ${said(shown, out)}\n`);
    return EXIT.within;
  }

  const published = table(comparison, { hive: side.build, harness: counted.seen.versions, asOf: prices.asOf }, prices.models);
  const { user, computer } = whoAmI();
  const names = namesOf({
    paths: [...files.map((file) => file.path), projects, home, side.projectPath ?? ""],
    folders: counted.seen.folders,
    branches: counted.seen.branches,
    ids: [
      ...sessions,
      ...files.flatMap((file) => [file.session, file.worker ?? ""]),
      ...counted.requests.map((r) => r.id),
      ...side.requests.flatMap((r) => [r.id, r.event, r.agent ?? "", r.session ?? ""]),
      ...side.agents.map((view) => view?.agent?.id ?? ""),
      ...side.sessions.map((view) => view?.session?.id ?? ""),
      side.run?.id ?? "",
      side.run?.project ?? "",
      side.node ?? "",
      side.person ?? "",
    ],
    names: [side.run?.name ?? "", ...side.agents.map((view) => view?.agent?.name ?? ""), ...side.agents.map((view) => view?.agent?.role ?? "")].filter((name) => typeof name === "string"),
    user,
    computer,
  });
  const findings = hold(published, names, prices.models);
  if (findings.length > 0) {
    // The verdict is one of the program's own words, so it is said where the table is not published.
    io.err(`the verdict: ${comparison.verdict}; the gate refused the published table: ${findings.map((f) => `line ${f.line}, a ${f.what}`).join("; ")}. Nothing was published; the results are in ${said(shown, out)}\n`);
    return EXIT.refused;
  }
  try {
    fs.writeFileSync(path.join(out, "published.md"), published);
  } catch (error) {
    io.err(`the results could not be written in the home: ${kindOf(error)}\n`);
    return EXIT.unread;
  }
  io.out(`the verdict: ${comparison.verdict}; the results are in ${said(shown, out)}, and the table to publish is published.md there\n`);
  return comparison.verdict === "within" ? EXIT.within : EXIT.outside;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const os = await import("node:os");
  process.exitCode = await main(process.argv.slice(2), {
    env: process.env,
    userHome: os.homedir(),
    out: (s) => process.stdout.write(s),
    err: (s) => process.stderr.write(s),
  });
}
