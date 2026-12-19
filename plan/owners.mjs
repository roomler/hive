// Usage: node plan/owners.mjs <command> [options]
//
//   check [block]        hold a change against the ownership map. It fails when the change touches a path
//                        that is neither its block's nor shared with it. Without a block, the name of the
//                        branch gives it: b08-event-store is a change of B08.
//       --base <ref>         the branch the change is to be merged into. Default: origin/main, or main
//                            where there is no remote
//       --head <ref>         a commit, for a change that is committed. Default: the working tree, new files included
//       --changes <file>     read the change from a file and not from git: one line for a path, as
//                            `git diff --name-status` prints it. `-` reads standard input. The map
//                            of this checkout is then taken as the map of the branch
//       --base-map <file>    with --changes: the map of the branch, where this checkout holds the
//                            change. It is needed for a change that adds new ground to its block
//       --files <folder>     with --changes: the folder that holds the files of the change, as the
//                            top folder of the repository. Default: this checkout
//   lint                 check the map itself against the plan and the tree, and the manifests of the
//                        crates against the rule for their lines
//   who <path>...        say who owns each path
//
// The map is plan/owners.toml. Its rules are in plan/owner.mjs, and CONTRIBUTING.md says how to work with it.
//
// A change is what merging it does to the branch. Git merges the change into the branch as that
// branch stands now, without touching the checkout, and the check reads what is then different on
// the branch. So a change that left the branch a while ago is held against the branch of today, and
// a change that takes back what another change merged is seen to touch those paths. A change that
// does not merge as it stands is not judged: bring it up to date with the branch first. The check
// needs git 2.38 or later for this. What git writes for it goes into a folder of its own, which is
// removed again. The repository keeps its commits, its branches, its index and its settings as they
// were, and no hook of it runs. Git may renew the time of a file in its store when it meets an
// object there that it was about to write.
//
// Who owns a path is decided by the map of the branch, as the branch stands now. The map as the
// merge leaves it counts for two things only. A change may add new ground to the list of its own
// block. And the block that holds the map may change it, so a change in the name of that block is
// held against its own map: what lets such a change through is the person's approval, and not this
// check. Where the branch has no map yet, the change is held against its own as well.
//
// The check answers for a change that lands as that merge: as a merge commit, or as one commit that
// holds the same result. Where a forge replays the commits of a change one by one, what lands can be
// another result. A commit of the change that a later merge commit of the change took back comes
// back then. There the answer that counts is the one for the commit that is about to land, checked
// as `--head` against the tip it lands on.
//
// The check runs its own scripts from the checkout it is started in, and a change can alter those.
// Where the answer has to hold against the author of the change, as in CI, check out the branch that
// the change is to be merged into and run the scripts of that checkout. `check <block> --base
// <commit> --head <commit>` reads the change, the maps and the files it looks into from git, so the
// files of the change are never run.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { MAP, blocksIn, isPart, judge, lint, ownerOf, parseMap, unfitName } from "./owner.mjs";
import { plan as loadPlan, before } from "./lib.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const maxBuffer = 256 * 1024 * 1024;
// `env` is added to the environment that git runs in.
const runGit = (cwd, argv, env = null) => execFileSync("git", argv, { cwd, encoding: "utf8", maxBuffer, stdio: ["ignore", "pipe", "pipe"], ...(env ? { env: { ...process.env, ...env } } : {}) });
// What git said went wrong, on one line: its first line that names an error, or else its last one.
// The lines after the first are often hints, which say what to try and not what happened.
export const saidBy = (text) => {
  const lines = String(text || "").split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  return lines.find((l) => /^(?:fatal|error):/.test(l)) || lines[lines.length - 1] || "";
};

