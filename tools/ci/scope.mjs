// Usage: node tools/ci/scope.mjs
//
// Says which of the heavy checks a change needs, from the paths it touches, and writes the answer
// where the later jobs of the workflow read it ($GITHUB_OUTPUT):
//   rust    all, none, or the crates the change touches, as hive-core,hive-store
//   ui      true where the web UI is built
//   deps    true where the set of dependencies may have changed, so the advisories are read
//   heavy   true where any heavy job runs at all
//   macos   true where the run has a job on macOS
//
// The light checks are not asked about here, because they run on every change: the plan, the docs,
// the tests of the scripts, the spelling.
//
// A pull request is judged by the merge of it that git holds. In the merge queue the whole
// workspace is checked, unless the change is light. A push to the main branch checks all, and so
// would a run on any other event. Where the change cannot be read, all is checked as well.
//
// macOS is asked about because a run waits for its runner, often for minutes, and a job there
// takes a runner that the next run waits for. A pull request is checked without it. The merge queue
// checks every change on it, so nothing lands through the queue that macOS has not checked.
//
// A build is kept for later runs by a run on the main branch alone, so a push to the main branch
// is where a build is kept, and it asks what the run of the merge queue found for its commit.
// Where that run checked the commit on macOS and restored the kept build whole, the push has
// nothing to check and nothing to keep there, and runs without macOS. It also runs without macOS
// where the change was light and that run built nothing there. Such a push has nothing new to
// keep, and it does not know whether the build of that state is kept: the next change that builds
// finds that out. In every other case the push has macOS, and keeps the build anew where its job
// there passes. That includes a commit that reached the main branch past the merge queue, which
// its push then checks on macOS. A run on any other event has macOS.
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { isMain } from "./main.mjs";

