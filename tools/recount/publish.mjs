// What of a comparison may leave the person's node, and the gate that holds a text before it does.
//
// The repository and its tickets are public, and the transcripts never leave the node. So a table
// that is posted holds numbers, the words of its template, the models that the price table names,
// the versions of Hive and of the harness, and ordinals. An agent is `agent 1` for the first root
// and `agent 2` on in the order of its money, with the word `coordinator` for a root and `worker`
// for the rest; no name, role or id of it. A model that the table does not name is
// `an unlisted model` with an ordinal. A version is printed only where it is of the form `1.2.3`,
// of three numbers, which Hive's builds and the harness's versions are; any other, an address of
// four numbers among them, is printed as `unknown-version`, and counted.
//
// The gate holds the text once more before it is written to the file that leaves. It is an
// allow-list of shapes: once the models of the table and the products that the docs name are taken
// out, every word of every line is a number, a sum of dollars, a share, a day, a version of the form
// above, or a word of the program's own, which are the words of the template, the causes and the
// verdicts, and no other. A word of any other shape fails it. Behind it a second net fails on every
// name, id and path that the run read (the segments of the paths of its files and of its working
// folders and of the folder of its project, its branches, the ids of its sessions, workers,
// requests, agents and runs, of the node and of the person of the home, the names of its agents and
// its run, the user's name and the computer's name), written with its digits grouped by commas,
// points or spaces or not grouped, on a text shaped as an id, and on a text shaped as a path. A
// failing gate writes nothing.

import { dollars } from "./money.mjs";
import { CAUSES, VERDICTS, within } from "./compare.mjs";

/** @typedef {import("./compare.mjs").Comparison} Comparison */
/** @typedef {import("./compare.mjs").Row} Row */
/** @typedef {import("./recount.mjs").Amounts} Amounts */

/**
 * @typedef {object} Finding
 * @property {number} line from 1
 * @property {"text" | "name" | "id" | "path"} what `text` for a word of no shape that the gate takes
 */

/** The names shorter than this are not searched for, but the user's and the computer's. */
export const SHORTEST = 5;

/** The user's and the computer's names are searched for from this length. */
export const SHORTEST_OWN = 3;

/** The products that the docs name, which a published table may name. */
export const PRODUCTS = ["Claude Code", "Hive"];

/** A text shaped as an id: a UUID, or a run of 20 letters, digits, `_` and `-` that holds a digit. */
const ID = /[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}|(?=[A-Za-z0-9_-]*\d)[A-Za-z0-9_-]{20,}/;

