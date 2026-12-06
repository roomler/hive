// Usage: node tools/ci/genuine.mjs <pull request>
//
// Says whether the ownership check passed for the head of a pull request, and what it judged. It
// reads that from the run of .github/workflows/owners.yml on the event `pull_request_target`, for
// which GitHub starts the workflow file of the main branch, whatever the pull request holds and
// whatever branch it is to be merged into.
//
// Why this is asked at all: the merge queue knows its required check by the name of a job, and a
// workflow that runs from a branch of this repository may hold a job of any name. In the queue the
// workflow file is that of the commit about to land, so a change that edits the check runs its own
// copy there. A green mark named `ownership` is therefore no proof. The run that this script finds
// is. Who merges a change runs it first.
//
// It lists the runs of that workflow on that event for the head commit of the pull request and
// takes the newest. It reads the conclusion of the run and that of its job `ownership`, and what
// the run judged from the log of that job: the first line `judged:`, which the gate prints before
// anything that a change could spread over several lines. It prints the block, the ticket, the
// author, the branch and the two commits that the run judged. The run holds a change against the
// branch that the pull request is to be merged into, so for another branch than the main branch
// that is said as well.
//
// On a pass it prints the command that puts the pull request into the merge queue at the head that
// was judged. The branch can be pushed between this answer and the queue, and the queue would then
// take a head that no run of the main branch has judged.
//
// It asks the tracker through `gh`. Ends with 0 where the run and its job passed and the run judged
// this pull request at its head, for the branch it goes to now. Ends with 1 where the run or its job
// did not pass, where the run has not finished or is not there, where no line `judged:` can be
// read, or where that line names another pull request, another head or another branch than the
// pull request has now. Ends with 2 where the question could not be asked.
import { execFileSync } from "node:child_process";
import { isMain } from "./main.mjs";

export const CHECK = "ownership";
export const WORKFLOW = ".github/workflows/owners.yml";
export const EVENT = "pull_request_target";
// The block that holds the ownership map.
export const MAP_HOLDER = "B01";

// The newest run of the workflow on the event for the commit, or null.
export function newest(runs, head) {
  const fit = runs.filter((r) => r.event === EVENT && String(r.path).split("@")[0] === WORKFLOW && r.head_sha === head);
  fit.sort((a, b) => (a.created_at === b.created_at ? b.id - a.id : a.created_at < b.created_at ? 1 : -1));
  return fit[0] || null;
}

// Each line of the log of a job starts with a time stamp, and the log itself with a byte-order mark.
const STAMP = /^\uFEFF?(?:\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z )?/;

// What the run judged, from the first line `judged:` of the log, or null where none can be read. A
// later line is never taken: after the first one, the gate prints what a change wrote.
export function judgedIn(log) {
  for (const raw of String(log ?? "").split(/\r?\n/)) {
    const line = raw.replace(STAMP, "");
    if (!line.startsWith("judged: ")) continue;
    try {
      const judged = JSON.parse(line.slice("judged: ".length));
      return judged && typeof judged === "object" && !Array.isArray(judged) ? judged : null;
    } catch {
      return null;
    }
  }
  return null;
}