// What a path needs. The table is read from the top and the first line that fits decides. A path
// that no line fits needs everything, so a new kind of file is checked in full until a line names it.
//   crate   the crate of that folder, and the crates that depend on it
//   all     the whole workspace and the web UI
//   ui      the web UI
//   light   no heavy check
const TABLE = [
  [/^crates\/([^/]+)\/Cargo\.toml$/, "crate", "deps"],
  [/^crates\/([^/]+)\/.+/, "crate"],
  [/^(Cargo\.lock|\.config\/deny\.toml)$/, "all", "deps"],
  [/^Cargo\.toml$/, "all", "deps"],
  [/^ui\//, "ui"],
  [/^docs\//, "light"],
  [/^plan\//, "light"],
  [/^tools\/docs-check\//, "light"],
  [/^\.github\/ISSUE_TEMPLATE\//, "light"],
  [/(^|\/)[^/]+\.md$/, "light"],
  [/^(LICENSE|\.gitignore)$/, "light"],
];

// The scope of a list of paths: { rust: "all" or the sorted names of crates, ui, deps }.
export function scopeOf(paths) {
  const crates = new Set();
  let all = false;
  let ui = false;
  let deps = false;
  for (const path of paths) {
    const line = TABLE.find(([pattern]) => pattern.test(path));
    const [pattern, kind, also] = line || [null, "all", null];
    if (also === "deps") deps = true;
    if (kind === "crate") crates.add(path.match(pattern)[1]);
    else if (kind === "ui") ui = true;
    else if (kind === "all") all = true;
  }
  return { rust: all ? "all" : [...crates].sort(), ui: ui || all, deps };
}

const ALL = { rust: "all", ui: true, deps: true };

// The names by which the run of a push finds what the run of the merge queue did on macOS: the
// file of the workflow, its two jobs on macOS, and the step that runs where the kept build was
// restored whole. The workflow holds the same names, and a test holds the two to each other.
export const CI_WORKFLOW = "ci.yml";
export const MACOS_TEST = "test (macos-arm64, shard 1)";
export const MACOS_PLAN = "plan and docs (macos)";
export const RESTORED_WHOLE = "The build was restored whole";

// What the jobs of one run of the merge queue say of macOS:
//   whole    the tests passed there, and the kept build was restored whole
//   partly   the tests passed there, and the run does not say that the kept build was restored
//            whole: it was missing, it was the one of another state, or the run is older than
//            the step that says so
//   light    no test ran, and the plan and the docs were checked there
//   null     macOS did not check the commit in that run
export function foundOnMacos(jobs) {
  const passed = (name) => jobs.find((job) => job.name === name && job.conclusion === "success");
  const tests = passed(MACOS_TEST);
  if (tests) return (tests.steps || []).some((step) => step.name === RESTORED_WHOLE && step.conclusion === "success") ? "whole" : "partly";
  return passed(MACOS_PLAN) ? "light" : null;
}

// What the merge queue found on macOS for a commit, asked of the forge. `ask` takes a route of the
// API and gives its answer, and `say` takes a line for the log. The answer is null where no run of
// the merge queue checked the commit on macOS, and where the forge could not be asked. A push then
// has macOS, which is the safe side: a job too many costs a runner, and a job too few leaves a
// commit unchecked or a build that is not kept.
export function askQueue(repo, sha, ask, say = () => {}) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo || "") || !/^[0-9a-f]{40}$/.test(sha || "")) {
    say("The repository and the commit of the run are not named, so the forge is not asked.");
    return null;
  }
  try {
    const runs = ask(`repos/${repo}/actions/workflows/${CI_WORKFLOW}/runs?event=merge_group&head_sha=${sha}&per_page=20`).workflow_runs;
    for (const run of runs) {
      if (run.event !== "merge_group" || run.head_sha !== sha || !Number.isInteger(run.id)) continue;
      const found = foundOnMacos(ask(`repos/${repo}/actions/runs/${run.id}/jobs?per_page=100`).jobs);
      if (found) return found;
    }
    return null;
  } catch (e) {
    say(`The forge could not be asked what the merge queue found: ${String(e?.stderr || e?.message || e).trim().split(/\r?\n/)[0]}`);
    return null;
  }
}

// Whether a run has a job on macOS, and the sentence that says why in the log of the run. `queued`
// is what the merge queue found for the commit of a push, as `askQueue` gives it.
export function macosOf(event, queued = null) {
  if (event === "pull_request") return { macos: false, said: "A pull request is checked without macOS, which the merge queue checks." };
  if (event === "merge_group") return { macos: true, said: "The merge queue checks every change on macOS." };
  if (event !== "push") return { macos: true, said: `A run on ${event} has macOS as well.` };
  if (queued === "whole") return { macos: false, said: "The merge queue checked this commit on macOS and restored the kept build whole, so macOS is left out." };
  if (queued === "light") return { macos: false, said: "The merge queue checked this commit on macOS and built nothing there, so macOS is left out." };
  if (queued === "partly") return { macos: true, said: "The merge queue checked this commit on macOS and does not say that it restored the kept build whole, so macOS runs, to keep the build anew." };
  return { macos: true, said: "No run of the merge queue is known to have checked this commit on macOS, so macOS runs." };
}

// The scope of a run. `paths` is null where the change could not be read, and `queued` is what the
// merge queue found on macOS for the commit of a push.
export function decide(event, paths, queued = null) {
  const { macos, said } = macosOf(event, queued);
  if (event !== "pull_request" && event !== "merge_group") return { ...ALL, macos, said, why: `a run on ${event} checks everything` };
  if (paths === null) return { ...ALL, macos, said, why: "the change could not be read, so everything is checked" };
  const scope = scopeOf(paths);
  const light = scope.rust !== "all" && !scope.rust.length && !scope.ui;
  if (event === "merge_group" && !light) return { ...ALL, deps: scope.deps, macos, said, why: "the merge queue checks the whole workspace" };
  return { ...scope, macos, said, why: light ? "the change is light: no path of it needs a heavy check" : "the checks follow the paths of the change" };
}

// What is written for the later jobs. `macos` is written for a run, which `decide` gives, and not
// for the scope of a list of paths alone, which says nothing about it.
export const outputOf = (s) => {
  const rust = s.rust === "all" ? "all" : s.rust.length ? s.rust.join(",") : "none";
  const out = { rust, ui: String(s.ui), deps: String(s.deps), heavy: String(rust !== "none" || s.ui) };
  return s.macos === undefined ? out : { ...out, macos: String(s.macos) };
};

const git = (...argv) => execFileSync("git", argv, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
// How long the forge has for an answer, in milliseconds. An answer that never comes then leaves
// macOS in, and does not hold the run until the limit of its job.
export const FORGE_LIMIT_MS = 60_000;
const gh = (route) => JSON.parse(execFileSync("gh", ["api", route], { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"], timeout: FORGE_LIMIT_MS }));

// The paths of the change, or null. The checkout is the commit that is checked: the merge of a pull
// request, or the commit the merge queue is about to land. Its first parent is what it lands on: in
// the queue that is the entry ahead of it, or the tip of the branch. The base that a merge_group
// event names is not used, because what it names is not the same in every case.
function changed(event, payload) {
  try {
    const [self, first, second] = git("rev-list", "--parents", "-n", "1", "HEAD").trim().split(" ");
    if (!first) return null;
    if (event === "pull_request" && second !== payload.pull_request?.head?.sha) return null;
    if (event === "merge_group" && self !== payload.merge_group?.head_sha) return null;
    return git("-c", "core.quotePath=false", "diff", "--name-only", "-z", "--no-renames", first, "HEAD").split("\0").filter(Boolean);
  } catch {
    return null;
  }
}

// The script without a process. `env` is the environment of the run and `payload` the event that
// started it. `read(event, payload)` gives the paths of the change, as `changed` does, and
// `ask(route)` asks the forge, as `gh` does. The answer is what is written for the later jobs and
// what is said in the log. The change is read for a pull request and for the merge queue, and the
// forge is asked for a push alone.
export function main(env, payload, read, ask) {
  const event = env.GITHUB_EVENT_NAME || "";
  const paths = event === "pull_request" || event === "merge_group" ? read(event, payload) : null;
  const notes = [];
  const queued = event === "push" ? askQueue(env.GITHUB_REPOSITORY, env.GITHUB_SHA, ask, (line) => notes.push(line)) : null;
  const scope = decide(event, paths, queued);
  const written = Object.entries(outputOf(scope)).map(([k, v]) => `${k}=${v}`);
  const counted = paths ? `${paths.length} ${paths.length === 1 ? "path" : "paths"} changed. ` : "";
  return { written, said: [`${counted}${scope.why[0].toUpperCase()}${scope.why.slice(1)}.`, ...notes, scope.said, ...written.map((line) => `  ${line}`)] };
}

if (isMain(import.meta.url)) {
  const payload = process.env.GITHUB_EVENT_PATH ? JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, "utf8")) : {};
  const { written, said } = main(process.env, payload, changed, gh);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, written.join("\n") + "\n");
  for (const line of said) console.log(line);
}