// The branch that a change is to be merged into. `cwd` is the top folder of the repository.
export function baseOf(cwd, base) {
  const has = (ref) => {
    try {
      runGit(cwd, ["rev-parse", "--verify", "--quiet", `${ref}^{commit}`]);
      return true;
    } catch {
      return false;
    }
  };
  const from = base || (has("origin/main") ? "origin/main" : "main");
  if (!has(from)) throw new Error(`there is no ${from} to compare with. Name a commit with --base`);
  return from;
}

// The map as a commit or a tree has it, or null where it has none. The map is a file under the one
// spelling of its name. Any other failure of git is an error and not a missing map, because a
// change is held against its own map where the branch has none.
export function mapAt(cwd, at, env = null) {
  const found = runGit(cwd, ["ls-tree", "-z", "--full-tree", at, "--", MAP], env);
  if (!found) return null;
  const m = /^(\d+) (\w+) ([0-9a-f]+)\t/.exec(found);
  if (!m || m[2] !== "blob" || m[1] === "120000") throw new Error(`${MAP} is not a file in ${at}`);
  return parseMap(runGit(cwd, ["cat-file", "blob", m[3]], env));
}

// The working tree as a commit that no branch holds: what `git add --all` and a commit would make
// of it. That is what is committed, what is changed, the new files that git does not ignore, and a
// file that git ignores once it is staged. It is built in an index of its own, so the index of the
// checkout is not touched. Where a merge is under way in the checkout, the commit has the parents
// that the merge commit will have: the working tree then holds the other side already, and a commit
// with one parent would be merged with that side a second time.
function snapshot(cwd, scratch, env) {
  const index = path.join(scratch, "index");
  const own = { ...env, GIT_INDEX_FILE: index, GIT_AUTHOR_NAME: "hive", GIT_AUTHOR_EMAIL: "hive@example.invalid", GIT_COMMITTER_NAME: "hive", GIT_COMMITTER_EMAIL: "hive@example.invalid" };
  // No setting of the checkout makes this index write a file anywhere else, or has it take the word
  // of a watcher of the checkout for what has changed. And no hook of the checkout runs: git starts
  // `post-index-change` whenever an index is written, this one as well, and such a hook could change
  // the checkout in a run that is to leave it as it was. So the hooks are looked for in a folder
  // that holds none.
  const hooks = path.join(scratch, "hooks");
  fs.mkdirSync(hooks, { recursive: true });
  const git = (...argv) => runGit(cwd, ["-c", "core.splitIndex=false", "-c", "core.fsmonitor=false", "-c", "core.untrackedCache=false", "-c", `core.hooksPath=${hooks.replace(/\\/g, "/")}`, ...argv], own).trim();
  // The index starts as a copy of the index of the checkout, which knows what is staged there. An
  // index made from HEAD would leave out a new file that was staged although git ignores it.
  const staged = runGit(cwd, ["rev-parse", "--path-format=absolute", "--git-path", "index"], env).trim();
  if (fs.existsSync(staged)) {
    // Git takes a file for unchanged when it looks as it did when the index was written, unless the
    // file is as young as the index. So the copy is no younger than the index it was made from.
    const age = fs.statSync(staged);
    fs.copyFileSync(staged, index);
    fs.utimesSync(index, age.atime, new Date(Math.floor(age.mtimeMs / 1000) * 1000));
  } else git("read-tree", "HEAD");
  git("add", "--all");
  const tree = git("write-tree");
  const noted = git("rev-parse", "--path-format=absolute", "--git-path", "MERGE_HEAD");
  const merging = fs.existsSync(noted) ? fs.readFileSync(noted, "utf8").split(/\r?\n/).filter((l) => /^[0-9a-f]{40,64}$/.test(l)) : [];
  if (!merging.length && tree === git("rev-parse", "HEAD^{tree}")) return git("rev-parse", "HEAD");
  return git("commit-tree", tree, "-p", "HEAD", ...merging.flatMap((c) => ["-p", c]), "-m", "the working tree", "--no-gpg-sign");
}

