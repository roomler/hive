// Usage: node tools/ci/scope.mjs
//
// Says which of the heavy checks a change needs, from the paths it touches, and writes the answer
// where the later jobs of the workflow read it ($GITHUB_OUTPUT):
//   rust    all, none, or the crates the change touches, as hive-core,hive-store
//   ui      true where the web UI is built
//   deps    true where the set of dependencies may have changed, so the advisories are read
//   heavy   true where any heavy job runs at all
//
// The light checks are not asked about here, because they run on every change: the plan, the docs,
// the tests of the scripts, the spelling.
//
// A pull request is judged by the merge of it that git holds. In the merge queue the whole
// workspace is checked, unless the change is light. Everything else, a push to the main branch or a
// run at night, checks all. Where the change cannot be read, all is checked as well.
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

// The scope of a run. `paths` is null where the change could not be read.
export function decide(event, paths) {
  if (event !== "pull_request" && event !== "merge_group") return { ...ALL, why: `a run on ${event} checks everything` };
  if (paths === null) return { ...ALL, why: "the change could not be read, so everything is checked" };
  const scope = scopeOf(paths);
  const light = scope.rust !== "all" && !scope.rust.length && !scope.ui;
  if (event === "merge_group" && !light) return { ...ALL, deps: scope.deps, why: "the merge queue checks the whole workspace" };
  return { ...scope, why: light ? "the change is light: no path of it needs a heavy check" : "the checks follow the paths of the change" };
}

export const outputOf = (s) => {
  const rust = s.rust === "all" ? "all" : s.rust.length ? s.rust.join(",") : "none";
  return { rust, ui: String(s.ui), deps: String(s.deps), heavy: String(rust !== "none" || s.ui) };
};

const git = (...argv) => execFileSync("git", argv, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });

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

if (isMain(import.meta.url)) {
  const event = process.env.GITHUB_EVENT_NAME || "";
  const payload = process.env.GITHUB_EVENT_PATH ? JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, "utf8")) : {};
  const paths = event === "pull_request" || event === "merge_group" ? changed(event, payload) : null;
  const scope = decide(event, paths);
  const out = outputOf(scope);
  const lines = Object.entries(out).map(([k, v]) => `${k}=${v}`);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, lines.join("\n") + "\n");
  console.log(`${paths ? `${paths.length} ${paths.length === 1 ? "path" : "paths"} changed. ` : ""}${scope.why[0].toUpperCase()}${scope.why.slice(1)}.`);
  for (const line of lines) console.log(`  ${line}`);
}