// The answer: { ok, text }. `run` is the newest run or null, `job` its job `ownership` or null,
// and `judged` what its log says it judged, or null. `into` is the branch that the pull request is
// to be merged into and `main` the main branch, where they are known.
export function verdict({ number, head, run, job, judged, into = null, main = null }) {
  if (!run) return { ok: false, text: [`No run of ${WORKFLOW} on ${EVENT} has answered for this commit.`] };
  if (run.status !== "completed") return { ok: false, text: [`The ownership check is still running: ${run.html_url}`] };
  if (!job) return { ok: false, text: [`The run holds no job named \`${CHECK}\`: ${run.html_url}`] };
  const passed = job.conclusion === "success";
  const text = [`The ownership check ${passed ? "passed" : `did not pass, it ended as ${job.conclusion}`}: ${run.html_url}`];
  // The conclusion of a job is that of its check run. The run's own is the runner's, and both count.
  const runPassed = run.conclusion === "success";
  if (!runPassed) text.push(`The run itself ended as ${run.conclusion}. The check passed only where the run and its job both ended with success.`);
  if (!judged) return { ok: false, text: [...text, "No line `judged:` can be read from the log of the job, so it cannot be said what the run judged."] };
  const short = (sha) => (typeof sha === "string" ? sha.slice(0, 9) : "no commit");
  text.push(`It judged pull request #${judged.pull} on ${judged.event}: block ${judged.block ?? "none"}, ticket ${judged.ticket === null || judged.ticket === undefined ? "none" : `#${judged.ticket}`}, opened by ${judged.author ?? "nobody that can be read"}, to be merged into ${typeof judged.into === "string" ? `\`${judged.into}\`` : "no branch that can be read"}, the head ${short(judged.head)} against the base ${short(judged.base)}.`);
  let ok = passed && runPassed;
  if (judged.pull !== number) {
    text.push(`That is another pull request than #${number}.`);
    ok = false;
  }
  if (judged.head !== head) {
    text.push(`That is another head than the pull request has now, ${short(head)}.`);
    ok = false;
  }
  if (judged.into !== into) {
    text.push(`The pull request is to be merged into ${into === null ? "no branch that can be read" : `\`${into}\``} now, and the run judged it for another branch. A new run of the check, for the branch it goes to now, answers for it.`);
    ok = false;
  }
  if (into && main && into !== main) {
    text.push(`The pull request is to be merged into \`${into}\`, so the run held it against that branch and its map. For the main branch, \`${main}\`, the answer is that of the pull request that goes there.`);
  }
  if (judged.block === MAP_HOLDER) {
    text.push(`${MAP_HOLDER} holds the ownership map. The change was therefore held against the map as the change itself wrote it, and the check is no guard for such a change: the reader reads the change.`);
  }
  if (ok) text.push(`Once every required check of the pull request has passed, queue it at the head that was judged, so that a push after this answer does not reach the queue: \`${queueCommand(number, head)}\``);
  return { ok, text };
}

// The command that puts a pull request into the merge queue only while its head is the one given.
// The queue sets how it merges, and the forge ignores the method of the command there.
export const queueCommand = (number, head) => `gh pr merge ${number} --squash --match-head-commit ${head}`;

// Asks the forge. `gh(route)` answers with JSON and `text(route)` with plain text, or null where
// that text is not there. Returns { head, ok, text }.
export function genuine(number, gh, text) {
  const pull = gh(`pulls/${number}`);
  const head = pull.head.sha;
  const runs = gh(`actions/workflows/${WORKFLOW.split("/").pop()}/runs?event=${EVENT}&head_sha=${head}&per_page=100`).workflow_runs;
  const run = newest(runs, head);
  let job = null;
  let judged = null;
  if (run && run.status === "completed") {
    job = gh(`actions/runs/${run.id}/jobs?per_page=100`).jobs.find((j) => j.name === CHECK) || null;
    if (job) judged = judgedIn(text(`actions/jobs/${job.id}/logs`));
  }
  return { head, ...verdict({ number, head, run, job, judged, into: pull.base?.ref ?? null, main: pull.base?.repo?.default_branch ?? null }) };
}

if (isMain(import.meta.url)) {
  const number = process.argv[2];
  if (!/^\d+$/.test(number || "")) {
    console.error("Usage: node tools/ci/genuine.mjs <pull request>");
    process.exit(2);
  }
  // gh fills {owner} and {repo} from the repository of the current folder, and follows the
  // redirection of a log to its plain text.
  const ask = (route) => execFileSync("gh", ["api", `repos/{owner}/{repo}/${route}`], { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  const text = (route) => {
    try {
      return ask(route);
    } catch (e) {
      // A log that has expired, or was removed, is an answer: there is nothing to read.
      if (/\(HTTP (404|410)\)/.test(String(e.stderr))) return null;
      throw e;
    }
  };
  try {
    const answer = genuine(Number(number), (route) => JSON.parse(ask(route)), text);
    console.log(`Pull request #${number}, at ${answer.head.slice(0, 9)}.`);
    for (const line of answer.text) console.log(line);
    process.exit(answer.ok ? 0 : 1);
  } catch (e) {
    console.error(`The tracker could not be asked: ${String(e.stderr || e.message).trim().split(/\r?\n/)[0]}`);
    process.exit(2);
  }
}