// The tree that a merge of a change into its branch leaves, as git would make it for a merge commit.
// A change that does not merge as it stands is not judged, because nothing says what it would do to
// the branch.
function mergeOf(cwd, branch, tip, change, env) {
  const r = spawnSync("git", ["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", tip, change], { cwd, encoding: "utf8", maxBuffer, env: { ...process.env, ...env } });
  if (r.error) throw r.error;
  const [tree, ...rest] = (r.stdout || "").split("\0");
  if (r.status === 0 && /^[0-9a-f]{40,64}$/.test(tree)) return tree;
  if (r.status === 1) {
    const paths = rest.slice(0, rest.indexOf("") === -1 ? rest.length : rest.indexOf("")).filter(Boolean);
    throw new Error(`The change does not merge into ${branch} as that branch stands now, so nothing says what it would do there.${paths.length ? ` In conflict:\n${paths.map((f) => `  ${f}`).join("\n")}\n` : " "}Bring the change up to date with ${branch}, by a merge or a rebase, and run the check again.`);
  }
  const said = saidBy(r.stderr) || `git merge-tree ended with ${r.status}`;
  throw new Error(`git could not merge the change into ${branch}: ${said}${/unknown option|usage:/i.test(r.stderr || "") ? "\nThe check needs git 2.38 or later." : ""}`);
}

// The text of files of a tree, by path, from one call of git. A path that is not a file there, or
// that holds a character git would not take on one line, is left out.
function textsOf(cwd, env, tree, paths) {
  const texts = new Map();
  const asked = paths.filter((f) => /^[\x20-\x7e]+$/.test(f));
  if (!asked.length) return texts;
  const out = execFileSync("git", ["cat-file", "--batch"], { cwd, maxBuffer, env: { ...process.env, ...env }, input: asked.map((f) => `${tree}:${f}\n`).join(""), stdio: ["pipe", "pipe", "pipe"] });
  // For each name git answers `<id> <kind> <size>`, a new line, the bytes and a new line, or one line
  // that ends with `missing`.
  let at = 0;
  for (const f of asked) {
    const end = out.indexOf(10, at);
    if (end === -1) break;
    const head = / (\w+) (\d+)$/.exec(out.toString("utf8", at, end));
    at = end + 1;
    if (!head) continue;
    const size = Number(head[2]);
    if (head[1] === "blob") texts.set(f, out.toString("utf8", at, at + size));
    at += size + 1;
  }
  return texts;
}

// What merging a change does to the branch that it is to be merged into. The change is the commit
// `head` or, without it, the working tree with its new files. `use` is called with:
//   branch    the name of the branch
//   changes   what the merge changes on the branch as it stands now, as { status, path }
//   tip       the map of the branch as it stands now, or null where the branch has none
//   head      the map as the merge leaves it, or null where it leaves none
//   read      (path) => the text of a file as the merge leaves it, or null
// The merge is made by git, in memory, as it would be made for a merge commit. That is what says
// what a change does to a branch. The difference since the commit at which the change left the
// branch does not: where the two have more than one such commit, git picks one, and a change that
// takes back what the branch merged from the other would show no trace of it.
//
// What git writes for this goes into a folder of its own, which is removed afterwards. The
// repository gains no object, and its index is not touched.
export function withMerge(cwd, { base, head } = {}, use) {
  const branch = baseOf(cwd, base);
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "hive-owners-"));
  try {
    const objects = runGit(cwd, ["rev-parse", "--path-format=absolute", "--git-path", "objects"]).trim();
    fs.mkdirSync(path.join(scratch, "objects"));
    // Git reads the second setting as a list. A path that holds the sign which parts the list, or
    // starts with a quote, is written in quotes there, as git asks for it.
    const listed = objects.startsWith('"') || objects.includes(path.delimiter) ? `"${objects.replace(/[\\"]/g, "\\$&")}"` : objects;
    const env = {
      GIT_OBJECT_DIRECTORY: path.join(scratch, "objects"),
      GIT_ALTERNATE_OBJECT_DIRECTORIES: [listed, process.env.GIT_ALTERNATE_OBJECT_DIRECTORIES].filter(Boolean).join(path.delimiter),
    };
    const git = (...argv) => runGit(cwd, argv, env);
    const commitOf = (ref) => git("rev-parse", "--verify", "--quiet", "--end-of-options", `${ref}^{commit}`).trim();
    const tip = commitOf(branch);
    let change;
    try {
      change = head ? commitOf(head) : snapshot(cwd, scratch, env);
    } catch (e) {
      throw new Error(head ? `there is no commit ${head}` : `the working tree could not be read: ${saidBy(e.stderr || e.message)}`);
    }
    const tree = mergeOf(cwd, branch, tip, change, env);
    const changes = [];
    const fields = git("diff", "--name-status", "--no-renames", "-z", tip, tree).split("\0");
    for (let i = 0; i + 1 < fields.length; i += 2) changes.push({ status: fields[i][0], path: fields[i + 1] });
    // The new files that the check may read are fetched in one call of git, and any other file by a call of its own.
    const texts = textsOf(cwd, env, tree, changes.filter((c) => c.status === "A" && isPart(c.path)).map((c) => c.path));
    const read = (f) => {
      if (texts.has(f)) return texts.get(f);
      try {
        return git("show", `${tree}:${f}`);
      } catch {
        return null;
      }
    };
    return use({ branch, changes, tip: mapAt(cwd, tip, env), head: mapAt(cwd, tree, env), read });
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true, maxRetries: 5 });
  }
}

