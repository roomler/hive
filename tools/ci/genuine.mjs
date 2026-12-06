// Usage: node tools/ci/genuine.mjs <pull request>
//
// Says whether the ownership check passed for the head of a pull request, and reads that from the
// one place that no change can write: the run of .github/workflows/owners.yml on the event
// `pull_request_target`. GitHub starts such a run from the workflow file of the main branch, whatever
// the pull request holds.
//
// Why this is asked at all: the merge queue knows its required check by the name of a job, and a
// workflow that runs from a branch of this repository may hold a job of any name, and may ask for
// the right to cancel or remove other runs. So a green mark named `ownership` is no proof. The run
// that this script finds is. Who merges a change runs it first.
//
// It asks the tracker through `gh`. Ends with 0 where the genuine run passed, with 1 where it did
// not, is not there or has not finished, and with 2 where the question could not be asked.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

export const CHECK = "ownership";
export const WORKFLOW = ".github/workflows/owners.yml";
const EVENT = "pull_request_target";

// The jobs named like the check on one commit, each with the workflow run it belongs to, sorted
// into the genuine ones and the others. `runOf` maps the id of a check suite to its workflow run.
export function sort(checkRuns, runOf) {
  const genuine = [];
  const others = [];
  for (const c of checkRuns.filter((c) => c.name === CHECK)) {
    const run = runOf.get(c.check_suite?.id) || null;
    const real = run && run.event === EVENT && String(run.path).split("@")[0] === WORKFLOW;
    (real ? genuine : others).push({ check: c, run });
  }
  // Of several genuine runs, as after the text of the pull request was edited, the last one counts.
  genuine.sort((a, b) => (a.check.started_at < b.check.started_at ? 1 : -1));
  return { genuine, others };
}

// The answer: { ok, text }.
export function verdict({ genuine, others }) {
  const also = others.map(({ run }) => `A job named \`${CHECK}\` also ran in ${run ? `${String(run.path).split("@")[0]} on ${run.event}` : "a run that could not be read"}. It is no answer of the ownership check.`);
  if (!genuine.length) return { ok: false, text: [`No run of ${WORKFLOW} on ${EVENT} has answered for this commit.`, ...also] };
  const { check, run } = genuine[0];
  if (check.status !== "completed") return { ok: false, text: [`The ownership check is still running: ${run.html_url}`, ...also] };
  const ok = check.conclusion === "success";
  return { ok, text: [`The ownership check ${ok ? "passed" : `did not pass, it ended as ${check.conclusion}`}: ${run.html_url}`, ...also] };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const number = process.argv[2];
  if (!/^\d+$/.test(number || "")) {
    console.error("Usage: node tools/ci/genuine.mjs <pull request>");
    process.exit(2);
  }
  // gh fills {owner} and {repo} from the repository of the current folder.
  const gh = (route) => JSON.parse(execFileSync("gh", ["api", `repos/{owner}/{repo}/${route}`], { encoding: "utf8", maxBuffer: 1 << 26, stdio: ["ignore", "pipe", "pipe"] }));
  try {
    const head = gh(`pulls/${number}`).head.sha;
    const checks = gh(`commits/${head}/check-runs?check_name=${CHECK}&per_page=100`).check_runs;
    const runOf = new Map();
    for (const suite of new Set(checks.map((c) => c.check_suite?.id).filter(Boolean))) {
      const [run] = gh(`actions/runs?check_suite_id=${suite}`).workflow_runs;
      if (run) runOf.set(suite, run);
    }
    const answer = verdict(sort(checks, runOf));
    console.log(`Pull request #${number}, at ${head.slice(0, 9)}.`);
    for (const line of answer.text) console.log(line);
    process.exit(answer.ok ? 0 : 1);
  } catch (e) {
    console.error(`The tracker could not be asked: ${String(e.stderr || e.message).trim().split(/\r?\n/)[0]}`);
    process.exit(2);
  }
}