/** A text shaped as a path: a drive, a share, a home, or two names joined by a separator. */
const PATH = /[A-Za-z]:[\\/]|\\\\|~[\\/]|(?:^|[\s(`"'])[\\/][A-Za-z0-9._-]|[A-Za-z0-9._-][\\/][A-Za-z0-9._-]/;

/** A version that may be published: three numbers joined by points, as Hive's builds and the harness's versions are. */
export const VERSION = /^\d+\.\d+\.\d+$/;

/** What a version that is not of that form is published as. */
export const UNKNOWN_VERSION = "unknown-version";

/**
 * The shapes of a word that the gate takes, after the models and products are taken out: a number
 * or a sum of dollars, with its digits grouped by commas or not, its sign and its places; a day; a
 * version; a share's sign; and the marks of a table of Markdown.
 */
const SHAPES = [/^-?\$?-?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?$/, /^\d{4}-\d{2}-\d{2}$/, VERSION, /^[|#%-]+$/];

/** The phrases that the template writes, from which the words of the program are taken. */
const SAY = {
  title: "## The recount of the run",
  verdict: "The verdict:",
  live: "The run had not ended when it was compared.",
  ended: "The run had ended when it was compared.",
  unpriced: "Hive's own cost table was not read.",
  nothing: "Neither side holds a request of known cost, so nothing was compared.",
  versions: "Hive, Claude Code, the price table as of",
  noVersion: "of no version read",
  unknownVersions: "for versions of another form",
  run: "### The run",
  all: "all",
  transcripts: "the transcripts alone, without the side requests",
  moneyHead: "| | Hive | Hive's requests, priced by the recount | the recount | difference | requests | of unknown cost | within |",
  none: "none",
  against: "against",
  yes: "yes",
  no: "no",
  noBase: "no base",
  byClass: "### By class of tokens",
  classHead: "| class | Hive | Hive's requests | the recount | difference | money of Hive's requests | money of the recount | within |",
  classes: "input output cache reads cache writes of minutes another class",
  byModel: "### By model",
  unlisted: "an unlisted model",
  byAgent: "### By agent",
  agents: "no agent, agent, coordinator, worker",
  causes: "### The differences by cause",
  causeHead: "| cause | count | dollars |",
};

/** The models and products of a line taken out, longest first, so that a name inside one is not found. */
const takeOut = (/** @type {string} */ line, /** @type {string[]} */ allowed) => {
  let out = line.toLowerCase();
  for (const word of allowed) out = out.split(word).join(" ");
  return out;
};

/** The words of a line: split at spaces and at the bars of a table, without the marks around them. */
const wordsOf = (/** @type {string} */ line) =>
  line
    .split(/[\s|]+/)
    .map((word) => word.replace(/^[("]+/, "").replace(/[.,:;)"]+$/, ""))
    .filter((word) => word !== "");

/** The products, in lower case, longest first. */
const PRODUCT_WORDS = PRODUCTS.map((p) => p.toLowerCase()).sort((a, b) => b.length - a.length);

/** The words of the program's own: of its template, its causes and its verdicts. */
export const WORDS = new Set([...Object.values(SAY), ...CAUSES, ...VERDICTS, UNKNOWN_VERSION].flatMap((phrase) => wordsOf(takeOut(phrase, PRODUCT_WORDS))));

/**
 * Every name, id and path segment that a run read, to search a text for, in lower case.
 * @param {{ paths: string[], folders: string[], branches: string[], ids: string[], names: string[], user: string, computer: string }} read
 * @returns {Set<string>}
 */
export function namesOf(read) {
  /** @type {Set<string>} */
  const names = new Set();
  /** @param {string} name @param {number} shortest */
  const put = (name, shortest) => {
    const lower = name.trim().toLowerCase();
    if (lower.length >= shortest) names.add(lower);
  };
  for (const whole of [...read.paths, ...read.folders]) {
    put(whole, SHORTEST);
    for (const segment of whole.split(/[\\/]/)) {
      put(segment, SHORTEST);
      // A name of a file is also searched for without its ending.
      const dot = segment.lastIndexOf(".");
      if (dot > 0) put(segment.slice(0, dot), SHORTEST);
    }
  }
  for (const name of [...read.branches, ...read.ids, ...read.names]) put(name, SHORTEST);
  put(read.user, SHORTEST_OWN);
  put(read.computer, SHORTEST_OWN);
  return names;
}

/**
 * What of the names, ids and paths a text holds. Nothing where it may leave.
 * @param {string} text
 * @param {Set<string>} names in lower case
 * @param {Set<string>} models the spellings that the price table names, which may stand
 * @returns {Finding[]}
 */
export function hold(text, names, models) {
  const allowed = [...models, ...PRODUCTS].map((m) => m.toLowerCase()).sort((a, b) => b.length - a.length);
  /** @type {Finding[]} */
  const findings = [];
  text.split("\n").forEach((raw, index) => {
    // What may stand is taken out first, so that a name inside it is not found there.
    const line = takeOut(raw, allowed);
    const line1 = index + 1;
    // The allow-list: every word is of a shape that the gate takes.
    if (!wordsOf(line).every((word) => WORDS.has(word) || SHAPES.some((shape) => shape.test(word)))) findings.push({ line: line1, what: "text" });
    // The second net: what the run read, with the digits of a number grouped by a comma, a point or
    // a space, or not grouped.
    const ungrouped = line.replace(/(\d)[,.\s](?=\d)/g, "$1");
    if ([...names].some((name) => line.includes(name) || ungrouped.includes(name))) findings.push({ line: line1, what: "name" });
    if (ID.test(line)) findings.push({ line: line1, what: "id" });
    if (PATH.test(line)) findings.push({ line: line1, what: "path" });
  });
  return findings;
}

/**
 * The versions that may be published, each once, and how many others there were.
 * @param {string[]} versions
 * @returns {{ kept: string[], others: number }}
 */
export function versionsOf(versions) {
  const kept = [...new Set(versions.filter((v) => VERSION.test(v)))];
  return { kept, others: new Set(versions.filter((v) => !VERSION.test(v))).size };
}

/** @param {bigint} micros */
const usd = (micros) => `$${dollars(micros, 2)}`;

/**
 * The difference of two figures as a share of the second, to a tenth of a per cent.
 * @param {bigint} a
 * @param {bigint} b
 */
function share(a, b) {
  if (b === 0n) return a === 0n ? "0 %" : SAY.noBase;
  const tenths = ((a - b) * 1000n) / (b < 0n ? -b : b);
  const sign = tenths < 0n ? "-" : "";
  const size = tenths < 0n ? -tenths : tenths;
  return `${sign}${size / 10n}.${size % 10n} %`;
}

/** @param {number} n */
const whole = (n) => n.toLocaleString("en");

/**
 * A line of a table of three figures.
 * @param {string} label
 * @param {Amounts | null} hive
 * @param {Amounts} held
 * @param {Amounts} recount
 * @param {boolean} ok
 */
function moneyLine(label, hive, held, recount, ok) {
  const judged = hive ?? held;
  return `| ${label} | ${hive === null ? SAY.none : usd(hive.micros)} | ${usd(held.micros)} | ${usd(recount.micros)} | ${share(judged.micros, recount.micros)} | ${whole(judged.requests)} ${SAY.against} ${whole(recount.requests)} | ${whole(judged.unpriced)} ${SAY.against} ${whole(recount.unpriced)} | ${ok ? SAY.yes : SAY.no} |`;
}

/** The head of a table of three figures. */
const MONEY_HEAD = [SAY.moneyHead, "|---|---|---|---|---|---|---|---|"];

/**
 * The table of a comparison, in Markdown, to post on the ticket.
 * @param {Comparison} comparison
 * @param {{ hive: string, harness: string[], asOf: string }} versions
 * @param {Set<string>} models the spellings that the price table names
 * @returns {string}
 */
export function table(comparison, versions, models) {
  const lines = [SAY.title, ""];
  lines.push(`${SAY.verdict} ${comparison.verdict}. ${comparison.live ? SAY.live : SAY.ended} ${comparison.priced ? "" : SAY.unpriced}`.trim());
  if (comparison.verdict === "nothing_compared") lines.push(SAY.nothing);
  lines.push("");
  const hive = VERSION.test(versions.hive) ? versions.hive : UNKNOWN_VERSION;
  const harness = versionsOf(versions.harness);
  const others = `${whole(harness.others)} ${harness.others === 1 ? "version" : "versions"}`;
  const named = [...harness.kept, ...(harness.others > 0 ? [`${UNKNOWN_VERSION} for ${others} of another form`] : [])];
  lines.push(`Hive ${hive}, Claude Code ${named.length ? named.join(", ") : SAY.noVersion}, the price table as of ${versions.asOf}.`, "");
  const { total } = comparison;
  const judged = total.hive ?? total.held;
  lines.push(SAY.run, "", ...MONEY_HEAD, moneyLine(SAY.all, total.hive, total.held, total.recount, total.within));
  // The transcripts alone stand beside, without the side requests (D3); the verdict holds on the line above.
  lines.push(moneyLine(SAY.transcripts, total.hive, total.held, comparison.transcripts, within(judged.micros, comparison.transcripts.micros)), "");

  lines.push(SAY.byClass, "", SAY.classHead, "|---|---|---|---|---|---|---|---|");
  for (const row of comparison.byClass) {
    const label = row.key.startsWith("cache_write:") ? `cache writes of ${Number(row.key.split(":")[1]) / 60_000} minutes` : { input: "input", output: "output", cache_read: "cache reads" }[row.key] ?? "another class";
    const judgedTokens = row.hive ?? row.held;
    lines.push(`| ${label} | ${row.hive === null ? SAY.none : whole(row.hive)} | ${whole(row.held)} | ${whole(row.recount)} | ${share(BigInt(judgedTokens), BigInt(row.recount))} | ${usd(row.heldMicros)} | ${usd(row.recountMicros)} | ${row.within ? SAY.yes : SAY.no} |`);
  }
  lines.push("");

  let unlisted = 0;
  /** @type {Map<string, string>} */
  const modelNames = new Map();
  lines.push(SAY.byModel, "", ...MONEY_HEAD);
  for (const row of comparison.byModel) {
    if (!modelNames.has(row.key)) modelNames.set(row.key, models.has(row.key) ? row.key : `${SAY.unlisted} ${++unlisted}`);
    lines.push(moneyLine(/** @type {string} */ (modelNames.get(row.key)), row.hive, row.held, row.recount, row.within));
  }
  lines.push("");

  // Agents: the roots first, then the rest by the recount's money, each by an ordinal.
  const isRoot = (/** @type {Row} */ row) => row.key !== "" && comparison.roots[row.key] === null;
  const agents = [...comparison.byAgent].sort((a, b) => Number(isRoot(b)) - Number(isRoot(a)) || (b.recount.micros > a.recount.micros ? 1 : b.recount.micros < a.recount.micros ? -1 : 0));
  lines.push(SAY.byAgent, "", ...MONEY_HEAD);
  agents.forEach((row, index) => {
    const label = row.key === "" ? "no agent" : `agent ${index + 1}, ${isRoot(row) ? "coordinator" : "worker"}`;
    lines.push(moneyLine(label, row.hive, row.held, row.recount, row.within));
  });
  lines.push("");

  lines.push(SAY.causes, "", SAY.causeHead, "|---|---|---|");
  for (const cause of CAUSES) {
    const { count, micros } = comparison.byCause[cause];
    if (count > 0) lines.push(`| ${cause} | ${whole(count)} | ${usd(micros)} |`);
  }
  lines.push("");
  return lines.join("\n");
}
