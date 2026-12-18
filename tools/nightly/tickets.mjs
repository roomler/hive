// One ticket for each lane of the night that fails, and never one a night.
//
// The ticket of a lane carries the label `nightly` and, as the first line of its text, the marker
// `<!-- hive-nightly: <lane> -->`, by which the next night finds it. A night on which the lane fails
// writes the text of the ticket again, with the failures of that night and a link to its run, and
// comments only where the set of its failures changed since the text was last written, so that a
// lane that fails the same way for a week has one ticket and no comment after the first night. A
// night on which the lane passes closes its ticket with a comment. A lane that did not run that
// night leaves its ticket as it is.
//
// A ticket names a failure by the system and the test, as nextest names it, and holds nothing that
// a test printed: what a test printed is in the reports of the run, which the ticket links. A text
// lists at most LISTED failures, each cut at LONGEST characters, and then one line that counts the
// rest and names their set by a digest, so that a night on which hundreds of tests fail on four
// systems stays within the 65,536 characters of a text of GitHub and its set is still compared;
// the run lists them all.
//
// Only a run on the schedule on the main branch writes to the forge (record.mjs). Any other run
// reads the open tickets and says what it would do.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";

/** The associations to the repository of the author of a comment that speaks for it, as a member. */
export const MEMBERS = ["OWNER", "MEMBER", "COLLABORATOR"];

/** The lanes whose tickets accept a regression of a performance budget. */
export const ACCEPTING = ["budgets", "soak"];

/** The label of every ticket of the night. */
export const LABEL = "nightly";

/** The most failures that a text lists, and the most characters of one failure. */
export const LISTED = 150, LONGEST = 200;

/** The most failures that a comment lists as come and as gone, each. */
export const COMMENTED = 100;

/** @param {string} lane */
export const markerOf = (lane) => `<!-- hive-nightly: ${lane} -->`;

/**
 * The lane that the first line of the text of a ticket is marked for, or null.
 * @param {string | null | undefined} text
 */
export function laneOf(text) {
  const first = (text ?? "").split(/\r?\n/, 1)[0].trim();
  return /^<!-- hive-nightly: ([^\r\n]+?) -->$/.exec(first)?.[1] ?? null;
}

/**
 * A failure as a ticket holds it, in code: `listedOf` made it one line without a backtick.
 * @param {string} failure
 */
const lineOf = (failure) => `- \`${failure}\``;

/** The line that counts what a list leaves out. */
const REST = /^and \d+ more, which the run lists \(set [0-9a-f]{16}\)$/;

/**
 * Each failure once, on one line, without a backtick, cut at LONGEST characters, in order; past
 * LISTED of them, one more line that counts the rest and names the whole set by its digest. A list
 * that is so already stays as it is.
 * @param {string[]} failures
 */
export function listedOf(failures) {
  if (failures.length === LISTED + 1 && REST.test(failures[LISTED])) return failures;
  const set = setOf(failures);
  if (set.length <= LISTED) return set;
  const digest = createHash("sha256").update(set.join("\n")).digest("hex").slice(0, 16);
  return [...set.slice(0, LISTED), `and ${set.length - LISTED} more, which the run lists (set ${digest})`];
}

/**
 * At most `most` lines of a list, and one that counts the rest.
 * @param {string[]} lines
 * @param {number} most
 */
const cut = (lines, most) => (lines.length <= most ? lines : [...lines.slice(0, most), `and ${lines.length - most} more, which the run lists`]);

/**
 * The failures that the text of a ticket holds, as `textOf` wrote them.
 * @param {string} text
 */
export function failuresOf(text) {
  const lines = text.split(/\r?\n/);
  const from = lines.indexOf("Failures:");
  if (from < 0) return [];
  const failures = [];
  for (const line of lines.slice(from + 1)) {
    const found = /^- `([^`]*)`$/.exec(line);
    if (!found) break;
    failures.push(found[1]);
  }
  return failures;
}

/** @param {string[]} failures */
const setOf = (failures) => [...new Set(failures.map((f) => f.replace(/[\r\n]+/g, " ").replace(/`/g, "'").slice(0, LONGEST)))].sort();

