// Usage: node tools/release/version.mjs [<tag>]
//        node tools/release/version.mjs --stamp <version>
//
// The version of a release, which its tag decides. The manifests of the Cargo workspace say 0.0.0,
// and a build from the checkout says so too. The release workflow stamps the version of the tag
// into its own checkout before it builds, and nothing of that is committed.
//
// A tag is `v<major>.<minor>.<patch>` for a release, or `v<major>.<minor>.<patch>-rc.<n>` for a
// candidate, with no zero in front of a number. Any other tag is refused, so that a mistyped tag
// builds nothing.
//
// The first form says the version of the tag, whether it is a candidate, and the tag before it:
// the highest tag of one of the two forms below it, candidates included, or nothing where there is
// none. Where the workflow runs, it writes them where the later jobs read them ($GITHUB_OUTPUT):
//   version     0.1.0-rc.2
//   candidate   true
//   before      v0.1.0-rc.1
//   from        v0.1.0-rc.1
// `from` is the tag that the upgrade starts from: the highest tag below this one that has a
// published release, which RELEASED_TAGS names, one tag on a line, as `gh release list
// --exclude-drafts` gives them. A candidate whose run failed has no release, and a release that is
// still a draft cannot be fetched, so the tag before need not be one. Without RELEASED_TAGS there
// is none, and the upgrade is not checked.
// The tag comes from the command line, or else from the run of the workflow: the name of its ref
// where that ref is a tag. A run by hand on a branch has no tag. It builds the version 0.0.0-dev,
// which is no candidate, and the tag before it is the highest of all.
//
// The second form writes the version into the root manifest, under [workspace.package], and into
// every crate of the Cargo workspace in the lock file, so that a build with `--locked` takes it.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { isMain } from "../ci/main.mjs";

// The two forms of a tag, and the version of a build without one.
const TAG = /^v((0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-rc\.(0|[1-9]\d*))?)$/;
export const DEV = "0.0.0-dev";

// The version of a tag, and whether it is a candidate. A tag of another form is refused.
export function parse(tag) {
  const m = TAG.exec(tag);
  if (!m) throw new Error(`${JSON.stringify(tag)} is no tag of a release: a tag is v<major>.<minor>.<patch>, or v<major>.<minor>.<patch>-rc.<n> for a candidate, with no zero in front of a number`);
  return { version: m[1], candidate: m[5] !== undefined };
}

// A version that a build may bear: that of a tag, or that of a build without one. Another is
// refused.
export function checked(version) {
  if (version !== DEV) parse(`v${version}`);
  return version;
}

// The numbers of a tag to compare it by: a release comes after each of its candidates.
const order = (tag) => {
  const m = TAG.exec(tag);
  return m && [Number(m[2]), Number(m[3]), Number(m[4]), m[5] === undefined ? Infinity : Number(m[5])];
};
const compare = (a, b) => {
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  return 0;
};

// The highest tag of `tags` below `tag`, candidates included, or "" where there is none. Tags of
// another form are passed over. Without a tag, the highest of all.
export function before(tags, tag) {
  const top = tag ? order(tag) : null;
  if (tag && !top) parse(tag);
  let best = "";
  for (const t of tags) {
    const at = order(t);
    if (!at || (top && compare(at, top) >= 0)) continue;
    if (!best || compare(at, order(best)) > 0) best = t;
  }
  return best;
}

// A line `version = "..."` of a table of a TOML file, with its line end.
const VERSION = /^(version\s*=\s*")[^"]*("\s*\r?)$/m;

// The root manifest and the lock file with `version` stamped in: the version of [workspace.package],
// and that of every package of the lock file that is a crate of the Cargo workspace, `hive` or a
// name that starts with `hive-` and has no `source`. A crate from outside keeps its version, and so
// does every other line. Where the manifest has no version under [workspace.package], or the lock
// file has no crate of the workspace, nothing is stamped and the stamp is refused.
export function stamp(manifest, lock, version) {
  checked(version);
  const tables = manifest.split(/^(?=\[)/m);
  const at = tables.findIndex((t) => /^\[workspace\.package\]\s*\r?$/m.test(t.split("\n")[0]));
  if (at < 0 || !VERSION.test(tables[at])) throw new Error("the root manifest has no line `version` under [workspace.package]");
  tables[at] = tables[at].replace(VERSION, `$1${version}$2`);
  let crates = 0;
  const packages = lock.split(/^(?=\[\[package\]\]\s*\r?$)/m).map((p) => {
    const name = /^name\s*=\s*"([^"]*)"\s*\r?$/m.exec(p)?.[1];
    if (!p.startsWith("[[package]]") || !(name === "hive" || name?.startsWith("hive-")) || /^source\s*=/m.test(p)) return p;
    if (!VERSION.test(p)) throw new Error(`the lock file has no version for the crate ${name}`);
    crates++;
    return p.replace(VERSION, `$1${version}$2`);
  });
  if (!crates) throw new Error("the lock file holds no crate of the Cargo workspace");
  return { manifest: tables.join(""), lock: packages.join("") };
}

// The version, whether it is a candidate, the tag before and the tag of the published release that
// the upgrade starts from, for a tag or for a run without one.
export function of(tag, tags, released = []) {
  const found = tag ? { ...parse(tag), before: before(tags, tag) } : { version: DEV, candidate: false, before: before(tags, null) };
  return { ...found, from: before(released, tag) };
}

// The tags of the published releases, one on a line, as RELEASED_TAGS names them.
export const releasedOf = (env) => (env.RELEASED_TAGS ?? "").split(/\r?\n/).map((line) => line.trim()).filter(Boolean);

// The tag that the run of the workflow names, or none.
export const tagOfRun = (env) => (env.GITHUB_REF_TYPE === "tag" ? env.GITHUB_REF_NAME || null : null);

// The tags of the checkout that may be tags of a release.
export const tagsOf = (root) => execFileSync("git", ["tag", "--list", "v*"], { cwd: root, encoding: "utf8" }).split(/\r?\n/).filter(Boolean);

if (isMain(import.meta.url)) {
  const root = new URL("../../", import.meta.url);
  const words = process.argv.slice(2);
  try {
    if (words[0] === "--stamp") {
      if (words.length !== 2) throw new Error("--stamp takes one version");
      const manifest = new URL("Cargo.toml", root);
      const lock = new URL("Cargo.lock", root);
      const done = stamp(fs.readFileSync(manifest, "utf8"), fs.readFileSync(lock, "utf8"), words[1]);
      fs.writeFileSync(manifest, done.manifest);
      fs.writeFileSync(lock, done.lock);
      console.log(`The Cargo workspace is stamped with the version ${words[1]}, in Cargo.toml and Cargo.lock.`);
    } else {
      if (words.length > 1 || words[0]?.startsWith("-")) throw new Error("the command takes one tag, or --stamp and a version");
      const tag = words[0] ?? tagOfRun(process.env);
      const found = of(tag, tagsOf(root), releasedOf(process.env));
      const lines = `version=${found.version}\ncandidate=${found.candidate}\nbefore=${found.before}\nfrom=${found.from}\n`;
      if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, lines);
      process.stdout.write(lines);
    }
  } catch (e) {
    console.error(`version: ${e.message}`);
    process.exit(1);
  }
}