// What a change touches, as { status, path }: see `withMerge`.
export const changed = (cwd, range = {}) => withMerge(cwd, range, (m) => m.changes);

// A path as git prints it. Git puts a path with an unusual character in quotes and writes that
// character as an escape: a letter outside ASCII as the octal numbers of its bytes.
function unquote(text) {
  if (!text.startsWith('"')) return text;
  if (text.length < 2 || !text.endsWith('"')) throw new Error(`a quoted path does not end: ${text}`);
  const simple = { a: 7, b: 8, t: 9, n: 10, v: 11, f: 12, r: 13, '"': 34, "\\": 92 };
  const bytes = [];
  const body = text.slice(1, -1);
  for (let i = 0; i < body.length; i++) {
    if (body[i] !== "\\") {
      bytes.push(...Buffer.from(body[i], "utf8"));
      continue;
    }
    const octal = /^[0-3][0-7]{2}/.exec(body.slice(i + 1));
    if (octal) {
      bytes.push(parseInt(octal[0], 8));
      i += 3;
    } else if (body[i + 1] in simple) {
      bytes.push(simple[body[i + 1]]);
      i += 1;
    } else throw new Error(`unknown escape in a quoted path: ${text}`);
  }
  return Buffer.from(bytes).toString("utf8");
}

// The lines of `git diff --name-status`, for a change that is handed over as text. A rename is read
// as a removal and an addition, and a copy as an addition.
export function readChanges(text) {
  const out = [];
  for (const line of text.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const [status, ...quoted] = line.split("\t");
    if (!/^[A-Z]\d*$/.test(status) || !quoted.length || quoted.length > 2 || (quoted.length === 2) !== /^[RC]/.test(status)) throw new Error(`not a line of git diff --name-status: ${line}`);
    const paths = quoted.map(unquote);
    if (status[0] === "R") out.push({ status: "D", path: paths[0] }, { status: "A", path: paths[1] });
    else if (status[0] === "C") out.push({ status: "A", path: paths[1] });
    else out.push({ status: status[0], path: paths[0] });
  }
  return out;
}

// Every file of the repository that is there: tracked, or new and not ignored. A tracked file with a
// name that Windows cannot hold stays in the list, although a checkout on Windows does not have it.
function filesOf(cwd) {
  const list = (...argv) => runGit(cwd, ["ls-files", "-z", ...argv]).split("\0").filter(Boolean);
  const there = (f) => f.split("/").some(unfitName) || fs.existsSync(path.join(cwd, f));
  return [...new Set([...list(), ...list("--others", "--exclude-standard")])].filter(there).sort();
}