/**
 * What to do for one lane: `open` holds the open ticket of the lane and the failures that its text
 * holds, or null; `result` the result of the night, or null where the lane did not run.
 * @param {string} lane
 * @param {{ number: number, failures: string[] } | null} open
 * @param {{ passed: boolean, failures: string[] } | null} result
 * @returns {({ act: "open", lane: string, failures: string[] } | { act: "edit" | "comment", ticket: number, lane: string, failures: string[], before?: string[] } | { act: "close", ticket: number, lane: string })[]}
 */
export function planOf(lane, open, result) {
  if (result === null) return [];
  if (result.passed) return open ? [{ act: "close", ticket: open.number, lane }] : [];
  const failures = listedOf(result.failures);
  if (!open) return [{ act: "open", lane, failures }];
  const before = open.failures;
  const changed = failures.length !== before.length || failures.some((f, i) => f !== before[i]);
  const edit = { act: /** @type {const} */ ("edit"), ticket: open.number, lane, failures };
  return changed ? [edit, { act: "comment", ticket: open.number, lane, failures, before }] : [edit];
}

/**
 * The title and the text of the ticket of a lane on a night.
 * @param {string} lane
 * @param {string[]} failures
 * @param {string} night
 * @param {string} run the link of the run
 */
export function textOf(lane, failures, night, run) {
  const test = lane.startsWith("flaky ") ? lane.slice("flaky ".length) : null;
  const body = [
    markerOf(lane),
    test === null
      ? `The lane \`${lane}\` of the nightly workflow fails. The record of the night (block B23) keeps this ticket: each night on which the lane fails writes this text again, and the night on which it passes closes the ticket.`
      : `The test \`${test}\` has failed a try and passed the next on nights of the lane \`tests\` for a week without a week's break. The record of the night (block B23) keeps this ticket, and closes it after a week of nights on which the test was flaky on no system.`,
    "",
    `The last night that failed: ${night}, [the run](${run}), whose artifacts hold the reports.`,
    "",
    ...(ACCEPTING.includes(lane) ? ["A member accepts a regression with a comment `accept: <system> <budget> <measure>: <reason>`: the next night on which it regresses again is written as accepted, and its trend starts again there.", ""] : []),
    "Failures:",
    ...listedOf(failures).map(lineOf),
    "",
  ].join("\n");
  return { title: test === null ? `The nightly lane ${lane} fails` : titleOf(`The test ${test} is flaky`), body };
}

/** The longest title that the forge takes, in characters. */
export const TITLE = 256;

/**
 * A title cut to what the forge takes: a longer one keeps its start and ends with three dots.
 * @param {string} title
 */
const titleOf = (title) => ([...title].length <= TITLE ? title : `${[...title].slice(0, TITLE - 3).join("")}...`);

/**
 * The comment on a ticket whose failures changed.
 * @param {string[]} before
 * @param {string[]} now
 * @param {string} night
 * @param {string} run
 */
export function commentOf(before, now, night, run) {
  const added = cut(now.filter((f) => !before.includes(f)), COMMENTED);
  const gone = cut(before.filter((f) => !now.includes(f)), COMMENTED);
  return [
    `The night of ${night} fails otherwise, [the run](${run}).`,
    ...(added.length ? ["", "Fails now:", ...added.map(lineOf)] : []),
    ...(gone.length ? ["", "Passes now:", ...gone.map(lineOf)] : []),
    "",
  ].join("\n");
}

/**
 * The forge, as the keeper needs it, so that a test gives a stand-in.
 * @typedef {{ open: (label: string) => Promise<{ number: number, body: string }[]>,
 *   comments: (ticket: number) => Promise<{ body: string, at: string, member: boolean }[]>,
 *   create: (title: string, body: string, label: string) => Promise<number>,
 *   edit: (ticket: number, title: string, body: string) => Promise<void>,
 *   comment: (ticket: number, body: string) => Promise<void>,
 *   close: (ticket: number, body: string) => Promise<void> }} Forge
 */

/** The bound of one call of `gh`, ended by SIGKILL. */
export const GH_LIMIT_MS = 120_000;

/**
 * What runs `gh`: its words, and a text on its standard input.
 * @param {{ program?: string, limit?: number }} [given]
 * @returns {(args: string[], input?: string) => string}
 */
