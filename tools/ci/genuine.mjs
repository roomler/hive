// Usage: node tools/ci/genuine.mjs <pull request> [--queue]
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
// With --queue it reads and prints the same, and only on a pass it puts the pull request into the
// merge queue, through the mutation `enqueuePullRequest` with the head that was judged as the head
// that the forge expects. The forge queues the pull request only while that is its head, so a push
// after the answer does not reach the queue. The repository keeps auto-merge switched off, which is
// why `gh pr merge` cannot queue there: with a merge queue it goes through auto-merge.
//
// It asks the tracker through `gh`. Ends with 0 where the run and its job passed and the run judged
// this pull request at its head, for the branch it goes to now, and with --queue where the forge
// queued it. Ends with 1 where the run or its job did not pass, where the run has not finished or is
// not there, where no line `judged:` can be read, or where that line names another pull request,
// another head or another branch than the pull request has now, and with --queue where the forge
// refused to queue it. Ends with 2 where the question could not be asked.
import { execFileSync } from "node:child_process";
import { isMain } from "./main.mjs";

export const CHECK = "ownership";
export const WORKFLOW = ".github/workflows/owners.yml";
export const EVENT = "pull_request_target";
// The block that holds the ownership map.
export const MAP_HOLDER = "B01";
export const QUEUE = "--queue";
export const USAGE = `Usage: node tools/ci/genuine.mjs <pull request> [${QUEUE}]`;

// The newest run of the workflow on the event for the commit, or null. A head that is no commit
// finds nothing.
export function newest(runs, head) {
  if (typeof head !== "string" || head === "") return null;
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
// to be merged into and `main` the main branch, where they are known. A branch that is not known
// is no branch, and it is never the same as another.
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
  if (typeof into !== "string" || judged.into !== into) {
    text.push(`The pull request is to be merged into ${typeof into === "string" ? `\`${into}\`` : "no branch that can be read"} now, and the run judged it for another branch. A new run of the check, for the branch it goes to now, answers for it.`);
    ok = false;
  }
  if (typeof into === "string" && typeof main === "string" && into !== main) {
    text.push(`The pull request is to be merged into \`${into}\`, so the run held it against that branch and its map. For the main branch, \`${main}\`, the answer is that of the pull request that goes there.`);
  }
  if (judged.block === MAP_HOLDER) {
    text.push(`${MAP_HOLDER} holds the ownership map. The change was therefore held against the map as the change itself wrote it, and the check is no guard for such a change: the reader reads the change.`);
  }
  if (ok) text.push(`Once every required check of the pull request has passed, queue it at the head that was judged with \`node tools/ci/genuine.mjs ${number} ${QUEUE}\`, which reads the run again and queues the pull request only while its head is the one that was judged.`);
  return { ok, text };
}

// Asks the forge. `gh(route)` answers with JSON and `text(route)` with plain text, or null where
// that text is not there. Returns { head, node, judged, ok, text }: `node` is the id of the pull
// request in the forge's GraphQL API, and `judged` what the run judged, or null.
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
  return { head, node: pull.node_id ?? null, judged, ...verdict({ number, head, run, job, judged, into: pull.base?.ref ?? null, main: pull.base?.repo?.default_branch ?? null }) };
}

// The flag with which a newer gh hands over an answer that holds terminal escape sequences.
export const ESCAPES = "--allow-escape-sequences";

// How the tracker is asked through `gh`: { json(route), text(route) }. `run(args)` runs gh with the
// arguments, returns what it printed, and throws an error that holds what gh said as `stderr`. gh
// fills {owner} and {repo} from the repository of the current folder, and follows the redirection
// of a log to its plain text.
//
// The log of a job holds the colours of the tools that wrote into it, as terminal escape
// sequences. A newer gh refuses to hand over such an answer without a flag, and an older gh does
// not know the flag. So the log is asked for with the flag, and without it only where gh says that
// it does not know the flag. Nothing of the log is printed here: the line `judged:` is read from it.
export function askers(run) {
  const ask = (route, flags = []) => run(["api", ...flags, `repos/{owner}/{repo}/${route}`]);
  const read = (route, flags) => {
    try {
      return ask(route, flags);
    } catch (e) {
      // A log that has expired, or was removed, is an answer: there is nothing to read.
      if (/\(HTTP (404|410)\)/.test(String(e.stderr))) return null;
      throw e;
    }
  };
  const text = (route) => {
    try {
      return read(route, [ESCAPES]);
    } catch (e) {
      if (!/unknown flag/i.test(String(e.stderr))) throw e;
      return read(route, []);
    }
  };
  return { json: (route) => JSON.parse(ask(route)), text };
}

