// The history of the nights: what each lane found, kept where the next night reads it.
//
// The history is the branch `nightly-history` of the repository, a branch with no parent in common
// with the main branch and with no source in it, only files of JSON lines:
//   nights.jsonl    one line a night: its date, its event, its run, its commit, and the outcome of
//                   each lane
// The lanes that keep more add a file of their own: the trend of the measures of each system, the
// flaky tests, the mutants that survived, what the fuzzer found.
//
// Only the job `record` of a run on the schedule on the main branch writes it, with the one
// permission to write the contents that the workflow grants that job, and only by adding lines. It
// writes through the API of git objects of the forge: a commit whose parent is the head that it
// read, and a move of the branch that is refused where it is no fast forward, after which the
// lines are added again to the new head. A ruleset of the repository refuses a forced push to the
// branch and its deletion (tools/ci/settings.mjs). No line names a machine, a person or a path of a
// runner: a system is named as the matrix names it.
import { ghRunner } from "./tickets.mjs";

/** The branch of the history. */
export const BRANCH = "nightly-history";
/** The file of the nights. */
export const NIGHTS = "nights.jsonl";
/** The tries of a write of the history, each from the head that it read. */
export const TRIES = 3;

/**
 * The lines of a file of JSON lines. A line that does not read is an error with its number.
 * @param {string} text
 * @returns {any[]}
 */
export function linesOf(text) {
  return text
    .split(/\r?\n/)
    .map((line, at) => /** @type {const} */ ([line, at + 1]))
    .filter(([line]) => line.trim() !== "")
    .map(([line, n]) => {
      try {
        return JSON.parse(line);
      } catch {
        throw new Error(`line ${n} of the history is no JSON`);
      }
    });
}

/**
 * A file of JSON lines with lines added at its end.
 * @param {string} text
 * @param {unknown[]} lines
 */
export function appended(text, lines) {
  const kept = text === "" || text.endsWith("\n") ? text : `${text}\n`;
  return kept + lines.map((line) => `${JSON.stringify(line)}\n`).join("");
}

/** The answer of the forge to a move of the branch that is no fast forward, or to a branch made twice. */
export class NotFastForward extends Error {}

/**
 * The history, as the record needs it, so that a test gives a stand-in.
 * @typedef {{ head: () => Promise<string | null>,
 *   read: (file: string, commit: string) => Promise<string>,
 *   write: (head: string | null, files: Map<string, string>, message: string) => Promise<string> }} History
 */

/**
 * Whether a failed call of `gh` was answered with the status.
 * @param {unknown} error
 * @param {number} status
 */
const answered = (error, status) => new RegExp(`\\(HTTP ${status}\\)`).test(String(/** @type {any} */ (error)?.stderr ?? ""));

/**
 * The history through the API of git objects, by `gh` with the token of the job.
 * @param {string} repository `<owner>/<name>`
 * @param {(args: string[], input?: string) => string} [gh]
 * @returns {History}
 */
export function ghHistory(repository, gh = ghRunner()) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error(`no repository of the form <owner>/<name>: ${JSON.stringify(repository)}`);
  const api = (/** @type {string} */ route, /** @type {string} */ method = "GET", /** @type {unknown} */ body = undefined) =>
    gh(["api", `repos/${repository}/${route}`, "--method", method, ...(body === undefined ? [] : ["--input", "-"])], body === undefined ? undefined : JSON.stringify(body));
  return {
    async head() {
      try {
        return JSON.parse(api(`git/ref/heads/${BRANCH}`)).object.sha;
      } catch (error) {
        if (answered(error, 404)) return null;
        throw error;
      }
    },
    async read(file, commit) {
      try {
        return gh(["api", "-H", "Accept: application/vnd.github.raw", `repos/${repository}/contents/${file}?ref=${commit}`]);
      } catch (error) {
        if (answered(error, 404)) return "";
        throw error;
      }
    },
    async write(head, files, message) {
      const tree = [...files].map(([file, text]) => ({ path: file, mode: "100644", type: "blob", sha: JSON.parse(api("git/blobs", "POST", { content: text, encoding: "utf-8" })).sha }));
      const base = head === null ? undefined : JSON.parse(api(`git/commits/${head}`)).tree.sha;
      const made = JSON.parse(api("git/trees", "POST", { ...(base === undefined ? {} : { base_tree: base }), tree })).sha;
      const commit = JSON.parse(api("git/commits", "POST", { message, tree: made, parents: head === null ? [] : [head] })).sha;
      try {
        if (head === null) api("git/refs", "POST", { ref: `refs/heads/${BRANCH}`, sha: commit });
        else api(`git/refs/heads/${BRANCH}`, "PATCH", { sha: commit, force: false });
      } catch (error) {
        if (answered(error, 422)) throw new NotFastForward(`${BRANCH} moved while the night was written`);
        throw error;
      }
      return commit;
    },
  };
}

/**
 * Adds lines to files of the history in one commit, from the head that it reads, and again from
 * the new head where the branch moved meanwhile. Gives the commit.
 * @param {History} history
 * @param {Map<string, unknown[]>} additions the lines to add, by file
 * @param {string} message
 */
export async function addToHistory(history, additions, message) {
  for (let attempt = 1; ; attempt += 1) {
    const head = await history.head();
    /** @type {Map<string, string>} */
    const files = new Map();
    for (const [file, lines] of additions) files.set(file, appended(head === null ? "" : await history.read(file, head), lines));
    try {
      return await history.write(head, files, message);
    } catch (error) {
      if (!(error instanceof NotFastForward) || attempt >= TRIES) throw error;
    }
  }
}