export const ghRunner =
  ({ program = "gh", limit = GH_LIMIT_MS } = {}) =>
  (args, input) =>
    execFileSync(program, args, { encoding: "utf8", input, stdio: ["pipe", "pipe", "pipe"], timeout: limit, killSignal: "SIGKILL", maxBuffer: 1 << 26 });

/**
 * The forge through `gh`. A text goes to `gh` on its standard input, never on its command line.
 * @param {string} repository `<owner>/<name>`
 * @param {(args: string[], input?: string) => string} [gh]
 * @returns {Forge}
 */
export function ghForge(repository, gh = ghRunner()) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error(`no repository of the form <owner>/<name>: ${JSON.stringify(repository)}`);
  const at = ["--repo", repository];
  let labelled = false;
  return {
    async open(label) {
      const listed = JSON.parse(gh(["issue", "list", ...at, "--label", label, "--state", "open", "--json", "number,body", "--limit", "200"]));
      return listed.map((/** @type {any} */ t) => ({ number: Number(t.number), body: String(t.body ?? "") }));
    },
    async comments(ticket) {
      const viewed = JSON.parse(gh(["issue", "view", String(ticket), ...at, "--json", "comments"]));
      return (viewed.comments ?? []).map((/** @type {any} */ c) => ({ body: String(c.body ?? ""), at: String(c.createdAt ?? ""), member: MEMBERS.includes(c.authorAssociation) }));
    },
    async create(title, body, label) {
      if (!labelled) gh(["label", "create", label, ...at, "--description", "A lane of the nightly workflow that fails (block B23)", "--color", "d4c5f9", "--force"]);
      labelled = true;
      const made = gh(["issue", "create", ...at, "--title", title, "--label", label, "--body-file", "-"], body).trim();
      const number = Number(/\/issues\/(\d+)\s*$/.exec(made)?.[1]);
      if (!Number.isInteger(number)) throw new Error("gh issue create named no ticket");
      return number;
    },
    async edit(ticket, title, body) {
      gh(["issue", "edit", String(ticket), ...at, "--title", title, "--body-file", "-"], body);
    },
    async comment(ticket, body) {
      gh(["issue", "comment", String(ticket), ...at, "--body-file", "-"], body);
    },
    async close(ticket, body) {
      gh(["issue", "comment", String(ticket), ...at, "--body-file", "-"], body);
      gh(["issue", "close", String(ticket), ...at]);
    },
  };
}

/**
 * Keeps the tickets of the night: reads the open tickets of the label, plans each lane, and acts
 * where `act` is true. Of two open tickets of one lane, the older is kept and the newer left as it
 * is. Gives a line for each thing done, or that would be done.
 * @param {Forge} forge
 * @param {Map<string, { passed: boolean, failures: string[] } | null>} results each lane of the night, null where it did not run
 * @param {{ night: string, run: string, act: boolean }} how
 */
export async function keepTickets(forge, results, { night, run, act }) {
  const open = [...(await forge.open(LABEL))].sort((a, b) => a.number - b.number);
  const done = [];
  for (const [lane, result] of results) {
    const ticket = open.find((t) => laneOf(t.body) === lane) ?? null;
    for (const step of planOf(lane, ticket && { number: ticket.number, failures: failuresOf(ticket.body) }, result)) {
      const { title, body } = textOf(lane, "failures" in step ? step.failures : [], night, run);
      const would = act ? "" : "would ";
      if (step.act === "open") {
        const number = act ? `#${await forge.create(title, body, LABEL)}` : "a ticket";
        done.push(`${lane}: ${would}open ${number}, ${step.failures.length} failing`);
      } else if (step.act === "edit") {
        if (act) await forge.edit(step.ticket, title, body);
        done.push(`${lane}: ${would}write #${step.ticket} again, ${step.failures.length} failing`);
      } else if (step.act === "comment") {
        if (act) await forge.comment(step.ticket, commentOf(step.before ?? [], step.failures, night, run));
        done.push(`${lane}: ${would}comment on #${step.ticket}, as its failures changed`);
      } else {
        if (act) await forge.close(step.ticket, `The night of ${night} passed the lane \`${lane}\`, [the run](${run}), and closes the ticket.\n`);
        done.push(`${lane}: ${would}close #${step.ticket}`);
      }
    }
  }
  return done;
}