// The mutation that does nothing but put a pull request into the merge queue, and only while its
// head is `expectedHeadOid`. Its two values go to gh as fields and never into this text.
export const ENQUEUE = "mutation($id:ID!,$head:GitObjectID!){enqueuePullRequest(input:{pullRequestId:$id,expectedHeadOid:$head}){mergeQueueEntry{position state}}}";

// What the forge refused, in its own words, or null where what failed is no answer of the forge to
// the request. `gh api graphql` prints the answer of the forge, its `errors` included, and ends
// with 1, saying the messages on stderr after `gh: `. Other commands of gh write `GraphQL: ` before
// the messages. A failure to ask at all, as no network or no login, prints no such answer.
export function refusalOf(e) {
  let answer = null;
  try {
    answer = JSON.parse(String(e?.stdout ?? ""));
  } catch {
    answer = null;
  }
  const errors = Array.isArray(answer?.errors) ? answer.errors.map((x) => (typeof x?.message === "string" ? x.message : JSON.stringify(x))) : [];
  if (errors.length) return errors.join(" ");
  const said = String(e?.stderr ?? "").split(/\r?\n/).find((line) => line.startsWith("GraphQL: "));
  return said ? said.slice("GraphQL: ".length) : null;
}

// The first line of what a failed command said, for a message.
const firstLine = (e) => String(e?.stderr || e?.message || e).trim().split(/\r?\n/)[0];

// The script without a process: `args` are its arguments, `run(args)` runs gh as `askers` takes it,
// and `say(line)` prints a line. Returns the code to end with.
export function main(args, run, say) {
  const numbers = args.filter((a) => !a.startsWith("--"));
  const flags = args.filter((a) => a.startsWith("--"));
  if (numbers.length !== 1 || !/^\d+$/.test(numbers[0]) || flags.some((f) => f !== QUEUE) || flags.length > 1) {
    say(USAGE);
    return 2;
  }
  const number = Number(numbers[0]);
  const queue = flags.length === 1;
  const { json, text } = askers(run);
  let answer;
  try {
    answer = genuine(number, json, text);
  } catch (e) {
    say(`The tracker could not be asked: ${firstLine(e)}`);
    return 2;
  }
  say(`Pull request #${number}, at ${String(answer.head).slice(0, 9)}.`);
  for (const line of answer.text) say(line);
  if (!answer.ok) return 1;
  if (!queue) return 0;
  // On a pass the run judged the head that the pull request has now. That head is the one the
  // forge is to expect, as the run named it.
  const head = answer.judged.head;
  if (typeof answer.node !== "string" || answer.node === "") {
    say("The id of the pull request in the forge's GraphQL API could not be read, so it was not queued.");
    return 2;
  }
  let out;
  try {
    out = run(["api", "graphql", "-f", `query=${ENQUEUE}`, "-f", `id=${answer.node}`, "-f", `head=${head}`]);
  } catch (e) {
    const refused = refusalOf(e);
    if (refused === null) {
      say(`The merge queue could not be asked: ${firstLine(e)}`);
      return 2;
    }
    say(`The forge did not queue pull request #${number} at ${head.slice(0, 9)}: ${refused}`);
    return 1;
  }
  let entry = null;
  try {
    entry = JSON.parse(out)?.data?.enqueuePullRequest?.mergeQueueEntry ?? null;
  } catch {
    entry = null;
  }
  if (!entry || !Number.isInteger(entry.position)) {
    say(`The forge took the request to queue pull request #${number}, and its answer names no place in the queue, so it cannot be said whether it is queued. The page of the pull request says it.`);
    return 2;
  }
  say(`Pull request #${number} is in the merge queue at ${head.slice(0, 9)}, at position ${entry.position}${typeof entry.state === "string" ? `, ${entry.state.toLowerCase()}` : ""}.`);
  return 0;
}

if (isMain(import.meta.url)) {
  const run = (args) => execFileSync("gh", args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  process.exit(main(process.argv.slice(2), run, (line) => console.log(line)));
}
