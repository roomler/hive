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
// a test printed: what a test printed is in the reports of the run, which the ticket links.
//
// Only a run on the schedule on the main branch writes to the forge (record.mjs). Any other run
// reads the open tickets and says what it would do.
import { execFileSync } from "node:child_process";

/** The label of every ticket of the night. */
export const LABEL = "nightly";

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
 * A failure as a ticket holds it: one line, in code, without a backtick of its own.
 * @param {string} failure
 */
const lineOf = (failure) => `- \`${failure.replace(/[\r\n]+/g, " ").replace(/`/g, "'")}\``;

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
const setOf = (failures) => [...new Set(failures.map((f) => f.replace(/[\r\n]+/g, " ").replace(/`/g, "'")))].sort();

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
  const failures = setOf(result.failures);
  if (!open) return [{ act: "open", lane, failures }];
  const before = setOf(open.failures);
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
    "Failures:",
    ...setOf(failures).map(lineOf),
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
  const added = setOf(now).filter((f) => !before.includes(f));
  const gone = setOf(before).filter((f) => !now.includes(f));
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
