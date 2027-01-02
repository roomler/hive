// Usage: node tools/ci/scope.mjs
//
// Says which of the heavy checks a change needs, from the paths it touches, and writes the answer
// where the later jobs of the workflow read it ($GITHUB_OUTPUT):
//   rust    all, none, or the crates the change touches, as hive-core,hive-store
//   ui      true where the web UI is built
//   deps    true where the set of dependencies may have changed, so the advisories are read
//   heavy   true where any heavy job runs at all
//   macos   true where the run has its jobs on macOS
//
// The light checks are not asked about here, because they run on every change: the plan, the docs,
// the tests of the scripts, the spelling.
//
// A page outside crates/ that a test of a crate reads when it runs needs that crate, as a path of
// the crate does, so a change to the page alone runs that test. The script finds such pages in the
// sources of the crates of the checkout, where a test names the page that it reads, and reads
// those sources only for a change that touches a page outside crates/. `pagesRead` says what it
// finds.
//
// A file outside ui/ that the web UI reads, in a test, a flow or the generator of its types, needs the
// web UI beside its crate. The table names each such place, and tools/ci/ui-reads.test.mjs holds it
// against the sources of the web UI.
//
// A pull request is judged by the merge of it that git holds. In the merge queue the whole
// workspace is checked, unless the change is light. A push to the main branch checks all, and so
// would a run on any other event. Where the change cannot be read, all is checked as well.
//
// macOS is asked about because its runners are the fewest: the organisation has 50 jobs there at
// once, and a run has up to six. A pull request is checked without it. The merge queue checks
// every change on it, so nothing lands through the queue that macOS has not checked.
//
// A build is kept for later runs by a run on the main branch alone, so a push to the main branch
// is where a build is kept, and it asks what the run of the merge queue found for its commit.
// Where that run checked the commit on macOS and restored each kept build whole, the push has
// nothing to check and nothing to keep there, and runs without macOS. It also runs without macOS
// where the change was light and that run built nothing there. Such a push has nothing new to
// keep, and it does not know whether the build of that state is kept: the next change that builds
// finds that out. In every other case the push has macOS, and keeps each build anew where its job
// there passes. That includes a commit that reached the main branch past the merge queue, which
// its push then checks on macOS. A run on any other event has macOS.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { isMain } from "./main.mjs";

// A page: a file of Markdown, by its path from the root of the repository.
const PAGE = /(^|\/)[^/]+\.md$/;