function check(p, args) {
  const valueOf = (flag) => (args.includes(flag) ? args[args.indexOf(flag) + 1] : null);
  const flags = ["--base", "--head", "--changes", "--base-map", "--files"];
  let block = args.find((a, i) => !a.startsWith("--") && !flags.includes(args[i - 1]));
  if (!block) {
    const branch = runGit(root, ["rev-parse", "--abbrev-ref", "HEAD"]).trim();
    const m = /^[bB](\d\d)(?!\d)/.exec(branch);
    if (!m) throw new Error(`the branch ${branch} names no block. Say which: node plan/owners.mjs check B08`);
    block = "B" + m[1];
  }
  block = block.toUpperCase();
  if (!p.byId[block]) throw new Error(`${block} is not a block of the plan`);
  const from = valueOf("--changes");
  // Two maps: see `judge`. The map of the branch, as it stands now, decides, and the map as the
  // change leaves it says what the change adds. Git gives the change and both maps. For a change
  // that is handed over as text, the change has the map and the files of this checkout, and the
  // branch has the same map unless --base-map names another. The files that it looks into are those
  // of this checkout, unless --files names another folder.
  if (!from) return withMerge(root, { base: valueOf("--base"), head: valueOf("--head") }, (m) => report(p, block, m));
  const head = p.owners;
  const tip = valueOf("--base-map") ? parseMap(fs.readFileSync(valueOf("--base-map"), "utf8")) : head;
  const files = valueOf("--files") ?? root;
  const read = (f) => {
    try {
      return fs.readFileSync(path.join(files, f), "utf8");
    } catch {
      return null;
    }
  };
  return report(p, block, { branch: null, changes: readChanges(fs.readFileSync(from === "-" ? 0 : from, "utf8")), tip, head, read });
}

// Said of a file that goes with the folder beside it: see `ownerOf`.
const BESIDE = "A file beside a folder of its name is one module with that folder, and goes with it.";

// Judges a change and prints the answer. Ends with 0 when the change keeps to its paths, and with 1
// when it does not.
function report(p, block, { branch, changes, tip, head, read }) {
  if (!head) throw new Error(`the change leaves the repository without ${MAP}, so nothing says whose a path is`);
  const v = judge(head, block, changes, tip, read);

  const count = (n, what) => `${n} ${what}`;
  const parts = [count(v.own.length, "its own"), count(v.shared.length, "shared")];
  if (v.added.length) parts.push(count(v.added.length, "added for other blocks"));
  if (v.claimed.length) parts.push(count(v.claimed.length, "new in the map"));
  if (!v.ok) parts.push(count(v.foreign.length + v.nobody.length, "not its own"));
  console.log(`${block} · ${p.byId[block].title}: ${changes.length} ${changes.length === 1 ? "path" : "paths"}. ${parts.join(", ")}.`);
  if (v.by === "none before") console.log(`${branch} has no ${MAP} yet, so the change is held against its own.`);
  if (!v.ok) {
    const open = (v.by === "base" ? tip : head).open.map((o) => o.pattern).join(", ");
    console.log("\nNot its own:");
    for (const x of v.foreign) {
      if (x.among) console.log(`  ${x.path}\n      is shared among the blocks that own a path in ${x.among}${x.blocks.length ? `: ${x.blocks.join(", ")}` : ""}. ${block} owns none there.`);
      else console.log(`  ${x.path}\n      belongs to ${x.blocks.join(" and ")}, by ${x.pattern}`);
      if (x.beside) console.log(`      ${BESIDE}`);
      if (x.why) console.log(`      A block may add new ground to its own list in the map, and may change nothing else in it. This change does not keep to that:\n${x.why.map((w) => `        ${w}`).join("\n")}`);
      if (x.full) console.log(`      ${block} made the skeleton and may add the file of an empty crate or module there. This one is not empty, or it could not be read.`);
    }
    for (const x of v.nobody) console.log(`  ${x.path}\n      belongs to nobody${x.why ? `: ${x.why}` : ""}.`);
    if (v.nobody.some((x) => !x.why)) console.log(`\nA path that nobody owns is new ground. Under ${open || "no folder"}, a block adds it to its own list in ${MAP} as a part of its change: a folder with a plain name, or a file of source code. Anywhere else, and for any other file, it is asked for with a contract-change ticket.`);
  }
  if (v.claimed.length) console.log(`\nNew in the map, added to ${block}. Nobody had these paths:\n${v.claimed.map((t) => `  ${t}`).join("\n")}`);
  if (v.shared.length) {
    console.log("\nShared, each under its rule:");
    for (const rule of [...new Set(v.shared.map((x) => x.rule))]) {
      for (const x of v.shared.filter((s) => s.rule === rule)) console.log(`  ${x.path}`);
      console.log(`      ${rule}`);
    }
  }
  if (v.added.length) console.log(`\nAdded for other blocks: ${v.added.length} files of empty crates and modules, under paths of ${[...new Set(v.added.flatMap((x) => x.blocks))].length} blocks. ${block} made the skeleton and may add such a file, and no other.`);
  return v.ok ? 0 : 1;
}