// What a path needs. The table is read from the top and the first line that fits decides. A path
// that no line fits needs everything, so a new kind of file is checked in full until a line names it.
// A page that a test of a crate reads needs that crate as well, whatever its line says. A third word
// on a line says what the path needs beside: "deps", the advisories, or "ui", the web UI.
//   crate   the crate of that folder, and the crates that depend on it
//   all     the whole workspace and the web UI
//   ui      the web UI
//   light   no heavy check
const TABLE = [
  [/^crates\/([^/]+)\/Cargo\.toml$/, "crate", "deps"],
  // The types of the web UI are made from the document of the API, at every `just ui`.
  [/^crates\/(hive-api)\/openapi\.json$/, "crate", "ui"],
  // The flows of the web UI in a browser run against the mock of the API on the golden logs of
  // the test kit, so a change to either runs them, beside the crate of the kit.
  [/^crates\/(hive-testkit)\/src\/mock_api\//, "crate", "ui"],
  [/^crates\/(hive-testkit)\/logs\//, "crate", "ui"],
  // The sources whose words, limits and examples a unit test of the web UI reads, to hold the page
  // to them. Each file is named alone, since a file beside it needs its crate and no more.
  [/^crates\/(hive-api)\/src\/contract\/(inbox|query)\.rs$/, "crate", "ui"],
  [/^crates\/(hive-tui)\/src\/(actions\/(budget|start\/became)|transcript\/words)\.rs$/, "crate", "ui"],
  [/^crates\/(hive)\/src\/(cli\/steer\/started|daemon\/hub)\.rs$/, "crate", "ui"],
  [/^crates\/([^/]+)\/.+/, "crate"],
  [/^(Cargo\.lock|\.config\/deny\.toml)$/, "all", "deps"],
  [/^Cargo\.toml$/, "all", "deps"],
  [/^ui\//, "ui"],
  [/^docs\//, "light"],
  [/^plan\//, "light"],
  [/^tools\/docs-check\//, "light"],
  // The scripts of the lanes of the night, whose tests are among the light checks, and the
  // dictionaries of their fuzzing. The nightly workflow runs them, and no check of a change.
  [/^tools\/(nightly|ledger|budgets)\//, "light"],
  [/^fuzz\//, "light"],
  // A release: its workflow, which runs on a tag and on no change, its scripts, whose tests are
  // among the light checks, and what its archives hold beside the binary. The lint of the workflows
  // reads the workflow on every change.
  [/^\.github\/workflows\/release\.yml$/, "light"],
  [/^tools\/release\//, "light"],
  [/^packaging\//, "light"],
  [/^\.github\/ISSUE_TEMPLATE\//, "light"],
  [PAGE, "light"],
  [/^(LICENSE|\.gitignore)$/, "light"],
];

// A source file of Rust in a crate, with the name of the crate.
const SOURCE = /^crates\/([^/]+)\/.+\.rs$/;
// A string that can name a path: no space, quote, wildcard, bracket, bar, colon or backslash in it.
const PATHLIKE = /^[^\s"'`*?{}()[\]<>|:\\]+$/;

// The path of the repository that a path names, from its root, without a slash at its end: "" for
// the root itself, and null for a path that leaves the repository or lies under crates/, where a
// path needs its crate by the table.
function inRepository(named) {
  const at = path.posix.normalize(named).replace(/\/+$/, "");
  if (at === "." || at === "") return "";
  return at === ".." || at.startsWith("../") || at.startsWith("/") || at === "crates" || at.startsWith("crates/") ? null : at;
}

// The strings of a source file of Rust, by their values. Comments are passed over, and so are
// characters and lifetimes, so that a quote in a character opens no string.
function stringsOf(text) {
  const strings = [];
  const word = /[A-Za-z_]\w*/y;
  const hashes = /(#*)"/y;
  let at = 0;
  // A string in double quotes from the quote at `at`. An escaped character stands for itself, and
  // a backslash at the end of a line leaves out the break and the space after it.
  const quoted = () => {
    let value = "";
    for (at++; at < text.length && text[at] !== '"'; at++) {
      if (text[at] !== "\\") value += text[at];
      else if (text[at + 1] === "\n" || text[at + 1] === "\r") while (/\s/.test(text[at + 1] ?? "")) at++;
      else value += text[++at];
    }
    at++;
    strings.push(value);
  };
  while (at < text.length) {
    if (text.startsWith("//", at)) {
      const end = text.indexOf("\n", at);
      at = end < 0 ? text.length : end;
    } else if (text.startsWith("/*", at)) {
      let depth = 1;
      for (at += 2; at < text.length && depth > 0; ) {
        if (text.startsWith("/*", at)) (depth++, (at += 2));
        else if (text.startsWith("*/", at)) (depth--, (at += 2));
        else at++;
      }
    } else if (text[at] === "'") {
      // A character, `'"'` or `'\''`, or else a lifetime or a label, which has no closing quote.
      if (text[at + 1] === "\\") {
        const end = text.indexOf("'", at + 3);
        at = end < 0 ? text.length : end + 1;
      } else {
        const width = (text.codePointAt(at + 1) ?? 0) > 0xffff ? 2 : 1;
        at += text[at + 1 + width] === "'" ? 2 + width : 1;
      }
    } else if (text[at] === '"') quoted();
    else if (/[A-Za-z_]/.test(text[at])) {
      // A word, which may open a raw string, as r"..." or br#"..."#, or a string of bytes, b"...".
      word.lastIndex = at;
      const name = word.exec(text)[0];
      at += name.length;
      hashes.lastIndex = at;
      const raw = /^[bc]?r$/.test(name) && hashes.exec(text);
      if (raw) {
        const close = `"${raw[1]}`;
        const start = at + raw[0].length;
        const end = text.indexOf(close, start);
        strings.push(text.slice(start, end < 0 ? text.length : end));
        at = end < 0 ? text.length : end + close.length;
      } else if (/^[bc]$/.test(name) && text[at] === '"') quoted();
    } else at++;
  }
  return strings;
}

// The pages outside crates/ that the tests of the crates read when they run, found in the sources
// of the crates: each as [path, crate, file], where the path is a page or a folder of pages that
// the crate reads, and the file is the source that names it. `sources` holds each source file of
// Rust under crates/ with its text, by its path from the root of the repository, and `files` the
// paths of the repository, of which the pages tell which folders hold a page.
//
// A test reads such a page by its path from the folder of its crate, as
// `PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/event.md")`, so a string of
// a crate's sources that leads from the folder of the crate out of crates/ names a path that the
// crate reads. A crate whose sources lead from its folder to the root of the repository, as
// `.join("../..")`, names what it reads from there, so each string of its sources names a path from
// the root as well. Such a path counts where it is a page, also one that the change takes away, or
// a folder that holds a page, whose pages a test may read one by one. A string in a comment names
// nothing.
//
// A page is found where one string names it, or a folder above it. A page that a test reaches in
// another way is not found: by a path made of pieces, as `.join("docs").join("event.md")`, from a
// root reached in another way, as `.parent()`, or by a path made when the test runs. The test of
// the scripts holds the pages that tests read today to the crates that read them.
export function pagesRead(sources, files) {
  const folders = new Set();
  for (const file of files) if (PAGE.test(file)) for (let end = file.lastIndexOf("/"); end > 0; end = file.lastIndexOf("/", end - 1)) folders.add(file.slice(0, end));
  const reads = new Map();
  const add = (at, crate, file) => {
    if (at && (PAGE.test(at) || folders.has(at))) reads.set(`${at}\0${crate}\0${file}`, [at, crate, file]);
  };
  const crates = new Map();
  for (const [file, text] of sources) {
    const crate = file.match(SOURCE)?.[1];
    if (!crate) continue;
    if (!crates.has(crate)) crates.set(crate, { root: false, named: [] });
    const of = crates.get(crate);
    for (const string of stringsOf(text)) {
      if (!PATHLIKE.test(string)) continue;
      const at = inRepository(`crates/${crate}/${string}`);
      if (at === "") of.root = true;
      else add(at, crate, file);
      of.named.push([string, file]);
    }
  }
  for (const [crate, of] of crates) if (of.root) for (const [string, file] of of.named) add(inRepository(string), crate, file);
  return [...reads.values()].sort((a, b) => (a.join("\0") < b.join("\0") ? -1 : 1));
}

// The reads of `reads` that a path of a change meets: the page that a crate names, or a page under
// a folder that it names. A path that is no page meets none.
const readsOf = (file, reads) => (PAGE.test(file) ? reads.filter(([at]) => file === at || file.startsWith(`${at}/`)) : []);

// The scope of a list of paths: { rust: "all" or the sorted names of crates, ui, deps }. `reads`
// are the pages that the tests of the crates read, as `pagesRead` gives them.
export function scopeOf(paths, reads = []) {
  const crates = new Set();
  let all = false;
  let ui = false;
  let deps = false;
  for (const path of paths) {
    const line = TABLE.find(([pattern]) => pattern.test(path));
    const [pattern, kind, also] = line || [null, "all", null];
    if (also === "deps") deps = true;
    if (also === "ui") ui = true;
    if (kind === "crate") crates.add(path.match(pattern)[1]);
    else if (kind === "ui") ui = true;
    else if (kind === "all") all = true;
    for (const [, crate] of readsOf(path, reads)) crates.add(crate);
  }
  return { rust: all ? "all" : [...crates].sort(), ui: ui || all, deps };
}

const ALL = { rust: "all", ui: true, deps: true };

// The names by which the run of a push finds what the run of the merge queue did on macOS: the
// file of the workflow, its jobs on macOS, and the step that runs where a kept build was restored
// whole. The jobs that restore one are the shards of the tests and the job of the examples. The
// workflow holds the same names, and a test holds the two to each other.
export const CI_WORKFLOW = "ci.yml";
export const MACOS_BUILDS = ["test (macos-arm64, shard 1)", "test (macos-arm64, shard 2)", "test (macos-arm64, shard 3)", "examples (macos-arm64)"];
export const MACOS_UI = "web UI (macos)";
export const MACOS_PLAN = "plan and docs (macos)";
export const RESTORED_WHOLE = "The build was restored whole";

// What the jobs of one run of the merge queue say of macOS:
//   whole    every job passed there, and each that restores a kept build restored it whole
//   partly   every job passed there, and one that restores a kept build does not say that it
//            restored it whole: it was missing, or it was the one of another state
//   light    the plan and the docs were checked there, and the run has no other job on macOS
//   null     macOS did not check the commit in that run, or not all of it
export function foundOnMacos(jobs) {
  const passed = (name) => jobs.find((job) => job.name === name && job.conclusion === "success");
  if (!passed(MACOS_PLAN)) return null;
  const heavy = [...MACOS_BUILDS, MACOS_UI];
  if (!jobs.some((job) => heavy.includes(job.name))) return "light";
  if (!heavy.every(passed)) return null;
  const whole = (name) => (passed(name).steps || []).some((step) => step.name === RESTORED_WHOLE && step.conclusion === "success");
  return MACOS_BUILDS.every(whole) ? "whole" : "partly";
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

// Whether a run has its jobs on macOS, and the sentence that says why in the log of the run. `queued`
// is what the merge queue found for the commit of a push, as `askQueue` gives it.
export function macosOf(event, queued = null) {
  if (event === "pull_request") return { macos: false, said: "A pull request is checked without macOS, which the merge queue checks." };
  if (event === "merge_group") return { macos: true, said: "The merge queue checks every change on macOS." };
  if (event !== "push") return { macos: true, said: `A run on ${event} has macOS as well.` };
  if (queued === "whole") return { macos: false, said: "The merge queue checked this commit on macOS and restored each kept build whole, so macOS is left out." };
  if (queued === "light") return { macos: false, said: "The merge queue checked this commit on macOS and built nothing there, so macOS is left out." };
  if (queued === "partly") return { macos: true, said: "The merge queue checked this commit on macOS and does not say that it restored each kept build whole, so macOS runs, to keep them anew." };
  return { macos: true, said: "No run of the merge queue is known to have checked this commit on macOS, so macOS runs." };
}

// The scope of a run. `paths` is null where the change could not be read, `queued` is what the
// merge queue found on macOS for the commit of a push, and `reads` are the pages that the tests of
// the crates read, as `pagesRead` gives them, or null where they could not be found.
export function decide(event, paths, queued = null, reads = []) {
  const { macos, said } = macosOf(event, queued);
  if (event !== "pull_request" && event !== "merge_group") return { ...ALL, macos, said, why: `a run on ${event} checks everything` };
  if (paths === null) return { ...ALL, macos, said, why: "the change could not be read, so everything is checked" };
  if (reads === null) return { ...ALL, macos, said, why: "the change touches a page, and the sources of the crates could not be read to find the pages that their tests read, so everything is checked" };
  const scope = scopeOf(paths, reads);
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

// The source files of Rust under crates/ in the checkout at `dir`, its root, each with its text,
// and the paths of the checkout as git lists them, or null where they cannot be read. A checkout
// without a source file of Rust under crates/ holds a part of the repository at most, and counts
// as one that cannot be read.
export function sourcesIn(dir) {
  try {
    const files = execFileSync("git", ["ls-files", "-z"], { cwd: dir, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] }).split("\0").filter(Boolean);
    const sources = files.filter((file) => SOURCE.test(file)).map((file) => [file, fs.readFileSync(path.join(dir, file), "utf8")]);
    return sources.length ? { sources, files } : null;
  } catch {
    return null;
  }
}

// The pages that the tests of the crates read, found in the checkout for a change with these
// paths, or null where its sources cannot be read. The checkout is the commit that is checked, as
// `changed` says. The paths of the change count among its own, so that a folder whose last page
// the change takes away still holds a page.
function found(paths) {
  const checkout = sourcesIn(".");
  return checkout && pagesRead(checkout.sources, [...checkout.files, ...paths]);
}

// The script without a process. `env` is the environment of the run and `payload` the event that
// started it. `read(event, payload)` gives the paths of the change, as `changed` does,
// `ask(route)` asks the forge, as `gh` does, and `find(paths)` gives the pages that the tests of
// the crates read, as `found` does. The answer is what is written for the later jobs and what is
// said in the log. The change is read for a pull request and for the merge queue, the pages that
// tests read are found where that change touches a page outside crates/, and the forge is asked
// for a push alone.
export function main(env, payload, read, ask, find) {
  const event = env.GITHUB_EVENT_NAME || "";
  const paths = event === "pull_request" || event === "merge_group" ? read(event, payload) : null;
  const reads = paths && paths.some((file) => PAGE.test(file) && !file.startsWith("crates/")) ? find(paths) : [];
  const notes = [];
  const queued = event === "push" ? askQueue(env.GITHUB_REPOSITORY, env.GITHUB_SHA, ask, (line) => notes.push(line)) : null;
  const scope = decide(event, paths, queued, reads);
  // Each page of the change that a test reads, with each crate that reads it and a source of that
  // crate that names it. A path is said with its escapes, as in a JSON string, so that no text of
  // the change starts a line of the log or breaks one, where the runner would read it as a command.
  const plain = (text) => JSON.stringify(text).slice(1, -1);
  for (const file of paths && reads ? paths : []) {
    const by = new Map();
    for (const [, crate, source] of readsOf(file, reads)) if (!by.has(crate) || source < by.get(crate)) by.set(crate, source);
    const named = [...by].sort(([a], [b]) => (a < b ? -1 : 1)).map(([crate, source]) => `${plain(crate)} (${plain(source)})`);
    if (named.length) notes.push(`The page ${plain(file)} is read by a test of ${named.length > 1 ? `${named.slice(0, -1).join(", of ")} and of ${named.at(-1)}` : named[0]}.`);
  }
  const written = Object.entries(outputOf(scope)).map(([k, v]) => `${k}=${v}`);
  const counted = paths ? `${paths.length} ${paths.length === 1 ? "path" : "paths"} changed. ` : "";
  return { written, said: [`${counted}${scope.why[0].toUpperCase()}${scope.why.slice(1)}.`, ...notes, scope.said, ...written.map((line) => `  ${line}`)] };
}

if (isMain(import.meta.url)) {
  const payload = process.env.GITHUB_EVENT_PATH ? JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, "utf8")) : {};
  const { written, said } = main(process.env, payload, changed, gh, found);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, written.join("\n") + "\n");
  for (const line of said) console.log(line);
}