function lintMap(p) {
  const problems = lint(p.owners, {
    blocks: p.blocks,
    before: (id) => before(p, p.byId[id]),
    joins: (id) => p.byId[id].after,
    files: filesOf(root),
    read: (f) => (fs.existsSync(path.join(root, f)) ? fs.readFileSync(path.join(root, f), "utf8") : null),
  });
  if (problems.length) {
    console.error("plan/owners.toml, the plan and the tree do not fit together:\n  " + problems.join("\n  "));
    return 1;
  }
  const inTurn = p.owners.rules.filter((r) => r.blocks.length > 1).length;
  console.log(`plan/owners.toml holds: ${p.owners.rules.length} patterns, ${inTurn} of them held in turn. Every file of the repository has an owner or is shared, and the manifests of the crates keep to the rule for their lines.`);
  return 0;
}

function who(p, paths) {
  if (!paths.length) throw new Error("name at least one path");
  for (const raw of paths) {
    const f = raw.replace(/\\/g, "/").replace(/^\.\//, "");
    const o = ownerOf(p.owners, f);
    if (o.kind === "none") console.log(`${f}\n    nobody${o.why ? `: ${o.why}` : ""}`);
    else if (o.kind === "shared" && o.among.length) console.log(`${f}\n    shared among the blocks that own a path in ${o.among.join("/")} (${blocksIn(p.owners, o.among).join(", ") || "none yet"}), by ${o.pattern}. ${o.rule}`);
    else if (o.kind === "shared") console.log(`${f}\n    shared, by ${o.pattern}. ${o.rule}`);
    else console.log(`${f}\n    ${o.blocks.map((id) => `${id} · ${p.byId[id].title}`).join(", then ")}, by ${o.pattern}`);
    if (o.beside) console.log(`    ${BESIDE}`);
  }
  return 0;
}

function main() {
  const [command, ...args] = process.argv.slice(2);
  const commands = { check, lint: lintMap, who };
  if (!commands[command]) {
    // The comment at the top of this file is the usage text.
    const lines = fs.readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n");
    console.log(lines.slice(0, lines.findIndex((l) => !l.startsWith("//"))).map((l) => l.slice(3)).join("\n"));
    return command ? 2 : 0;
  }
  try {
    return commands[command](loadPlan("ahead"), args);
  } catch (e) {
    console.error(e.message);
    return 2;
  }
}

if (process.argv[1] && fs.realpathSync.native(process.argv[1]) === fs.realpathSync.native(fileURLToPath(import.meta.url))) process.exitCode = main();
