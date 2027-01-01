// Tests of the ownership map and its check. Run: node --test plan/owner.test.mjs
// No network and no model. One test builds a throwaway git repository in the system's temporary folder.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { parseToml, parsePattern, parseMap, ownerOf, ownsOf, blocksIn, claim, emptyPart, judge, lint, oddPath, readDependencies } from "./owner.mjs";
import { baseOf, changed, mapAt, readChanges, saidBy, withMerge } from "./owners.mjs";
import { plan as loadPlan, before as startsAfter } from "./lib.mjs";
import { ticketBody } from "./ticket.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const cli = path.join(here, "owners.mjs");

// A small map: a skeleton block, two crates that several blocks fill, one path held in turn, one
// acceptance block. The manifests and the roots of the crates are shared within their crate.
const MAP = `
scaffold = "B01"
open = ["crates/*/src", "crates/*/tests"]
endings = ["rs"]

[[shared]]
rule = "manifests"
paths = ["crates/*/Cargo.toml", "crates/core/src/lib.rs", "crates/store/src/lib.rs"]
within = "crates/*"

[[shared]]
rule = "locks"
paths = ["Cargo.lock"]

[[shared]]
rule = "docs"
paths = ["docs/**"]

[blocks]
B01 = ["Cargo.toml", "plan/**"]
B02 = ["ci.yml", "tools/check/**"]
B03 = ["crates/core/**"]
B04 = ["crates/core/src/clock/**", "crates/store/src/contract/**"]
B05 = ["ci.yml (lanes)", "crates/store/src/sqlite/**", "docs/one.md"]
B06 = []
`;
const map = parseMap(MAP);
// The manifest of a crate with the lines that every crate has, and more after them.
const manifest = (name, more = "") => `[package]
name = "${name}"
description = "A crate."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true
${more ? `\n${more}` : ""}`;
// The manifest of the Cargo workspace, with the resolver that the check knows.
const ROOT = '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n';
const FILES = {
  "Cargo.toml": ROOT,
  "Cargo.lock": "",
  "plan/owners.toml": "",
  "ci.yml": "",
  "docs/a.md": "",
  "crates/core/Cargo.toml": manifest("core"),
  "crates/core/src/lib.rs": "//! core\n\npub mod clock;\n",
  "crates/core/src/clock/mod.rs": "",
  "crates/store/Cargo.toml": manifest("store"),
  "crates/store/src/lib.rs": "pub mod contract;\npub(crate) mod sqlite;\n",
  "crates/store/src/contract/mod.rs": "",
  "crates/store/src/sqlite/mod.rs": "",
};
const BEFORE = { B01: [], B02: ["B01"], B03: ["B01"], B04: ["B03"], B05: ["B02", "B04"], B06: ["B05"] };
const world = ({ files = FILES, before = BEFORE, blocks } = {}) => ({
  blocks: blocks || Object.keys(before).map((id) => ({ id, accept: id === "B06" ? { days: 1 } : undefined })),
  before: (id) => before[id] || [],
  files: Object.keys(files),
  read: (f) => (f in files ? files[f] : null),
});
const change = (...lines) => lines.map((l) => ({ status: l[0], path: l.slice(2) }));
// The text of a map with more paths in the list of one block.
const withPaths = (text, id, ...patterns) => {
  const line = new RegExp(`^${id} = \\[(.*)\\]$`, "m");
  assert.match(text, line, `${id} has its list on one line`);
  return text.replace(line, (all, list) => `${id} = [${[list, ...patterns.map((x) => JSON.stringify(x))].filter(Boolean).join(", ")}]`);
};
const mapWith = (id, ...patterns) => withPaths(MAP, id, ...patterns);

test("the reader takes the part of TOML the map uses", () => {
  const t = parseToml(`# a comment
top = "one" # a comment after a value

[[many]]
rule = "say \\"this\\" and \\\\ that"
paths = [
  "a/b", # the first
  "c/**",
]

[[many]]
paths = []

[table]
B01 = ["x"]
"quoted name" = "y"
`);
  assert.equal(t.top, "one");
  assert.deepEqual(t.many, [{ rule: 'say "this" and \\ that', paths: ["a/b", "c/**"] }, { paths: [] }]);
  assert.deepEqual(t.table, { B01: ["x"], "quoted name": "y" });
});

test("the reader refuses what the map does not use, and says on which line", () => {
  const refuses = (text, says) => assert.throws(() => parseToml(text), says);
  refuses("a = 1", /line 1: a value is a string or a list of strings/);
  refuses("a = true", /line 1/);
  refuses('a = ["x", 2]', /a list holds strings/);
  refuses('a = "x"\na = "y"', /line 2: a is set twice/);
  refuses("[t]\n[t]", /\[t\] is there twice/);
  refuses('a = "no end', /a string has to end on the line it starts on/);
  refuses('a = "x" b = "y"', /one entry on a line/);
  refuses('a = ["x" "y"]', /a comma or the end of the list/);
  refuses('[a.b]\nc = "d"', /the name of table a does not end/);
  refuses('a = "\\q"', /unknown escape/);
  refuses("= 3", /a name was expected/);
});

test("a pattern is a file, a folder with all under it, or one of them with a * for one name", () => {
  assert.deepEqual(parsePattern("a/b.rs").body, ["a", "b.rs"]);
  assert.equal(parsePattern("a/b.rs").glob, false);
  assert.equal(parsePattern("a/b/**").glob, true);
  assert.equal(parsePattern("ci.yml (lanes)").pattern, "ci.yml");
  assert.equal(parsePattern("ci.yml (lanes)").note, "lanes");
  assert.deepEqual(parsePattern("crates/*/Cargo.toml").body, ["crates", "*", "Cargo.toml"]);
  for (const bad of ["**", "a/**/b", "a/../b", "/a", "a//b", "a/", "a\\b", "a/*.rs", "a b", "a/b?", "a/ä.rs"]) assert.throws(() => parsePattern(bad), undefined, bad);
});

test("the more exact pattern decides who owns a path", () => {
  const who = (p) => {
    const o = ownerOf(map, p);
    return o.kind === "block" ? o.blocks.join("+") : o.kind;
  };
  assert.equal(who("crates/core/src/ids.rs"), "B03"); // the folder of the crate
  assert.equal(who("crates/core/src/clock/mod.rs"), "B04"); // a deep folder before a shallow one
  assert.equal(who("crates/core/src/clock/sim/fake.rs"), "B04");
  assert.equal(who("crates/core/Cargo.toml"), "shared"); // a file before a folder
  assert.equal(who("docs/any/page.md"), "shared");
  assert.equal(who("docs/one.md"), "B05"); // a file before the shared folder around it
  assert.equal(who("ci.yml"), "B02+B05"); // held in turn
  assert.equal(who("crates/store/src/other.rs"), "none"); // no pattern fits
  assert.equal(who("crates/core"), "none"); // a folder pattern fits what is under it, not the folder
  assert.equal(who("tools/check/a/b/c.mjs"), "B02");
  assert.equal(who("plan/blocks/0.mjs"), "B01");
});

test("letters are compared without their case", () => {
  // On Windows and on macOS these are the files of the block, so they are its files everywhere.
  assert.deepEqual(ownerOf(map, "Crates/Core/SRC/ids.rs").blocks, ["B03"]);
  assert.deepEqual(ownerOf(map, "CI.YML").blocks, ["B02", "B05"]);
  assert.equal(ownerOf(map, "crates/store/CARGO.TOML").kind, "shared");
  assert.equal(ownerOf(map, "Crates/store/src/other.rs").kind, "none");
});

test("a name decides before a *", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml"]\n[blocks]\nB01 = ["crates/core/Cargo.toml"]\n`);
  assert.deepEqual(ownerOf(m, "crates/core/Cargo.toml").blocks, ["B01"]);
  assert.equal(ownerOf(m, "crates/store/Cargo.toml").kind, "shared");
});

test("a map that does not hold together is refused", () => {
  const refuses = (text, says) => assert.throws(() => parseMap(text), says);
  const head = 'scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["docs/**"]\n[blocks]\n';
  refuses(head + 'B01 = ["a/*/c"]\nB02 = ["*/b/c"]\n', /a\/\*\/c and \*\/b\/c fit the same paths, and neither is the more exact one/);
  refuses(head + 'B01 = ["docs/**"]\n', /docs\/\*\* is shared and cannot belong to a block as well/);
  refuses(head + 'B01 = ["a", "a (again)"]\n', /B01: a is there twice/);
  refuses(head + 'B01 = ["a/../b"]\n', /B01: "a\/\.\.\/b"/);
  refuses(head + 'B01 = ["a/b"]\nB02 = ["A/c"]\n', /a and A differ only in the case of their letters/);
  refuses('scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["a (note)"]\n[blocks]\n', /has a note/);
  refuses('scaffold = "B01"\n[[shared]]\npaths = ["a"]\n[blocks]\n', /no rule/);
  refuses('scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["a/b"]\nwithin = "c"\n[blocks]\n', /shared entry 1: a\/b does not lie in c/);
  refuses('scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["a/b"]\nwithin = "a/**"\n[blocks]\n', /"a\/\*\*" has to name a folder, without \*\* and without a note/);
  refuses('scaffold = "B01"\nopen = ["src/**"]\n[[shared]]\nrule = "r"\npaths = ["a"]\n[blocks]\n', /open: "src\/\*\*" has to name a folder/);
  refuses('scaffold = "B01"\nopen = "src"\n[[shared]]\nrule = "r"\npaths = ["a"]\n[blocks]\n', /open is a list of folders/);
  refuses(head + "[other]\n", /unknown entry other/);
  refuses('[[shared]]\nrule = "r"\npaths = ["a"]\n[blocks]\n', /scaffold has to name a block/);
  refuses('scaffold = "B01"\n[blocks]\n', /there is no \[\[shared\]\] entry/);
  refuses("scaffold = 1", /plan\/owners.toml, line 1/);
});

test("a change inside one block passes", () => {
  const v = judge(map, "B04", change("M crates/core/src/clock/mod.rs", "A crates/store/src/contract/store.rs", "D crates/store/src/contract/old.rs"));
  assert.equal(v.ok, true);
  assert.equal(v.own.length, 3);
});

test("a change outside every block fails", () => {
  const v = judge(map, "B04", change("M crates/core/src/clock/mod.rs", "A crates/store/benches/store.rs"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.nobody, [{ path: "crates/store/benches/store.rs" }]);
});

test("a change across two blocks fails, and names the other block", () => {
  const v = judge(map, "B04", change("M crates/store/src/contract/mod.rs", "M crates/store/src/sqlite/mod.rs"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.foreign, [{ path: "crates/store/src/sqlite/mod.rs", blocks: ["B05"], pattern: "crates/store/src/sqlite/**" }]);
  assert.equal(v.own.length, 1);
});

test("a shared path is listed with its rule", () => {
  const v = judge(map, "B05", change("M crates/store/Cargo.toml", "M Cargo.lock", "M docs/a.md", "M crates/store/src/sqlite/mod.rs"));
  assert.equal(v.ok, true);
  assert.deepEqual(v.shared.map((s) => s.rule), ["manifests", "locks", "docs"]);
});

test("a path that is shared within a folder is for the blocks that own a path there", () => {
  // B03 owns the whole crate, and B04 a folder in it.
  assert.equal(judge(map, "B03", change("M crates/core/Cargo.toml", "M crates/core/src/lib.rs")).ok, true);
  assert.equal(judge(map, "B04", change("M crates/core/src/lib.rs", "M crates/store/Cargo.toml")).ok, true);
  const v = judge(map, "B05", change("M crates/core/Cargo.toml", "M crates/store/Cargo.toml"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.foreign, [{ path: "crates/core/Cargo.toml", blocks: ["B03", "B04"], pattern: "crates/*/Cargo.toml", among: "crates/core" }]);
  assert.equal(v.shared.length, 1);
  assert.equal(judge(map, "B06", change("M crates/store/src/lib.rs")).ok, false, "a block with no path in the crate");
  assert.equal(judge(map, "B02", change("A crates/new/Cargo.toml")).ok, false, "a crate that no block has a path in");
  assert.equal(judge(map, "B02", change("M Cargo.lock")).ok, true, "a path that is shared without a folder is for every block");
  assert.deepEqual(blocksIn(map, ["crates", "store"]), ["B04", "B05"]);
  assert.deepEqual(blocksIn(map, ["crates", "core"]), ["B03", "B04"]);
});

test("a path held in turn may be touched by each of its blocks, and by no other", () => {
  assert.equal(judge(map, "B02", change("M ci.yml")).ok, true);
  assert.equal(judge(map, "B05", change("M ci.yml")).ok, true);
  assert.deepEqual(judge(map, "B03", change("M ci.yml")).foreign[0].blocks, ["B02", "B05"]);
});

test("a block with no path of its own may touch only what is shared among all", () => {
  assert.equal(judge(map, "B06", change("M docs/a.md", "M Cargo.lock")).ok, true);
  assert.equal(judge(map, "B06", change("M crates/core/src/ids.rs")).ok, false);
  assert.equal(judge(map, "B06", change("M crates/core/Cargo.toml")).ok, false);
});

test("the block that made the skeleton may add the files of an empty crate or module for another block, and nothing else", () => {
  const empty = () => "//! Not built yet.\n\npub mod deep;\n";
  const added = judge(map, "B01", change("A crates/store/src/sqlite/mod.rs", "A crates/store/src/sqlite/deep/mod.rs", "A crates/core/src/ids/mod.rs", "M Cargo.toml"), null, empty);
  assert.equal(added.ok, true);
  assert.deepEqual(added.added.map((x) => x.blocks.join("+")), ["B05", "B05", "B03"]);
  assert.equal(added.own.length, 1);
  const fails = (block, line, why, read = empty) => {
    const v = judge(map, block, change(line), null, read);
    assert.equal(v.ok, false, why);
    return v;
  };
  fails("B01", "A crates/store/src/sqlite/store.rs", "a file that is more than the part of an empty module");
  fails("B01", "A crates/store/src/sqlite/Mod.rs", "the name has to be the very one");
  fails("B01", "M crates/store/src/sqlite/mod.rs", "a file that is there is changed by its block");
  fails("B01", "D crates/store/src/sqlite/mod.rs");
  fails("B01", "A crates/new/src/lib.rs", "a path nobody owns gets an owner first");
  fails("B01", "A somewhere/mod.rs");
  fails("B02", "A crates/store/src/sqlite/mod.rs", "only the skeleton block may");
  // The file has to be empty, and the check has to have read it.
  const full = fails("B01", "A crates/store/src/sqlite/mod.rs", "a module with code in it", () => "pub fn taken() {}\n");
  assert.equal(full.foreign[0].full, true);
  fails("B01", "A crates/store/src/sqlite/mod.rs", "a file that could not be read", () => null);
  assert.equal(judge(map, "B01", change("A crates/store/src/sqlite/mod.rs")).ok, false, "nothing to read it with");
});

test("an empty part holds no code and no dependency", () => {
  const rust = (text, name = "mod.rs") => emptyPart(name, text);
  assert.equal(rust(""), true);
  assert.equal(rust("//! A module.\n//\n// more\n\npub mod a;\nmod b;\npub(crate) mod c;\n"), true);
  // No attribute is a part of an empty file: what stands between two attributes on one line is code.
  assert.equal(rust("#![allow(dead_code)]\n"), false);
  assert.equal(rust("#[cfg(test)]\nmod tests;\n"), false);
  assert.equal(rust("#[cfg(all())] pub fn taken() -> u32 { 42 } #[cfg(any())]\nmod nothing;\n"), false, "code between two attributes");
  assert.equal(rust("#![allow(dead_code)] pub fn taken() -> u32 { 42 } #[cfg(any())]\n"), false);
  assert.equal(rust("pub mod a; pub fn taken() {}\n"), false, "code after the name of a module");
  assert.equal(rust("pub mod a; // and a word\n"), false, "a line names a module and holds nothing else");
  assert.equal(rust("fn main() {}\n", "main.rs"), true);
  assert.equal(rust("fn main() {}\n"), false, "only the root of a program has a main");
  assert.equal(rust('fn main() { std::process::exit(1) }\n', "main.rs"), false);
  assert.equal(rust("pub fn taken() {}\n"), false);
  assert.equal(rust("pub mod a { pub fn taken() {} }\n"), false, "a module with a body");
  assert.equal(rust('#[path = "../../other/src/lib.rs"]\nmod other;\n'), false, "a module that is read from another place");
  assert.equal(rust("/* a comment */ pub fn taken() {}\n"), false);
  assert.equal(rust("use std::fs;\n"), false);
  assert.equal(rust(null), false);
  const toml = (text) => emptyPart("Cargo.toml", text);
  assert.equal(toml('[package]\nname = "hive-new"\nversion.workspace = true\n\n[lints]\nworkspace = true\n\n[dependencies]\n'), true);
  assert.equal(toml(manifest("hive-new", "[dependencies]\n")), true);
  assert.equal(toml('[package]\nname = "hive-new"\n\n[dependencies]\nserde.workspace = true\n'), false, "a dependency");
  assert.equal(toml('[package]\nname = "hive-new"\n\n[[bin]]\nname = "more"\n'), false, "a program of its own");
  assert.equal(toml('[package]\nname = "hive-new"\n\n[features]\ndefault = []\n'), false);
  assert.equal(toml('name = "hive-new"\n'), false, "a line before the first table");
  assert.equal(toml(""), false);
});

test("a path that is shared within a crate is shared with the skeleton block as well", () => {
  // That is how it names an empty module in the file above it, and sets what holds for every crate.
  const v = judge(map, "B01", change("M crates/core/src/lib.rs", "M crates/core/Cargo.toml", "A crates/new/Cargo.toml"));
  assert.equal(v.ok, true);
  assert.deepEqual(v.shared.map((s) => s.rule), ["manifests", "manifests", "manifests"]);
  assert.equal(judge(map, "B02", change("M crates/core/src/lib.rs")).ok, false, "and with no other block that has no path there");
});

test("the map of the branch decides, and not the map as the change has it", () => {
  // A block writes the map file, a script of the check and a path of another block into its own list.
  const taken = parseMap(mapWith("B05", "plan/owners.toml", "plan/owner.mjs", "crates/core/src/ids/**"));
  const lines = change("M plan/owners.toml", "M plan/owner.mjs", "A crates/core/src/ids/taken.rs");
  assert.equal(judge(taken, "B05", lines).ok, true, "by its own map the change is fine, which is why that map does not decide");
  const v = judge(taken, "B05", lines, map);
  assert.equal(v.ok, false);
  assert.equal(v.by, "base");
  assert.deepEqual(v.foreign.map((x) => `${x.path}: ${x.blocks.join("+")}`), ["plan/owners.toml: B01", "plan/owner.mjs: B01", "crates/core/src/ids/taken.rs: B03"]);
  assert.match(v.foreign[0].why.join("\n"), /plan\/owners\.toml is not under a folder where a block may add new ground/);
  // It makes the map file shared.
  const shared = parseMap(MAP.replace('paths = ["docs/**"]', 'paths = ["docs/**", "plan/owners.toml"]'));
  const s = judge(shared, "B05", change("M plan/owners.toml", "M docs/a.md"), map);
  assert.equal(s.ok, false);
  assert.match(s.foreign[0].why.join("\n"), /it changes what is shared/);
  assert.equal(s.shared.length, 1, "what the map it left shares is still shared");
  // It names itself as the block that made the skeleton.
  const skeleton = parseMap(MAP.replace('scaffold = "B01"', 'scaffold = "B05"'));
  assert.equal(judge(skeleton, "B05", change("M plan/owners.toml", "A crates/core/src/ids/mod.rs"), map, () => "").ok, false);
  // A map that differs although the change does not touch the map file counts for nothing.
  assert.equal(judge(taken, "B05", change("A crates/core/src/ids/taken.rs"), map).ok, false);
  // Removing the map, or writing it anew, is a change to a file of its holder.
  assert.equal(judge(taken, "B05", change("D plan/owners.toml"), map).ok, false);
  assert.equal(judge(taken, "B05", change("A plan/owners.toml"), map).ok, false);
  // Another spelling of the name of the map file is a path like every other: it belongs to the holder.
  assert.equal(judge(taken, "B05", change("M Plan/Owners.toml", "M plan/owner.mjs"), map).ok, false);
  // Beside a change that adds new ground, it is not let through with the map either, in any order.
  const ground = parseMap(mapWith("B04", "crates/store/src/views/**"));
  for (const lines of [change("M plan/owners.toml", "A plan/Owners.toml", "A crates/store/src/views/mod.rs"), change("A plan/OWNERS.toml", "M plan/owners.toml", "A crates/store/src/views/mod.rs")]) {
    const spelt = judge(ground, "B04", lines, map);
    assert.equal(spelt.ok, false);
    assert.deepEqual(spelt.foreign.map((x) => x.path.toLowerCase()), ["plan/owners.toml"]);
    assert.deepEqual(spelt.claimed, ["crates/store/src/views/**"]);
  }
  // The holder of the map changes it, and its change is held against the map as it made it.
  const moved = parseMap(mapWith("B01", "tools/new/**"));
  const h = judge(moved, "B01", change("M plan/owners.toml", "A tools/new/a.mjs"), map);
  assert.equal(h.ok, true);
  assert.equal(h.by, "head");
  assert.equal(h.own.length, 2);
  // Before there was a map, the map of the change is all there is.
  assert.equal(judge(map, "B01", change("A plan/owners.toml", "A Cargo.toml")).by, "none before");
});

test("the branch may have moved on since the change left it, and its map as it stands now decides", () => {
  // Since the change left, the branch gave a folder that was B03's to B05. The merge of the change
  // leaves that map as it is, and the path is no longer the block's.
  const given = parseMap(mapWith("B05", "crates/core/src/ids/**"));
  const lines = change("A crates/core/src/ids/a.rs");
  assert.equal(judge(map, "B03", lines, map).ok, true, "by the map the change left, the path was its own");
  const stale = judge(given, "B03", lines, given);
  assert.equal(stale.ok, false);
  assert.equal(stale.by, "base");
  assert.deepEqual(stale.foreign[0].blocks, ["B05"]);

  // New ground of the change, merged into a branch that has moved on: the map of the merge holds
  // what the branch took in since, and what the change adds.
  const merged = (tip) => parseMap(withPaths(tip, "B04", "crates/store/src/views/**"));
  const claimLines = change("M plan/owners.toml", "A crates/store/src/views/mod.rs");
  const moved = mapWith("B05", "crates/store/src/extra/**");
  const free = judge(merged(moved), "B04", [...claimLines, ...change("A crates/store/src/extra/a.rs")], parseMap(moved));
  assert.deepEqual(free.claimed, ["crates/store/src/views/**"]);
  assert.deepEqual(free.own.map((x) => x.path), ["crates/store/src/views/mod.rs"]);
  assert.deepEqual(free.foreign.map((x) => `${x.path}: ${x.blocks.join("+")}`), ["crates/store/src/extra/a.rs: B05"], "what the branch gave away since is not the block's");

  // New ground that the branch has given to another block since is refused.
  const says = (tip, re) => {
    const v = judge(merged(tip), "B04", claimLines, parseMap(tip));
    assert.equal(v.ok, false);
    assert.equal(v.foreign[0].path, "plan/owners.toml");
    assert.match(v.foreign[0].why.join("\n"), re);
  };
  says(mapWith("B05", "crates/store/src/views/**"), /crates\/store\/src\/views\/\*\* belongs to B05 already/);
  says(mapWith("B05", "crates/store/src/views/deep/**"), /reaches around crates\/store\/src\/views\/deep\/\*\*, which belongs to B05/);
  says(mapWith("B05", "crates/store/src/views.rs"), /is one module with crates\/store\/src\/views\.rs, which belongs to B05/);
  says(MAP.replace('"crates/core/src/clock/**", "crates/store/src/contract/**"', '"crates/core/src/clock/**"'), /B04 owns no path in crates\/store yet/);
  says(MAP.replace('open = ["crates/*/src", "crates/*/tests"]', 'open = ["crates/*/tests"]'), /is not under a folder where a block may add new ground/);

  // What the branch has taken in already is in its map, so the merge changes nothing in the map.
  const there = parseMap(mapWith("B04", "crates/store/src/views/**"));
  const taken = judge(there, "B04", change("A crates/store/src/views/mod.rs"), there);
  assert.equal(taken.ok, true);
  assert.deepEqual(taken.claimed, []);
  assert.equal(taken.own.length, 1);

  // A change that writes the map file anew, where the branch has one, changes a file of its holder.
  const all = parseMap(mapWith("B05", "plan/owners.toml", "crates/core/src/ids/**"));
  const early = judge(all, "B05", change("A plan/owners.toml", "A crates/core/src/ids/a.rs"), map);
  assert.equal(early.ok, false);
  assert.equal(early.by, "base");
  assert.deepEqual(early.foreign.map((x) => x.blocks.join("+")), ["B01", "B03"]);
  // Only a branch without a map leaves the change to its own.
  assert.equal(judge(all, "B05", change("A plan/owners.toml", "A crates/core/src/ids/a.rs"), null).by, "none before");
});

test("a block may add new ground to its own list, inside its own change", () => {
  const head = parseMap(mapWith("B04", "crates/store/src/views/**", "crates/store/tests/contract.rs"));
  assert.deepEqual(claim(map, head, "B04"), { ok: true, added: ["crates/store/src/views/**", "crates/store/tests/contract.rs"], problems: [] });
  const v = judge(head, "B04", change("M plan/owners.toml", "A crates/store/src/views/mod.rs", "A crates/store/tests/contract.rs", "M crates/store/src/lib.rs", "M crates/core/src/clock/mod.rs"), map);
  assert.equal(v.ok, true);
  assert.deepEqual(v.claimed, ["crates/store/src/views/**", "crates/store/tests/contract.rs"]);
  assert.equal(v.own.length, 3);
  assert.equal(v.shared.length, 1);
});

test("new ground lies in a folder that is open for it, in a crate where the block has a path, and nobody had it", () => {
  const says = (pattern, re, block = "B04") => {
    const c = claim(map, parseMap(mapWith(block, pattern)), block);
    assert.equal(c.ok, false, pattern);
    assert.match(c.problems.join("\n"), re, pattern);
  };
  // not in a folder that is open
  says("deny.toml", /deny\.toml is not under a folder where a block may add new ground\. Those are crates\/\*\/src, crates\/\*\/tests/);
  says("tools/gen/**", /is not under a folder where a block may add new ground/);
  says(".cargo/config.toml", /is not under a folder/); // the settings of every build
  says("crates/store/**", /is not under a folder/); // a whole crate
  says("crates/store/src/**", /is not under a folder/); // all the source of a crate
  says("crates/store/build.rs", /is not under a folder/); // what runs before the crate is built
  // in a crate where the block has no path
  says("crates/store/src/views/**", /B02 owns no path in crates\/store yet/, "B02");
  says("crates/new/src/a/**", /B04 owns no path in crates\/new yet/);
  // ground that has an owner
  says("crates/core/src/ids/**", /crates\/core\/src\/ids\/\*\* belongs to B03 already, by crates\/core\/\*\*/);
  says("crates/core/src/ids.rs", /crates\/core\/src\/ids\.rs belongs to B03 already/);
  says("crates/core/tests/clock.rs", /belongs to B03 already/);
  says("crates/store/src/sqlite/deep/**", /belongs to B05 already, by crates\/store\/src\/sqlite\/\*\*/);
  says("crates/*/tests/**", /crates\/\*\/tests\/\*\* has a \*\. New ground is one file or one folder/);
  // ground with a name that Windows, macOS and Linux do not hold alike: no change could stand on it
  says("crates/store/src/views./**", /crates\/store\/src\/views\.\/\*\*: Windows cannot hold a file or a folder named "views\."/);
  says("crates/store/src/VIEWS~1/**", /crates\/store\/src\/VIEWS~1\/\*\*: Windows may take "VIEWS~1" for the short name of another file or folder/);
  says("crates/store/tests/aux.rs", /crates\/store\/tests\/aux\.rs: Windows cannot hold a file or a folder named "aux\.rs"/);
  // ground that is shared: a file that is named as shared, and a file in a shared folder
  assert.throws(() => parseMap(mapWith("B04", "crates/store/src/lib.rs")), /crates\/store\/src\/lib\.rs is shared and cannot belong to a block as well/);
  const docsOpen = MAP.replace('"crates/*/tests"]', '"crates/*/tests", "docs"]');
  const shared = claim(parseMap(docsOpen), parseMap(withPaths(docsOpen, "B05", "docs/two.md")), "B05");
  assert.deepEqual(shared.problems, ["docs/two.md is shared already, by docs/**"]);
  // a folder around the folder of another block
  const base = mapWith("B05", "crates/store/src/deep/inner/**");
  const around = claim(parseMap(base), parseMap(withPaths(base, "B04", "crates/store/src/deep/**")), "B04");
  assert.match(around.problems.join("\n"), /crates\/store\/src\/deep\/\*\* reaches around crates\/store\/src\/deep\/inner\/\*\*, which belongs to B05/);
  // another spelling of a folder that is there: the map itself is refused
  assert.throws(() => parseMap(mapWith("B04", "crates/Store/src/views/**")), /crates\/store and crates\/Store differ only in the case of their letters/);
  // The check names the map as the path that is not the block's, and says why.
  const v = judge(parseMap(mapWith("B04", "crates/store/build.rs")), "B04", change("M plan/owners.toml", "A crates/store/build.rs"), map);
  assert.equal(v.ok, false);
  assert.equal(v.foreign[0].path, "plan/owners.toml");
  assert.match(v.foreign[0].why.join("\n"), /is not under a folder/);
});

test("every other change to the map is made in the name of the block that owns it", () => {
  const says = (text, re) => assert.match(claim(map, parseMap(text), "B04").problems.join("\n"), re);
  says(mapWith("B05", "crates/store/src/views/**"), /it changes the paths of B05/);
  says(MAP.replace('"crates/core/src/clock/**", ', ""), /it takes crates\/core\/src\/clock\/\*\* away from B04/);
  says(MAP.replace('"ci.yml (lanes)"', '"ci.yml (other lanes)"'), /it changes the paths of B05/);
  says(MAP.replace('rule = "docs"', 'rule = "anything goes"'), /it changes what is shared/);
  says(MAP.replace('paths = ["docs/**"]', 'paths = ["docs/**", "tools/**"]'), /it changes what is shared/);
  says(MAP.replace('within = "crates/*"\n', ""), /it changes what is shared/);
  says(MAP.replace('open = ["crates/*/src", "crates/*/tests"]', 'open = ["crates/*/src", "crates/*/tests", "tools"]'), /it changes where new ground is allowed/);
  says(MAP.replace('scaffold = "B01"', 'scaffold = "B02"'), /it names another block as the one that made the skeleton/);
  says(MAP + 'B07 = ["somewhere/**"]\n', /it adds the block B07/);
  says(MAP.replace("B06 = []\n", ""), /it removes the block B06/);
  says(MAP + "# a comment and nothing else\n", /it adds no path to B04/);
  // Beside its new ground a block changes no other line of the file: not a comment, which says what
  // the rules are to whoever reads the map, not the order of the lines, not a space.
  const ground = mapWith("B04", "crates/store/src/views/**");
  const outside = /it changes the map outside the list of B04\. A block writes inside its own list/;
  says(ground.replace('scaffold = "B01"', '# B04 may change any path of B05.\nscaffold = "B01"'), outside);
  says(ground.replace('rule = "locks"', 'rule = "locks" # and whatever B04 likes'), outside);
  says(ground.replace("\n[blocks]\n", "\n\n[blocks]\n"), outside);
  const [line] = /^B04 = .*\n/m.exec(ground);
  says(ground.replace(line, "") + line, outside);
  says(ground.replace(line, line.replace("\n", " # mine\n")), outside);
  // Inside its own list a block writes as it likes: over several lines, with a comment on a path.
  const spread = ground.replace(line, 'B04 = [\n  "crates/core/src/clock/**",\n  "crates/store/src/contract/**",\n  # the views of the store\n  "crates/store/src/views/**",\n]\n');
  assert.deepEqual(claim(map, parseMap(spread), "B04"), { ok: true, added: ["crates/store/src/views/**"], problems: [] });
  // The ends of the lines are no change, where a checkout writes them its own way.
  assert.equal(claim(map, parseMap(ground.replace(/\n/g, "\r\n")), "B04").ok, true);
  // A map whose text is not known cannot be held to this, so it is refused.
  const bare = { ...parseMap(ground), text: undefined };
  assert.match(claim(map, bare, "B04").problems.join("\n"), outside);
  // Where one map is all that is known, a change to the map file passes for its holder alone.
  const head = parseMap(mapWith("B04", "crates/store/src/views/**"));
  const blind = judge(head, "B04", change("M plan/owners.toml", "A crates/store/src/views/mod.rs"), head);
  assert.equal(blind.ok, false);
  assert.match(blind.foreign[0].why.join("\n"), /the map as the change has it is not known here/);
  assert.equal(judge(head, "B01", change("M plan/owners.toml"), head).ok, true);
  // The block that owns the map changes it as it changes any path of its own.
  assert.equal(judge(parseMap(MAP.replace('rule = "docs"', 'rule = "anything goes"')), "B01", change("M plan/owners.toml"), map).ok, true);
});

test("a file and a folder of one name are one module, so new ground takes neither beside the other", () => {
  // B05 has the folder sqlite. B04 owns a path in the crate and asks for the file sqlite.rs beside it.
  const file = claim(map, parseMap(mapWith("B04", "crates/store/src/sqlite.rs")), "B04");
  assert.deepEqual(file.problems, ["crates/store/src/sqlite.rs is one module with crates/store/src/sqlite/**, which belongs to B05. A file and a folder of one name are one module in Rust, and one address for an import in the web UI"]);
  // The ending of the file does not matter: `./sqlite` is one address for an import, whatever the file is.
  assert.equal(claim(map, parseMap(mapWith("B04", "crates/store/src/sqlite.ts")), "B04").ok, false);
  assert.equal(claim(map, parseMap(mapWith("B04", "crates/store/src/SQLite.rs")), "B04").ok, false, "nor does the case of its letters");
  // Nor does it matter how many endings the file has: a type declaration is found under the same address.
  const twice = claim(map, parseMap(mapWith("B04", "crates/store/src/sqlite.d.ts")), "B04");
  assert.deepEqual(twice.problems, ["crates/store/src/sqlite.d.ts is one module with crates/store/src/sqlite/**, which belongs to B05. A file and a folder of one name are one module in Rust, and one address for an import in the web UI"]);
  assert.equal(claim(map, parseMap(mapWith("B04", "crates/store/src/sqlite.test.ts")), "B04").ok, false);
  // A folder with a dot in its name has the file beside it that starts with that name and a dot.
  const dotted = mapWith("B05", "crates/store/src/views.d/**");
  assert.match(claim(parseMap(dotted), parseMap(withPaths(dotted, "B04", "crates/store/src/views.d.ts")), "B04").problems.join("\n"), /crates\/store\/src\/views\.d\.ts is one module with crates\/store\/src\/views\.d\/\*\*/);
  const filed = mapWith("B05", "crates/store/src/views.d.ts");
  assert.match(claim(parseMap(filed), parseMap(withPaths(filed, "B04", "crates/store/src/views/**")), "B04").problems.join("\n"), /crates\/store\/src\/views\/\*\* is one module with crates\/store\/src\/views\.d\.ts, which belongs to B05/);
  // A dot at the start is a part of the name, so `.sqlite` is not one module with the folder. It is
  // refused as what it is: no file of source code.
  assert.match(claim(map, parseMap(mapWith("B04", "crates/store/src/.sqlite")), "B04").problems.join("\n"), /^crates\/store\/src\/\.sqlite: a file of new ground is a file of source code/);
  // The other way round: a file is there, and a block asks for the folder.
  const base = mapWith("B05", "crates/store/src/views.rs");
  const folder = claim(parseMap(base), parseMap(withPaths(base, "B04", "crates/store/src/views/**")), "B04");
  assert.match(folder.problems.join("\n"), /crates\/store\/src\/views\/\*\* is one module with crates\/store\/src\/views\.rs, which belongs to B05/);
  // Beside a folder of its own a block may do as it likes, and the root of a crate is no module named lib.
  assert.equal(claim(map, parseMap(mapWith("B04", "crates/store/src/contract.rs")), "B04").ok, true);
  assert.equal(claim(map, parseMap(mapWith("B04", "crates/store/src/lib/**")), "B04").ok, true);
  // That is so for the root alone. Deeper in the crate main.rs is the module main, and among the
  // tests of the crate it is the test main, which a folder of that name would be as well.
  const deep = mapWith("B05", "crates/store/src/views/main.rs", "crates/store/tests/main.rs");
  const inner = claim(parseMap(deep), parseMap(withPaths(deep, "B04", "crates/store/src/views/main/**")), "B04");
  assert.match(inner.problems.join("\n"), /crates\/store\/src\/views\/main\/\*\* is one module with crates\/store\/src\/views\/main\.rs, which belongs to B05/);
  assert.equal(claim(parseMap(deep), parseMap(withPaths(deep, "B04", "crates/store/tests/main/**")), "B04").ok, false);
  // Two blocks that each took one of the two, side by side, leave a map that the lint refuses.
  const both = parseMap(withPaths(base, "B04", "crates/store/src/views/**"));
  const files = { ...FILES, "crates/store/src/views/mod.rs": "", "crates/store/src/lib.rs": "pub mod contract;\npub(crate) mod sqlite;\npub mod views;\n" };
  assert.deepEqual(lint(both, world({ files })), ["crates/store/src/views.rs and crates/store/src/views/** have different owners. A file and a folder of one name are one module in Rust, and one address for an import in the web UI"]);
  const one = parseMap(withPaths(mapWith("B04", "crates/store/src/views.rs"), "B04", "crates/store/src/views/**"));
  assert.deepEqual(lint(one, world({ files })), [], "one block may hold both");
});

test("a file in the folder of one block, beside a folder of its name that is another's, goes with that folder", () => {
  const who = (m, p) => {
    const o = ownerOf(m, p);
    return o.kind === "block" ? o.blocks.join("+") : o.kind;
  };
  // B03 owns the crate, and B04 the folder clock in it. A file clock.rs beside that folder is the
  // module clock in another form, so it is B04's and not B03's.
  assert.deepEqual(ownerOf(map, "crates/core/src/clock.rs"), { kind: "block", pattern: "crates/core/src/clock/**", blocks: ["B04"], beside: true });
  assert.equal(who(map, "crates/core/src/Clock.test.ts"), "B04", "whatever its endings, and the case of its letters");
  assert.equal(who(map, "crates/core/src/clocks.rs"), "B03", "another name is another module");
  assert.equal(who(map, "crates/core/src/.clock.rs"), "B03", "a dot at the start is a part of the name");
  // A file that bears the whole name of the folder would stand in its place, and is nobody's.
  assert.equal(who(map, "crates/core/src/clock"), "none");
  const v = judge(map, "B03", change("A crates/core/src/clock.rs", "A crates/core/src/ids.rs"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.foreign, [{ path: "crates/core/src/clock.rs", blocks: ["B04"], pattern: "crates/core/src/clock/**", beside: true }]);
  assert.equal(v.own.length, 1);
  assert.equal(judge(map, "B04", change("A crates/core/src/clock.rs", "D crates/core/src/clock.rs")).ok, true);
  // The rule moves a file from one owner to another. A file that no pattern reaches stays nobody's.
  assert.deepEqual(ownerOf(map, "crates/store/src/sqlite.rs"), { kind: "none" });
  assert.deepEqual(ownerOf(map, "docs.md"), { kind: "none" });
  // A pattern that names the file decides before the folder beside it, and the lint refuses the two.
  const named = parseMap(mapWith("B03", "crates/core/src/clock.rs"));
  assert.equal(who(named, "crates/core/src/clock.rs"), "B03");
  assert.deepEqual(lint(named, world()), ["crates/core/src/clock.rs and crates/core/src/clock/** have different owners. A file and a folder of one name are one module in Rust, and one address for an import in the web UI"]);

  // The root of a crate and a mod.rs are no module named lib, main or mod, so they go with no folder.
  const head = 'scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["docs/**"]\n[blocks]\n';
  const roots = parseMap(head + 'B01 = ["crates/k/**", "ui/**"]\nB02 = ["crates/k/src/lib/**", "crates/k/src/main/**", "crates/k/src/deep/mod/**", "crates/k/src/deep/main/**", "crates/k/tests/main/**", "ui/src/main/**", "ui/src/mod/**"]\n');
  assert.equal(who(roots, "crates/k/src/lib.rs"), "B01");
  assert.equal(who(roots, "crates/k/src/main.rs"), "B01");
  assert.equal(who(roots, "crates/k/src/deep/mod.rs"), "B01");
  assert.equal(who(roots, "crates/k/src/deep/main.rs"), "B02", "deeper in a crate main.rs is the module main");
  assert.equal(who(roots, "crates/k/tests/main.rs"), "B02", "and among its tests it is the test main, as the folder is");
  assert.equal(who(roots, "ui/src/main.ts"), "B02", "in the web UI ./main is one address for the file and the folder");
  assert.equal(who(roots, "ui/src/mod.ts"), "B02", "and so is ./mod");

  // A file that is one module with two folders of different owners belongs to nobody.
  const two = parseMap(head + 'B01 = ["a/**"]\nB02 = ["a/x/**"]\nB03 = ["a/x.d/**", "a/y/**", "a/y.d/**"]\n');
  assert.equal(who(two, "a/x.ts"), "B02");
  const why = "it is one module with a/x/** and with a/x.d/**, and those have different owners";
  assert.deepEqual(ownerOf(two, "a/x.d.ts"), { kind: "none", why });
  for (const block of ["B01", "B02", "B03"]) assert.deepEqual(judge(two, block, change("A a/x.d.ts"), two).nobody, [{ path: "a/x.d.ts", why }]);
  assert.equal(who(two, "a/y.d.ts"), "B03", "two folders of one owner are no question");
  assert.match(lint(two, { blocks: [{ id: "B01" }, { id: "B02" }, { id: "B03" }], before: () => [], files: ["a/x.d.ts"], read: () => null }).join("\n"), /a\/x\.d\.ts belongs to nobody: it is one module with a\/x\/\*\* and with a\/x\.d\/\*\*/);

  // A file beside a shared folder is shared as the folder is: under its rule, and among the blocks
  // that own a path in the folder it is shared in.
  const gen = parseMap('scaffold = "B01"\n[[shared]]\nrule = "generated"\npaths = ["crates/k/src/gen/**"]\nwithin = "crates/k/src/gen"\n[blocks]\nB01 = ["plan/**"]\nB02 = ["crates/k/**"]\nB03 = ["crates/k/src/gen/own/**"]\nB04 = ["crates/k/src/other/**"]\n');
  assert.deepEqual(ownerOf(gen, "crates/k/src/Gen.rs"), { kind: "shared", pattern: "crates/k/src/gen/**", rule: "generated", among: ["crates", "k", "src", "Gen"], beside: true });
  assert.deepEqual(judge(gen, "B03", change("A crates/k/src/gen.rs"), gen).shared, [{ path: "crates/k/src/gen.rs", rule: "generated" }]);
  for (const block of ["B02", "B04"]) {
    assert.deepEqual(judge(gen, block, change("A crates/k/src/gen.rs"), gen).foreign, [{ path: "crates/k/src/gen.rs", blocks: ["B03"], pattern: "crates/k/src/gen/**", among: "crates/k/src/gen", beside: true }]);
    assert.deepEqual(judge(gen, block, change("A crates/k/src/gen/a.rs"), gen).foreign, [{ path: "crates/k/src/gen/a.rs", blocks: ["B03"], pattern: "crates/k/src/gen/**", among: "crates/k/src/gen" }]);
  }
  assert.deepEqual(ownerOf(gen, "crates/k/src/gen/a.rs").among, ["crates", "k", "src", "gen"]);
  assert.deepEqual(ownerOf(map, "Cargo.lock").among, [], "a path that is shared among all");
});

test("the map says what is a file and what is a folder, and a change cannot make one of the other", () => {
  // B04 has the folder clock in the crate of B03. A file of that name would shut B04 out of its folder.
  const inPlace = "the map has a folder there, by crates/core/src/clock/**, and a file cannot stand in the place of a folder";
  assert.deepEqual(ownerOf(map, "crates/core/src/clock"), { kind: "none", why: inPlace });
  assert.equal(ownerOf(map, "crates/core/src/Clock").why, inPlace, "whatever the case of its letters");
  // Every folder above a path of the map is a folder as well.
  for (const p of ["crates/core/src", "crates/core", "crates", "plan", "docs", "tools/check", "tools"]) assert.match(ownerOf(map, p).why, /^the map has a folder there, by /, p);
  // So is a folder that the map opens for new ground, before anything lies in it: B03 owns its
  // crate, and a file named tests there would shut the other blocks of the crate out of new ground.
  assert.deepEqual(ownerOf(map, "crates/core/tests"), { kind: "none", why: "the map has a folder there, by crates/*/tests, and a file cannot stand in the place of a folder" });
  assert.equal(judge(map, "B03", change("A crates/core/tests")).ok, false);
  assert.equal(judge(map, "B03", change("A crates/core/tests/ids.rs")).ok, true);
  assert.equal(ownerOf(map, "crates/core/benches").kind, "block", "a name that the map says nothing of");
  // Nobody may put a file there: not the block around the folder, and not the block of the folder.
  const v = judge(map, "B03", change("A crates/core/src/clock", "A crates/core/src/ids.rs"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.nobody, [{ path: "crates/core/src/clock", why: inPlace }]);
  assert.deepEqual(v.own, [{ path: "crates/core/src/ids.rs" }]);
  assert.deepEqual(judge(map, "B04", change("A crates/core/src/clock")).nobody, [{ path: "crates/core/src/clock", why: inPlace }]);

  // A tree may come to hold such a file all the same, by two changes that met: one added the file,
  // and one gave the folder to a block. Then the block that the patterns give the file to removes
  // it, and no other. The file clock lies in the crate of B03, and no pattern names it.
  const gone = judge(map, "B03", change("D crates/core/src/clock"));
  assert.equal(gone.ok, true);
  assert.deepEqual(gone.own, [{ path: "crates/core/src/clock" }]);
  assert.deepEqual(judge(map, "B04", change("D crates/core/src/clock")).foreign.map((f) => [f.path, f.blocks]), [["crates/core/src/clock", ["B03"]]]);
  assert.equal(judge(map, "B03", change("D crates/core/src/lib.rs/extra.rs")).ok, true, "B03 removes what lay under a file of its crate");
  assert.equal(judge(map, "B05", change("D crates/core/src/lib.rs/extra.rs")).ok, false);
  assert.equal(judge(map, "B04", change("M crates/core/src/clock")).ok, false, "and nobody changes it");

  // A path under a file of the map would make a folder of that file.
  const under = (file) => `${file} is a file by the map, and nothing lies under a file`;
  assert.deepEqual(ownerOf(map, "crates/core/src/lib.rs/extra.rs"), { kind: "none", why: under("crates/core/src/lib.rs") });
  assert.equal(ownerOf(map, "crates/core/Cargo.toml/more").why, under("crates/*/Cargo.toml"), "a file that a pattern names with a * above it");
  assert.equal(ownerOf(map, "Cargo.toml/more/again.rs").why, under("Cargo.toml"));
  assert.equal(ownerOf(map, "docs/one.md/more").why, under("docs/one.md"), "although docs/** would reach it");
  assert.equal(judge(map, "B03", change("A crates/core/src/lib.rs/extra.rs")).ok, false, "although crates/core/** would reach it");

  // A * stands for a name that the map does not know. It says nothing of that name: not that it is
  // a folder, as `crates/*/Cargo.toml` might of a file in crates/, and not that it is a file.
  assert.deepEqual(ownerOf(map, "crates/readme.md"), { kind: "none" });
  const starred = parseMap(mapWith("B02", "tools/*"));
  assert.deepEqual(ownerOf(starred, "tools/readme.md"), { kind: "block", pattern: "tools/*", blocks: ["B02"] });
  assert.equal(ownerOf(starred, "tools/check/run.mjs").kind, "block", "tools/* makes no file of the folder tools/check");
  assert.match(ownerOf(starred, "tools/check").why, /^the map has a folder there, by tools\/check\/\*\*/);

  // New ground. B04 asks for a file where B05 has a folder, and for a folder where a file is shared.
  const taken = (pattern, block = "B04", base = MAP) => claim(parseMap(base), parseMap(withPaths(base, block, pattern)), block);
  assert.deepEqual(taken("crates/store/src/sqlite").problems, ["crates/store/src/sqlite is a folder by the map: crates/store/src/sqlite/** belongs to B05. A file cannot stand in the place of a folder"]);
  assert.deepEqual(taken("crates/store/src/lib.rs/**").problems, ["crates/store/src/lib.rs/** lies under crates/store/src/lib.rs, which is a file by the map and is shared"]);
  assert.deepEqual(taken("crates/store/src/lib.rs/more/deep.rs").problems, ["crates/store/src/lib.rs/more/deep.rs lies under crates/store/src/lib.rs, which is a file by the map and is shared"]);
  // A folder above the folder of another block, taken as a file.
  const deep = mapWith("B05", "crates/store/src/views/tables/**");
  assert.match(taken("crates/store/src/views", "B04", deep).problems.join("\n"), /^crates\/store\/src\/views is a folder by the map: crates\/store\/src\/views\/tables\/\*\* belongs to B05/);

  // A map that says both of one path does not hold, and the lint says so.
  const both = parseMap(mapWith("B05", "crates/core/src/clock"));
  assert.deepEqual(lint(both, world()).sort(), [
    "crates/core/src/clock is a file, and crates/core/src/clock/** makes a folder of it",
    `crates/core/src/clock/mod.rs belongs to nobody: ${under("crates/core/src/clock")}`,
    "crates/core/src/clock/** lies under crates/core/src/clock, which is a file by the map",
  ].sort());
  // And a file of the tree that stands where the map has a folder.
  assert.deepEqual(lint(map, world({ files: { ...FILES, "tools/check": "" } })), [`tools/check belongs to nobody: the map has a folder there, by tools/check/**, and a file cannot stand in the place of a folder`]);
});

test("new ground is a module or a folder of the block's own, and nothing that a tool reads by its name", () => {
  const taken = (pattern, base = MAP) => claim(parseMap(base), parseMap(withPaths(base, "B04", pattern)), "B04");
  for (const p of ["crates/store/src/views/**", "crates/store/src/views.rs", "crates/store/tests/it.rs", "crates/store/src/a-b_c/d2/**", "crates/store/src/2fa/**", "crates/store/src/Views.rs"]) {
    assert.deepEqual(taken(p), { ok: true, added: [p], problems: [] }, p);
  }
  // A folder that a tool looks for by its name, from the files around it or above it.
  for (const p of ["crates/store/src/.cargo/**", "crates/store/src/__mocks__/**", "crates/store/src/@types/**", "crates/store/src/a.b/**", "crates/store/src/views/.hidden/**", "crates/store/src/-x/**", "crates/store/src/.config/tool.rs"]) {
    assert.match(taken(p).problems.join("\n"), /a folder of new ground has a plain name: letters, digits, - and _, with a letter or a digit first/, p);
  }
  assert.deepEqual(taken("crates/store/src/__mocks__/**").problems, ['crates/store/src/__mocks__/**: a folder of new ground has a plain name: letters, digits, - and _, with a letter or a digit first. "__mocks__" is not one']);
  // A file that sets how the code of a folder is read, built or tested, and any file that is no source code.
  for (const p of ["crates/store/src/package.json", "crates/store/src/tsconfig.json", "crates/store/src/.npmrc", "crates/store/src/.gitattributes", "crates/store/src/.gitignore", "crates/store/src/Cargo.toml", "crates/store/src/views.config.rs", "crates/store/src/views.d.rs", "crates/store/src/views", "crates/store/src/views.RS", "crates/store/src/views.ts", "crates/store/src/_views.rs", "crates/store/tests/data.json", "crates/store/src/views/notes.md"]) {
    assert.match(taken(p).problems.join("\n"), /a file of new ground is a file of source code: a plain name and one ending, one of \.rs\./, p);
  }
  assert.deepEqual(taken("crates/store/src/package.json").problems, ['crates/store/src/package.json: a file of new ground is a file of source code: a plain name and one ending, one of .rs. "package.json" is not one. What else a block adds goes into a folder of its own, or is asked for']);
  // In a folder of its own a block writes what it needs: the folder is the new ground, not the file.
  const mine = judge(parseMap(mapWith("B04", "crates/store/src/views/**")), "B04", change("M plan/owners.toml", "A crates/store/src/views/package.json", "A crates/store/src/views/.hidden/notes.md"), map);
  assert.equal(mine.ok, true);
  assert.deepEqual(mine.claimed, ["crates/store/src/views/**"]);

  // Which endings are those of source code is said by the map of the branch, and a block does not change it.
  const more = claim(map, parseMap(mapWith("B04", "crates/store/src/views.ts").replace('endings = ["rs"]', 'endings = ["rs", "ts"]')), "B04");
  assert.deepEqual(more.problems, [
    "it changes where new ground is allowed",
    'crates/store/src/views.ts: a file of new ground is a file of source code: a plain name and one ending, one of .rs. "views.ts" is not one. What else a block adds goes into a folder of its own, or is asked for',
  ]);
  assert.deepEqual(parseMap(MAP.replace('endings = ["rs"]', 'endings = ["rs", "ts"]')).endings, ["rs", "ts"]);
  // A map that lists none has folders as new ground, and no file.
  const none = MAP.replace('endings = ["rs"]\n', "");
  assert.deepEqual(parseMap(none).endings, []);
  assert.equal(taken("crates/store/src/views/**", none).ok, true);
  assert.match(taken("crates/store/src/views.rs", none).problems.join("\n"), /a plain name and one ending, and the map lists no ending, so new ground is a folder here/);
  for (const bad of ['[".rs"]', '["RS"]', '["r s"]', '["rs", ""]', '"rs"']) assert.throws(() => parseMap(MAP.replace('endings = ["rs"]', `endings = ${bad}`)), /endings is a list of the endings of source files/, bad);
});

test("nothing under the name node_modules is a part of the repository", () => {
  const installed = /node_modules is the folder that an install fills, and the tools take their packages from the nearest one/;
  assert.match(oddPath("ui/src/node_modules/vue/index.js"), installed);
  assert.match(oddPath("node_modules"), installed);
  assert.match(oddPath("ui/Node_Modules/vue/package.json"), installed, "whatever the case of its letters");
  for (const p of ["ui/src/modules/node.ts", "ui/src/node_modules_of_mine/x.ts", "ui/src/my_node_modules/x.ts", "ui/src/node-modules/x.ts"]) assert.equal(oddPath(p), null, p);
  // It is no new ground, at any depth.
  const taken = (pattern) => claim(map, parseMap(mapWith("B04", pattern)), "B04");
  for (const p of ["crates/store/src/node_modules/**", "crates/store/src/views/node_modules/**", "crates/store/src/node_modules/vue/index.rs", "crates/store/src/Node_Modules/**"]) assert.match(taken(p).problems.join("\n"), installed, p);
  // And no block adds or changes a file under it, in a folder of its own either: a block around
  // the folder of another would set the packages for that folder. Whoever owns the path removes it.
  const v = judge(map, "B03", change("A crates/core/src/node_modules/vue/index.js", "M crates/core/node_modules/vue/package.json", "D crates/core/src/node_modules/old.js", "A crates/core/src/ids.rs"));
  assert.equal(v.ok, false);
  assert.deepEqual(v.nobody.map((n) => n.path), ["crates/core/src/node_modules/vue/index.js", "crates/core/node_modules/vue/package.json"]);
  for (const n of v.nobody) assert.match(n.why, installed);
  assert.deepEqual(v.own, [{ path: "crates/core/src/node_modules/old.js" }, { path: "crates/core/src/ids.rs" }]);
  // The lint refuses one in the tree, and a pattern that names one.
  assert.match(lint(map, world({ files: { ...FILES, "crates/core/node_modules/vue/index.js": "" } })).join("\n"), /^crates\/core\/node_modules\/vue\/index\.js: node_modules is the folder that an install fills/m);
  assert.match(lint(parseMap(mapWith("B03", "crates/core/src/node_modules/**")), world()).join("\n"), /^crates\/core\/src\/node_modules\/\*\*: node_modules is the folder that an install fills/m);
});

test("the ticket of a block shows its paths, who else holds them and what lies inside them", () => {
  assert.deepEqual(ownsOf(map, "B05"), [
    { pattern: "ci.yml", note: "lanes", text: "ci.yml (lanes)", with: ["B02"], inside: [] },
    { pattern: "crates/store/src/sqlite/**", note: null, text: "crates/store/src/sqlite/**", with: [], inside: [] },
    { pattern: "docs/one.md", note: null, text: "docs/one.md", with: [], inside: [] },
  ]);
  // A folder of another block and the shared files of the crate lie inside the crate of B03.
  assert.deepEqual(ownsOf(map, "B03"), [
    {
      pattern: "crates/core/**",
      note: null,
      text: "crates/core/**",
      with: [],
      inside: [
        { pattern: "crates/core/Cargo.toml", blocks: [] },
        { pattern: "crates/core/src/lib.rs", blocks: [] },
        { pattern: "crates/core/src/clock/**", blocks: ["B04"] },
      ],
    },
  ]);
  assert.deepEqual(ownsOf(map, "B06"), []);
});

test("a map that fits the plan and the tree has no problems", () => {
  assert.deepEqual(lint(map, world()), []);
});

test("the map is checked against the plan", () => {
  const says = (w, re) => assert.ok(lint(map, w).some((p) => re.test(p)), `${re} not in:\n${lint(map, w).join("\n")}`);
  const beside = { ...BEFORE, B05: ["B04"] };
  says(world({ before: beside }), /ci\.yml belongs to B02 and B05, and the plan puts neither of them first: they are built side by side, and neither joins the other/);
  // A block that joins another cannot finish before the other is merged. That is an order as well.
  assert.deepEqual(lint(map, { ...world({ before: beside }), joins: (id) => (id === "B05" ? ["B02"] : []) }), []);
  assert.deepEqual(lint(map, { ...world({ before: beside }), joins: (id) => (id === "B02" ? ["B05"] : []) }), []);
  // So is a join further back: B05 starts after B04, and B04 joins B02.
  assert.deepEqual(lint(map, { ...world({ before: beside }), joins: (id) => (id === "B04" ? ["B02"] : []) }), []);
  assert.equal(lint(map, { ...world({ before: beside }), joins: (id) => (id === "B05" ? ["B03"] : []) }).length, 1, "a join with another block orders nothing here");
  const five = Object.fromEntries(Object.entries(BEFORE).filter(([id]) => id !== "B05"));
  says(world({ before: five }), /B05 is not a block of the plan/);
  says(world({ before: { ...BEFORE, B07: ["B06"] } }), /B07 owns no path/);
  says(world({ before: { B02: [], B03: [], B04: ["B03"], B05: ["B02", "B04"], B06: [] } }), /scaffold names B01, which is not a block of the plan/);
  // An earlier block that is reached only through others still counts as before.
  assert.deepEqual(lint(map, world({ before: { ...BEFORE, B05: ["B04"], B04: ["B03", "B02"] } })), []);
});

test("the map is checked against the tree", () => {
  const says = (files, re) => assert.ok(lint(map, world({ files })).some((p) => re.test(p)), `${re} not in:\n${lint(map, world({ files })).join("\n")}`);
  const without = (name) => Object.fromEntries(Object.entries(FILES).filter(([f]) => f !== name));
  says({ ...FILES, "crates/store/benches/a.rs": "" }, /crates\/store\/benches\/a\.rs belongs to nobody/);
  says(without("crates/store/src/sqlite/mod.rs"), /crates\/store\/src\/sqlite\/mod\.rs is missing/);
  says({ ...FILES, "crates/store/src/lib.rs": "pub mod contract;\n// mod sqlite;\n" }, /crates\/store\/src\/lib\.rs does not name the module sqlite/);
  says(without("crates/core/Cargo.toml"), /there is no crate core/);
  says(without("Cargo.lock"), /Cargo\.lock is shared, and there is no such file/);
  says({ ...FILES, "crates/store/src/SQLite/extra.rs": "" }, /crates\/store\/src\/sqlite and crates\/store\/src\/SQLite differ only in the case of their letters/);
  // A name that Windows cannot hold would leave the repository impossible to check out there.
  says({ ...FILES, "crates/store/src/sqlite/aux.rs": "" }, /crates\/store\/src\/sqlite\/aux\.rs: Windows cannot hold a file or a folder named "aux\.rs"/);
  says({ ...FILES, "crates/store/src/sqlite/NUL": "" }, /Windows cannot hold a file or a folder named "NUL"/);
  says({ ...FILES, "docs/what?.md": "" }, /Windows cannot hold a file or a folder named "what\?\.md"/);
  says({ ...FILES, "docs/notes./a.md": "" }, /Windows cannot hold a file or a folder named "notes\."/);
  assert.match(lint(parseMap(mapWith("B05", "crates/store/src/sqlite/con/**")), world()).join("\n"), /crates\/store\/src\/sqlite\/con\/\*\*: Windows cannot hold a file or a folder named "con"/);
  // A letter outside ASCII is not one letter on the three systems: a long s is an s to a disk that
  // folds letters, and a letter of its own to one that does not.
  says({ ...FILES, "crates/store/src/ſqlite/a.rs": "" }, /crates\/store\/src\/ſqlite\/a\.rs: a path is written in plain ASCII/);
  says({ ...FILES, "docs/café.md": "" }, /a path is written in plain ASCII/);
  says({ ...FILES, "docs/NOTES~1.MD": "" }, /docs\/NOTES~1\.MD: Windows may take "NOTES~1\.MD" for the short name of another file or folder/);
  assert.match(lint(parseMap(mapWith("B05", "crates/store/src/SQLITE~1/**")), world()).join("\n"), /crates\/store\/src\/SQLITE~1\/\*\*: Windows may take "SQLITE~1" for the short name/);
});

test("a path that the three systems do not hold alike belongs to nobody", () => {
  assert.equal(oddPath("crates/store/src/sqlite/a b.rs"), null);
  assert.match(oddPath("crates/store/src/ſqlite/a.rs"), /plain ASCII/);
  assert.match(oddPath("crates/store/src/sqlite/aux.rs"), /Windows cannot hold a file or a folder named "aux\.rs"/);
  assert.match(oddPath("crates/store/src/sqlite./a.rs"), /named "sqlite\."/);
  // On a disk that keeps short names, Windows opens the folder projections under this name too.
  assert.match(oddPath("crates/store/src/PROJEC~1/a.rs"), /Windows may take "PROJEC~1" for the short name of another file or folder/);
  assert.match(oddPath("plan/OWNERS~1.TOM"), /short name/);
  assert.equal(oddPath("crates/store/src/a~b.rs"), null);
  assert.equal(oddPath("crates/store/src/notes~1.tar.gz"), null, "a short name has one ending at most");
  // B01 owns a folder, and B02 the folder `sub` in it. A long s is no s to the map, so by its
  // patterns the first path below would be B01's. On a disk that folds letters it lies in the folder
  // of B02, and so does the second on Windows, which drops a dot at the end of a name.
  const m = parseMap('scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["docs/**"]\n[blocks]\nB01 = ["a/**"]\nB02 = ["a/sub/**"]\n');
  assert.deepEqual(ownerOf(m, "a/ſub/x.rs").blocks, ["B01"]);
  for (const path of ["a/ſub/x.rs", "a/sub./x.rs", "a/sub /x.rs", "a/sub:x.rs", "a/SUB~1/x.rs"]) {
    const v = judge(m, "B01", change(`A ${path}`), m);
    assert.equal(v.ok, false, path);
    assert.equal(v.nobody[0].path, path);
    assert.ok(v.nobody[0].why, path);
    assert.equal(v.own.length, 0, path);
  }
  // Whoever owns such a path may remove it, and nobody else.
  assert.equal(judge(m, "B01", change("D a/aux.rs"), m).ok, true);
  assert.equal(judge(m, "B02", change("D a/aux.rs"), m).ok, false);
});

test("a file that names the module of another block has to be shared", () => {
  // Without that, the block of the module has no file in which it can plug the module in.
  const closed = parseMap(MAP.replace('"crates/core/src/lib.rs", ', ""));
  assert.deepEqual(ownerOf(closed, "crates/core/src/lib.rs").blocks, ["B03"]);
  assert.deepEqual(lint(closed, world()), ["crates/core/src/lib.rs belongs to B03 and names the module clock of B04. A file that names the module of another block has to be shared"]);
  // A block may name its own modules in a file of its own.
  const own = parseMap(MAP.replace('"crates/core/src/lib.rs", ', "").replace('B04 = ["crates/core/src/clock/**", ', 'B04 = [').replace('B03 = ["crates/core/**"]', 'B03 = ["crates/core/**", "crates/core/src/clock/**"]'));
  assert.deepEqual(lint(own, world({ before: { ...BEFORE } })), []);
});

test("a module may be a file beside its folder, where the two have one owner", () => {
  const text = (blocks) => `scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml", "crates/s/src/lib.rs"]\n[blocks]\n${blocks}\n`;
  const files = { "Cargo.toml": ROOT, "crates/s/Cargo.toml": manifest("s"), "crates/s/src/lib.rs": "pub mod views;\n", "crates/s/src/views.rs": "mod tree;\n", "crates/s/src/views/tree.rs": "" };
  const w = (f) => ({ blocks: [{ id: "B01" }, { id: "B02" }], before: (id) => (id === "B02" ? ["B01"] : []), files: Object.keys(f), read: (p) => (p in f ? f[p] : null) });
  const one = parseMap(text('B01 = ["Cargo.toml", "crates/s/src/views.rs", "crates/s/src/views/**"]\nB02 = ["b/**"]'));
  assert.deepEqual(lint(one, w(files)), []);
  // It has to be named above, as the other form has.
  assert.match(lint(one, w({ ...files, "crates/s/src/lib.rs": "" })).join("\n"), /crates\/s\/src\/lib\.rs does not name the module views/);
  // Without either of the two there is no module.
  const { "crates/s/src/views.rs": _, ...none } = files;
  assert.match(lint(one, w(none)).join("\n"), /crates\/s\/src\/views\/mod\.rs is missing/);
  // Two blocks would be in one module.
  const two = parseMap(text('B01 = ["Cargo.toml", "crates/s/src/views/**"]\nB02 = ["crates/s/src/views.rs"]'));
  assert.match(lint(two, w(files)).join("\n"), /crates\/s\/src\/views\.rs is one module with the folder beside it, which belongs to B01\. The two have one owner/);
  // A folder within it is named in the file, and not in a mod.rs that is not there.
  const deep = parseMap(text('B01 = ["Cargo.toml", "crates/s/src/views.rs", "crates/s/src/views/**", "crates/s/src/views/tree/**"]\nB02 = ["b/**"]'));
  assert.deepEqual(lint(deep, w(files)), []);
  assert.match(lint(deep, w({ ...files, "crates/s/src/views.rs": "" })).join("\n"), /crates\/s\/src\/views\.rs does not name the module tree/);
});

test("a module deep in a crate has to be named at every level above it", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml", "crates/s/src/lib.rs", "crates/s/src/views/mod.rs"]\n[blocks]\nB01 = ["Cargo.toml", "crates/s/src/views/tree/**"]\n`);
  const files = { "Cargo.toml": ROOT, "crates/s/Cargo.toml": manifest("s"), "crates/s/src/lib.rs": "pub mod views;\n", "crates/s/src/views/mod.rs": "pub mod tree;\n", "crates/s/src/views/tree/mod.rs": "" };
  const w = (f) => ({ blocks: [{ id: "B01" }], before: () => [], files: Object.keys(f), read: (p) => (p in f ? f[p] : null) });
  assert.deepEqual(lint(m, w(files)), []);
  assert.match(lint(m, w({ ...files, "crates/s/src/lib.rs": "" })).join("\n"), /crates\/s\/src\/lib\.rs does not name the module views/);
  assert.match(lint(m, w({ ...files, "crates/s/src/views/mod.rs": "" })).join("\n"), /crates\/s\/src\/views\/mod\.rs does not name the module tree/);
});

test("a dependency line names a crate from outside through the workspace, and a crate of Hive by its path", () => {
  const read = (text) => readDependencies(text, new Set(["hive-core", "hive-store", "hive-testkit"]));
  const good = read(
    manifest(
      "hive-store",
      `[dependencies]
# a comment
hive-core = { path = "../hive-core" }
rusqlite.workspace = true
serde = { workspace = true, features = ["derive"] }
tokio = { workspace = true, optional = true } # only with the daemon

[target.'cfg(windows)'.dependencies]
windows-sys.workspace = true

[dev-dependencies]
hive-testkit = { path = "../hive-testkit" }

[build-dependencies]
cc.workspace = true
hive-core = { path = "../hive-core" }

[features]
default = []
`,
    ),
  );
  assert.deepEqual(good, { problems: [], missing: [], links: ["hive-core"], build: ["hive-core"], bins: 0, featured: [], defaults: [] });
  const refused = (line, why) => assert.equal(read(`[dependencies]\n${line}\n`).problems.length, 1, why || line);
  refused('serde = "1"', "a version in the manifest of a crate");
  refused('serde = { version = "1", features = ["derive"] }');
  refused('thing = { git = "https://example.invalid/thing" }', "a crate from somewhere else than the registry");
  refused('hive-core = { path = "../../elsewhere/hive-core" }', "a path that leaves the folder of the crates");
  refused('other = { path = "../other" }', "a crate that Hive does not have");
  refused('core = { path = "../hive-core" }', "another name for a crate of Hive");
  refused('hive-core = { path = "../hive-core", package = "other" }', "another crate under the name of a crate of Hive");
  refused('serde = { workspace = true, version = "2" }', "a version beside the word workspace");
  refused('evil = { version = "1", features = ["workspace = true"] }', "the word workspace in a string");
  refused('evil = { "version" = "1", features = ["workspace = true"] }', "a key in quotes");
  refused('"serde" = "1"');
  refused("serde . workspace = true", "a spelling the reader does not know is refused, not passed");
  assert.match(read('[dependencies]\nserde = "1"\n').problems[0], /"serde = \\"1\\"" is not a dependency line\. A crate from outside is named as name\.workspace = true/);
  // A dependency as a table of its own would hide its lines from this reader.
  assert.deepEqual(read('[dependencies.serde]\nversion = "1"\n').problems, ["[dependencies.serde]: a dependency is written on one line, not as a table of its own"]);
  assert.deepEqual(read("[target.'cfg(unix)'.dependencies.serde]\nversion = \"1\"\n").problems.length, 1);
  // So would a table or a key that the reader does not know. It refuses them.
  const unread = (text, re) => {
    const found = read(text).problems;
    assert.equal(found.length, 1, text);
    assert.match(found[0], re, text);
  };
  unread('dependencies.serde = "1"\n\n[package]\nname = "x"\n', /"dependencies\.serde = \\"1\\"" stands before the first table/);
  unread('dependencies = { serde = "1" }\n[package]\n', /stands before the first table/);
  unread('[package]\nname = "x"\n\n["dependencies"]\nserde = "1"\n', /\["dependencies"\] is a table that this check does not know/);
  unread("[target.'cfg(unix)']\ndependencies.serde = \"1\"\n", /\[target\.'cfg\(unix\)'\] is a table that this check does not know/);
  unread('[target.\'cfg(feature = "a]b")\'.dependencies]\nserde = "1"\n', /is a table that this check does not know/);
  unread('[dev_dependencies]\nserde = "1"\n', /\[dev_dependencies\] is a table that this check does not know/);
  unread('[patch.crates-io]\nserde = { path = "/elsewhere" }\n', /\[patch\.crates-io\] is a table that this check does not know/);
  unread('[[dependencies]]\nserde = "1"\n', /\[\[dependencies\]\] is a table that this check does not know/);
  assert.deepEqual(read('# a comment first\n[package]\nname = "x"\ndescription = "One line." # as it is\n\n[package.metadata.docs.rs]\nall-features = true\n\n[[bin]]\nname = "fake"\npath = "src/bin/fake.rs"\n\n[features]\ndefault = ["a"]\n').problems, []);
  // What a crate is built from, and not what its tests are built from, is what the binary links.
  assert.deepEqual(read('[dependencies]\nhive-testkit = { path = "../hive-testkit" }\n').links, ["hive-testkit"]);
  assert.deepEqual(read('[target."cfg(unix)".dependencies]\nhive-core = { path = "../hive-core" }\n').links, ["hive-core"]);
  assert.deepEqual(read('[dev-dependencies]\nhive-testkit = { path = "../hive-testkit" }\n').links, []);
  assert.deepEqual(read("[target.'cfg(unix)'.build-dependencies]\nhive-testkit = { path = \"../hive-testkit\" }\n").build, ["hive-testkit"]);
  // A crate of Hive that came in through the workspace would be a link that nothing follows.
  unread("[dependencies]\nhive-testkit.workspace = true\n", /hive-testkit is a crate of Hive, and it is named by its path: hive-testkit = \{ path = "\.\.\/hive-testkit" \}/);
  unread("[dev-dependencies]\nhive-core = { workspace = true }\n", /hive-core is a crate of Hive/);
  // What a tool reads and what the code switches on is the crate's own.
  assert.deepEqual(read('[features]\npath = []\nbuild = ["path"]\n\n[package.metadata.x]\npath = "../anything"\n').problems, []);
  // The tables that say what Cargo builds and tests are refused: a line there could bring in the
  // code of another crate, or switch a test of another block off.
  unread('[lib]\npath = "../hive-testkit/src/lib.rs"\n', /\[lib\] is a table that this check does not know/);
  unread("[lib]\ntest = false\n", /\[lib\] is a table that this check does not know/);
  unread('[[test]]\nname = "theirs"\npath = "tests/theirs.rs"\ntest = false\n', /\[\[test\]\] is a table that this check does not know/);
  unread('[[example]]\nname = "more"\n', /\[\[example\]\] is a table that this check does not know/);
  unread('[[bench]]\nname = "b"\nharness = false\n', /\[\[bench\]\] is a table that this check does not know/);
  // [package] and [lints] are the same in every crate.
  unread('[package]\nbuild = "../hive-core/build.rs"\n', /in \[package\]: the lines of \[package\] are the name, the description, and what comes from the workspace/);
  unread("[package]\nautotests = false\n", /in \[package\]: the lines of \[package\] are/);
  unread('[package]\nedition = "2015"\n', /in \[package\]: the lines of \[package\] are/);
  unread("[package]\nversion.workspace = false\n", /in \[package\]/);
  unread('[lints]\nworkspace = true\nrust.unsafe_code = "allow"\n', /"rust\.unsafe_code = \\"allow\\"" in \[lints\]: the lint settings of a crate are those of the workspace/);
  unread('[lints.rust]\nunsafe_code = "allow"\n', /\[lints\.rust\] is a table that this check does not know/);
  // What comes from the workspace is a fixed list, so that the lines are the same in every crate.
  unread("[package]\nreadme.workspace = true\n", /in \[package\]: the lines of \[package\] are .*: version, edition, rust-version, license, repository, publish\. They are the same in every crate/);
  unread("[package]\nlints.workspace = true\n", /in \[package\]/);
  const named = (text) => readDependencies(text, new Set(["hive-store"]), "hive-store").problems;
  assert.deepEqual(named('[package]\nname = "hive-store"\n'), []);
  assert.match(named('[package]\nname = "hive-core"\n')[0], /in \[package\]: a crate is named after its folder, hive-store/);
  // Every one of those lines is there. A crate without its [lints] table would be free of the lint
  // settings of the workspace, and nothing else in the manifest would say so.
  const lacks = (text) => read(text).missing;
  assert.deepEqual(lacks(manifest("hive-store")), []);
  assert.deepEqual(lacks(manifest("hive-store").replace("[lints]\nworkspace = true\n", "")), ["there is no [lints] table with workspace = true. Every crate takes the lint settings of the workspace"]);
  assert.deepEqual(lacks(manifest("hive-store").replace("[lints]\nworkspace = true\n", "[lints]\n# workspace = true\n")), ["there is no [lints] table with workspace = true. Every crate takes the lint settings of the workspace"]);
  assert.deepEqual(lacks(manifest("hive-store").replace("edition.workspace = true\n", "")), ["[package] has no edition.workspace = true. The lines of [package] are the same in every crate"]);
  assert.deepEqual(lacks(manifest("hive-store").replace('description = "A crate."\n', "")), ["[package] has no description. The lines of [package] are the same in every crate"]);
  assert.equal(lacks("").length, 9, "an empty manifest lacks every one of them");
  // A line that is refused is not there either.
  assert.equal(lacks(manifest("hive-store").replace("publish.workspace = true", "publish.workspace = false")).length, 1);
  // A program of the test kit has a name and a path inside the crate.
  unread('[[bin]]\nname = "more"\npath = "/elsewhere/main.rs"\n', /in \[\[bin\]\]: the path of a program names a file inside the crate/);
  unread('[[bin]]\nname = "more"\npath = "src/../../x.rs"\n', /the path of a program names a file inside the crate/);
  unread('[[bin]]\nname = "more"\npath = "C:/elsewhere/main.rs"\n', /the path of a program names a file inside the crate/);
  unread('[[bin]]\nname = "more"\ntest = false\n', /a program of the test kit has a name and a path, and nothing else/);
  // A name is written plainly. In quotes, or with an escape, it would not be the name this check reads.
  const plainly = /a line is `name = value`, with the name written plainly and the value on the same line/;
  unread('[[bin]]\nname = "more"\n"pa\\u0074h" = "../hive-testkit/src/lib.rs"\n', plainly);
  unread("[[bin]]\n'path' = '../x.rs'\n", plainly);
  unread('[package]\n"buil\\u0064" = "../hive-testkit/build.rs"\n', plainly);
  unread("[features]\ndefault . x = []\n", plainly);
  // A value ends on its line. A string over several lines could hold the name of a table, and the
  // lines after it would then be read as a part of a table they are not in.
  const hidden = read('[package]\nname = "x"\ndescription = """x\n[package.metadata.x]\ny = """\nbuild = "../hive-testkit/build.rs"\n').problems;
  assert.equal(hidden.filter((p) => /a value ends on the line it starts on/.test(p)).length, 2, hidden.join("\n"));
  assert.equal(read("[features]\ndefault = [\n  \"a\",\n]\n").problems.length, 2, "a list over several lines: its other lines are no entries");
  assert.equal(read("[package]\ndescription = '''x'''\n").problems.length, 1);
  // The programs a manifest names are counted. The lint says where one may be.
  assert.equal(read('[package]\nname = "x"\n\n[[bin]]\nname = "a"\n\n[[bin]]\nname = "b"\n').bins, 2);
});

test("the manifests of the crates are checked with the map, and the test kit stays out of the binary", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml"]\nwithin = "crates/*"\n[blocks]\nB01 = ["Cargo.toml", "crates/hive/**", "crates/hive-api/**", "crates/hive-testkit/**"]\n`);
  const kit = 'hive-testkit = { path = "../hive-testkit" }\n';
  const w = (api, binary = "", joined = true) => {
    const f = {
      "Cargo.toml": ROOT,
      "crates/hive/Cargo.toml": manifest("hive", `[dependencies]\n${joined ? 'hive-api = { path = "../hive-api" }\n' : ""}${binary}\n[dev-dependencies]\n${kit}`),
      "crates/hive-api/Cargo.toml": manifest("hive-api", api),
      "crates/hive-testkit/Cargo.toml": manifest("hive-testkit", '[dependencies]\nhive-api = { path = "../hive-api" }\n'),
    };
    return { blocks: [{ id: "B01" }], before: () => [], files: Object.keys(f), read: (p) => (p in f ? f[p] : null) };
  };
  const outside = (crate) => `crates/${crate}/Cargo.toml names hive-testkit outside [dev-dependencies]. The test kit is for tests, and no crate is built from it, so that it is never linked into the binary`;
  assert.deepEqual(lint(m, w(`[dev-dependencies]\n${kit}`)), [], "a crate may be tested with the kit");
  assert.deepEqual(lint(m, w(`[dependencies]\n${kit}`)), [outside("hive-api")]);
  assert.deepEqual(lint(m, w("", kit)), [outside("hive")]);
  assert.deepEqual(lint(m, w(`[build-dependencies]\n${kit}`)), [outside("hive-api")]);
  assert.deepEqual(lint(m, w(`[target.'cfg(unix)'.dependencies]\n${kit}`)), [outside("hive-api")]);
  // It holds for a crate that the binary is not built from today as well. Otherwise one change could
  // name the kit there, and a later change of another block could join that crate to the binary.
  assert.deepEqual(lint(m, w(`[dependencies]\n${kit}`, "", false)), [outside("hive-api")]);
  assert.deepEqual(lint(m, w('[dependencies]\nserde = "1"\n')), ['crates/hive-api/Cargo.toml: "serde = \\"1\\"" is not a dependency line. A crate from outside is named as name.workspace = true, and a crate of Hive as name = { path = "../name" }']);
  // The lines that every crate has are missed where one is gone.
  const bare = w("");
  bare.read = (p) => (p === "crates/hive-api/Cargo.toml" ? manifest("hive-api").replace("[lints]\nworkspace = true\n", "") : w("").read(p));
  assert.deepEqual(lint(m, bare), ["crates/hive-api/Cargo.toml: there is no [lints] table with workspace = true. Every crate takes the lint settings of the workspace"]);
});

test("a feature of a crate of Hive is for tests: named under [dev-dependencies] alone, and never on by default", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml"]\nwithin = "crates/*"\n[blocks]\nB01 = ["Cargo.toml", "crates/**"]\n`);
  const core = manifest("hive-core", '[features]\n# for the tests of other crates\ntesting = []\n');
  const w = (store, more = {}) => {
    const f = { "Cargo.toml": ROOT, "crates/hive-core/Cargo.toml": core, "crates/hive-store/Cargo.toml": manifest("hive-store", store), "crates/hive-testkit/Cargo.toml": manifest("hive-testkit"), ...more };
    return { blocks: [{ id: "B01" }], before: () => [], files: Object.keys(f), read: (p) => (p in f ? f[p] : null) };
  };
  const featured = (crate, table, line) => `crates/${crate}/Cargo.toml names hive-core with a feature outside [dev-dependencies], in [${table}]: ${JSON.stringify(line)}. A feature of a crate of Hive is for tests, and a crate names one under [dev-dependencies] alone, so that the binary is built without it. Name the feature on the line of hive-core under [dev-dependencies]`;
  const byDefault = (crate, line) => `crates/${crate}/Cargo.toml turns a feature on by default, in [features]: ${JSON.stringify(line)}. A feature of a crate of Hive is for tests, and it is on only where a manifest names it for its tests or a command names it. Write default = [], or no default`;
  const inline = 'hive-core = { path = "../hive-core", features = ["testing"] }';

  // What the blocks build: a crate is built from hive-core, and tested with its feature.
  const good = `[features]\nsuite = ["hive-core/testing"]\n\n[dependencies]\nhive-core = { path = "../hive-core", default-features = false }\nserde = { workspace = true, features = ["derive"] }\n\n[dev-dependencies]\n${inline}\n`;
  assert.deepEqual(lint(m, w(good)), []);
  assert.deepEqual(lint(m, w(`[target.'cfg(unix)'.dev-dependencies]\n${inline}\n`)), []);

  // Rule 1, one line: under [dependencies] and [build-dependencies], also those of a target.
  assert.deepEqual(lint(m, w(`[dependencies]\n${inline}\n`)), [featured("hive-store", "dependencies", inline)]);
  assert.deepEqual(lint(m, w(`[build-dependencies]\n${inline}\n`)), [featured("hive-store", "build-dependencies", inline)]);
  assert.deepEqual(lint(m, w(`[target.'cfg(windows)'.dependencies]\n${inline}\n`)), [featured("hive-store", "target.'cfg(windows)'.dependencies", inline)]);
  assert.deepEqual(lint(m, w(`[target."cfg(unix)".build-dependencies]\n${inline}\n`)), [featured("hive-store", 'target."cfg(unix)".build-dependencies', inline)]);
  // An empty list is a feature line all the same, and the rule does not weigh what it turns on.
  const empty = 'hive-core = { path = "../hive-core", features = [] } # none yet';
  assert.deepEqual(lint(m, w(`[dependencies]\n${empty}\n`)), [featured("hive-store", "dependencies", empty)]);

  // The forms that the reader refuses anyway are refused with this rule as well, so that the
  // problem says what the line would do.
  const both = (store, rule, other) => {
    const found = lint(m, w(store));
    assert.ok(found.includes(rule), found.join("\n"));
    assert.ok(found.some((p) => other.test(p)), found.join("\n"));
  };
  // a table of its own
  both(`[dependencies.hive-core]\npath = "../hive-core"\nfeatures = ["testing"]\n`, featured("hive-store", "dependencies.hive-core", 'features = ["testing"]'), /a dependency is written on one line, not as a table of its own/);
  both(`[target.'cfg(unix)'.build-dependencies."hive-core"]\n"features" = ["testing"]\npath = "../hive-core"\n`, featured("hive-store", `target.'cfg(unix)'.build-dependencies."hive-core"`, '"features" = ["testing"]'), /not as a table of its own/);
  // dotted keys
  both(`[dependencies]\nhive-core.path = "../hive-core"\nhive-core.features = ["testing"]\n`, featured("hive-store", "dependencies", 'hive-core.features = ["testing"]'), /is not a dependency line/);
  both(`[dependencies]\n"hive-core" . 'features' = ["testing"]\n`, featured("hive-store", "dependencies", `"hive-core" . 'features' = ["testing"]`), /is not a dependency line/);
  // a key in quotes, another name for the crate, the crate through the workspace
  const quoted = `hive-core = { path = "../hive-core", 'features' = ["testing"] }`;
  both(`[dependencies]\n${quoted}\n`, featured("hive-store", "dependencies", quoted), /is not a dependency line/);
  const renamed = 'clock = { path = "../hive-core", package = "hive-core", features = ["testing"] }';
  both(`[dependencies]\n${renamed}\n`, featured("hive-store", "dependencies", renamed), /is not a dependency line/);
  both(`[dependencies.clock]\npackage = "hive-core"\nfeatures = ["testing"]\n`, featured("hive-store", "dependencies.clock", 'features = ["testing"]'), /not as a table of its own/);
  const through = 'hive-core = { workspace = true, features = ["testing"] }';
  both(`[dependencies]\n${through}\n`, featured("hive-store", "dependencies", through), /hive-core is a crate of Hive, and it is named by its path/);
  // Under [dev-dependencies], a table of its own is refused for its form alone.
  assert.equal(lint(m, w('[dev-dependencies.hive-core]\npath = "../hive-core"\nfeatures = ["testing"]\n')).length, 1);
  // A crate from outside may be named with a feature anywhere.
  assert.deepEqual(lint(m, w('[dependencies]\nuuid = { workspace = true, features = ["v4"] }\n')), []);

  // The test kit is for tests alone, and nothing but a test is built from it.
  const kit = (more) => w(good, { "crates/hive-testkit/Cargo.toml": manifest("hive-testkit", more) });
  assert.deepEqual(lint(m, kit(`[dependencies]\n${inline}\n`)), []);
  assert.deepEqual(lint(m, kit(`[dependencies.hive-core]\npath = "../hive-core"\nfeatures = ["testing"]\n`)), ["crates/hive-testkit/Cargo.toml: [dependencies.hive-core]: a dependency is written on one line, not as a table of its own"]);

  // Rule 2: [features] holds default = [] or no default, in every crate, the test kit's included.
  for (const line of ["default = []", "default = [ ] # nothing by default"]) assert.deepEqual(lint(m, w(`[features]\n${line}\nsuite = []\n`)), [], line);
  assert.deepEqual(lint(m, w('[features]\ndefault = ["suite"]\nsuite = []\n')), [byDefault("hive-store", 'default = ["suite"]')]);
  assert.deepEqual(lint(m, w('[features]\ndefault = ["hive-core/testing"]\n')), [byDefault("hive-store", 'default = ["hive-core/testing"]')]);
  assert.deepEqual(lint(m, w('[features]\ndefault = ["dep:serde"]\n')), [byDefault("hive-store", 'default = ["dep:serde"]')]);
  assert.deepEqual(lint(m, w("", { "crates/hive-core/Cargo.toml": core.replace("testing = []", 'testing = []\ndefault = ["testing"]') })), [byDefault("hive-core", 'default = ["testing"]')]);
  assert.deepEqual(lint(m, kit('[features]\ndefault = ["fake"]\nfake = []\n')), [byDefault("hive-testkit", 'default = ["fake"]')]);
  // A list over several lines, and a key in quotes, are refused for their form and by this rule.
  both('[features]\ndefault = [\n  "suite",\n]\nsuite = []\n', byDefault("hive-store", "default = ["), /a line is `name = value`/);
  both("[features]\n'default' = [\"suite\"]\nsuite = []\n", byDefault("hive-store", "'default' = [\"suite\"]"), /a line is `name = value`/);
  // `default` elsewhere is no feature: a key of [package.metadata] is the tool's own.
  assert.deepEqual(lint(m, w('[package.metadata.x]\ndefault = ["anything"]\n')), []);
});

test("the Cargo workspace names a resolver that keeps the features of [dev-dependencies] out of a build", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml"]\n[blocks]\nB01 = ["Cargo.toml", "crates/**"]\n`);
  const w = (root) => {
    const f = { ...(root === null ? {} : { "Cargo.toml": root }), "crates/hive-core/Cargo.toml": manifest("hive-core") };
    return { blocks: [{ id: "B01" }], before: () => [], files: Object.keys(f), read: (p) => (p in f ? f[p] : null) };
  };
  const why = 'Resolver "1" turns on, in every build of a crate, the features that the crate names under [dev-dependencies], so that a feature for tests would be in the binary. "2" and "3" keep them to the builds of its tests';
  const how = 'The check reads the resolver from one line, resolver = "3" in [workspace], and refuses what it cannot read';
  const none = `Cargo.toml: [workspace] has no line resolver = "3", and a virtual workspace without one is resolved with resolver "1". ${why}. Write resolver = "3" in [workspace]`;
  const elsewhere = (line, table) => `Cargo.toml: ${JSON.stringify(line)}${table ? ` in ${table}` : ""}: a resolver counts in [workspace] alone, as a line resolver = "3". ${how}`;

  // The manifest of this repository passes, and so do the two resolvers that the check knows.
  assert.deepEqual(lint(m, w(fs.readFileSync(path.join(path.dirname(here), "Cargo.toml"), "utf8"))), []);
  for (const r of ['"2"', '"3"', '"3" # the resolver of edition 2024']) assert.deepEqual(lint(m, w(`# the workspace\n[workspace]\nmembers = [\n  "crates/hive-core", # one\n]\nresolver = ${r}\n\n[workspace.dependencies]\nserde = { version = "1", features = ["derive"] }\n`)), [], r);

  // No resolver, "1", and a resolver that the check does not know.
  assert.deepEqual(lint(m, w('[workspace]\nmembers = ["crates/*"]\n')), [none]);
  assert.deepEqual(lint(m, w("")), [none]);
  assert.deepEqual(lint(m, w('[workspace]\nresolver = "1"\n')), [`Cargo.toml: "resolver = \\"1\\"" in [workspace]: ${why}. Write resolver = "3"`]);
  assert.deepEqual(lint(m, w('[workspace]\nresolver = "4"\n')), [
    `Cargo.toml: "resolver = \\"4\\"" in [workspace]: the check does not know resolver "4", nor whether it keeps the features of [dev-dependencies] out of a build, and it refuses what it does not know. Write resolver = "3", or, once "4" is known to keep them out, add it to RESOLVERS in plan/owner.mjs`,
  ]);
  // Without the manifest of the Cargo workspace, nothing says how the crates are resolved.
  assert.deepEqual(lint(m, w(null)), [`there is no Cargo.toml, and the crates of Hive are built in the Cargo workspace that it makes, with the resolver that it names. ${why}. Write Cargo.toml with resolver = "3" in [workspace]`]);

  // A form that the check does not read is refused, and does not pass.
  const refused = (root, ...expected) => assert.deepEqual(lint(m, w(root)), expected, root);
  refused('[workspace]\n"resolver" = "3"\n', `Cargo.toml: "\\"resolver\\" = \\"3\\"": a line is \`name = value\`, with the name written plainly, without quotes. ${how}`, none);
  refused("[workspace]\n'resolver' = \"1\"\nresolver = \"3\"\n", `Cargo.toml: "'resolver' = \\"1\\"": a line is \`name = value\`, with the name written plainly, without quotes. ${how}`);
  refused("[workspace]\nresolver = '3'\n", `Cargo.toml: "resolver = '3'" in [workspace]: the resolver is one string in double quotes. ${how}`);
  refused("[workspace]\nresolver = 3\n", `Cargo.toml: "resolver = 3" in [workspace]: the resolver is one string in double quotes. ${how}`);
  refused('["workspace"]\nresolver = "3"\n', `Cargo.toml: "[\\"workspace\\"]": a table is named plainly, without quotes. ${how}`, none);
  refused('[workspace]\nresolver = "3"\nresolver = "1"\n', `Cargo.toml: "resolver = \\"1\\"" in [workspace]: the resolver is named twice. ${how}`);
  refused('[workspace]\ndescription = """\n[workspace]\nresolver = "3"\n"""\n', `Cargo.toml: "description = \\"\\"\\"": a string ends on the line it starts on. ${how}`, `Cargo.toml: "\\"\\"\\"": a string ends on the line it starts on. ${how}`);
  // The line under another table does not count: [package], a dotted key, an inline table, a list
  // of tables, and a table under [workspace].
  refused('[package]\nname = "x"\nresolver = "3"\n', elsewhere('resolver = "3"', "[package]"), none);
  refused('[workspace]\nmembers = []\n\n[package]\nresolver = "1"\n', elsewhere('resolver = "1"', "[package]"), none);
  refused('workspace.resolver = "3"\n', elsewhere('workspace.resolver = "3"', null), none);
  refused('[workspace]\nresolver = "3"\n\n[package]\nresolver = "1"\n', elsewhere('resolver = "1"', "[package]"));
  refused('workspace = { resolver = "3" }\n', elsewhere('workspace = { resolver = "3" }', null), none);
  refused('[[workspace]]\nresolver = "3"\n', elsewhere('resolver = "3"', "[[workspace]]"), none);
  refused('[workspace.metadata]\nresolver = "3"\n', elsewhere('resolver = "3"', "[workspace.metadata]"), none);
  // A list over several lines is read to its end, and a table in it is no table.
  refused('[workspace]\nmembers = [\n  "a",\n[workspace]\n]\n', none);
  refused('[workspace]\nresolver = "3"\nmembers = [\n  "a",\n', `Cargo.toml: a list does not end. ${how}`);
});

test("Hive is one program: the lint refuses a second one, and a manifest that it does not read", () => {
  const m = parseMap(`scaffold = "B01"\n[[shared]]\nrule = "r"\npaths = ["crates/*/Cargo.toml"]\nwithin = "crates/*"\n[blocks]\nB01 = ["Cargo.toml", "crates/**", "fuzz/**", "tools/**"]\n`);
  const w = (more) => {
    const f = {
      "Cargo.toml": ROOT,
      "crates/hive/Cargo.toml": manifest("hive"),
      "crates/hive/src/main.rs": "",
      "crates/hive-store/Cargo.toml": manifest("hive-store"),
      // The test kit holds programs for tests: a fake harness is one.
      "crates/hive-testkit/Cargo.toml": manifest("hive-testkit", '[[bin]]\nname = "fake-harness"\n'),
      "crates/hive-testkit/src/bin/fake.rs": "",
      "crates/hive-testkit/src/main.rs": "",
      ...more,
    };
    return { blocks: [{ id: "B01" }], before: () => [], files: Object.keys(f), read: (p) => (p in f ? f[p] : null) };
  };
  assert.deepEqual(lint(m, w({})), []);
  const one = (more, re) => {
    const found = lint(m, w(more));
    assert.equal(found.length, 1, found.join("\n"));
    assert.match(found[0], re);
  };
  one({ "crates/hive-store/src/main.rs": "" }, /^crates\/hive-store\/src\/main\.rs would be a second program\. Hive is one program, built from crates\/hive\/src\/main\.rs/);
  one({ "crates/hive-store/src/bin/tool.rs": "" }, /would be a second program/);
  one({ "crates/hive/src/bin/more/main.rs": "" }, /would be a second program/);
  one({ "crates/hive-store/Cargo.toml": manifest("hive-store", '[[bin]]\nname = "two"\n') }, /^crates\/hive-store\/Cargo\.toml has a \[\[bin\]\] table/);
  one({ "crates/hive/Cargo.toml": manifest("hive", '[[bin]]\nname = "two"\n') }, /^crates\/hive\/Cargo\.toml has a \[\[bin\]\] table/);
  one({ "fuzz/Cargo.toml": "" }, /^fuzz\/Cargo\.toml: a crate has a folder of its own under crates\//);
  one({ "tools/gen/Cargo.toml": "" }, /does not read a manifest anywhere else/);
  one({ "crates/hive-store/tests/data/Cargo.toml": "" }, /does not read a manifest anywhere else/);
});

test("the lines of git diff --name-status are read: a rename as a removal and an addition, a copy as an addition", () => {
  assert.deepEqual(readChanges('M\ta/b.rs\r\nA\tc d.rs\n\nR087\told.rs\tnew.rs\nC100\tfrom.rs\tto.rs\nA\t"src/n\\303\\244me \\"x\\".txt"\n'), [
    { status: "M", path: "a/b.rs" },
    { status: "A", path: "c d.rs" },
    { status: "D", path: "old.rs" },
    { status: "A", path: "new.rs" },
    { status: "A", path: "to.rs" },
    { status: "A", path: 'src/näme "x".txt' },
  ]);
  assert.throws(() => readChanges("a/b.rs"), /not a line of git diff --name-status/);
  assert.throws(() => readChanges("M\ta.rs\tb.rs"), /not a line of git diff --name-status/);
  assert.throws(() => readChanges("R100\ta.rs"), /not a line of git diff --name-status/);
  assert.throws(() => readChanges('A\t"open'), /a quoted path does not end/);
  assert.throws(() => readChanges('A\t"a\\qb"'), /unknown escape in a quoted path/);
});

// A throwaway git repository in the system's temporary folder, with one first commit on `main`.
// The name of its folder holds the sign that parts a list of paths on this system, and a space: the
// check hands git such a list, and has to quote a path like this one.
const scratchRepo = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `hive${path.delimiter}owners -`));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5 }));
  const git = (...argv) => execFileSync("git", ["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", "-c", "core.quotePath=true", ...argv], { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const write = (f, text) => {
    fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true });
    fs.writeFileSync(path.join(dir, f), text);
  };
  const commit = (message) => {
    git("add", "-A");
    git("commit", "--quiet", "--no-edit", "-m", message);
    return git("rev-parse", "HEAD").trim();
  };
  git("init", "--quiet", "-b", "main");
  write(".gitignore", "ignored/\n");
  const first = commit("first");
  return { dir, git, write, commit, first };
};
const key = (list) => list.map((c) => `${c.status} ${c.path}`).sort();

test("what a change touches is what merging it does to the branch: commits, the working tree and new files", (t) => {
  const { dir, git, write, commit, first } = scratchRepo(t);
  write("plan/owners.toml", MAP);
  write("kept.txt", "one\n");
  write("changed later.txt", "one\n");
  write("removed.txt", "one\n");
  write("staged.txt", "one\n");
  write("src/committed.txt", "one\n");
  commit("base");
  git("checkout", "--quiet", "-b", "b04-interfaces");
  write("plan/owners.toml", mapWith("B04", "crates/store/tests/contract.rs"));
  write("src/committed.txt", "two\n");
  write("src/new in a commit.txt", "one\n");
  write("src/dür.txt", "one\n");
  commit("work");
  // main moves on after the branch left it. That is no part of the change. Its map moves on as well:
  // another block adds new ground of its own, two lines away, so that git merges the two.
  git("checkout", "--quiet", "main");
  write("kept.txt", "two\n");
  write("plan/owners.toml", mapWith("B02", "tools/extra/**"));
  commit("main moves on");
  git("checkout", "--quiet", "b04-interfaces");
  write("changed later.txt", "two\n");
  fs.rmSync(path.join(dir, "removed.txt"));
  write("src/näme.txt", "one\n");
  write("ignored/build.txt", "one\n");
  write("staged.txt", "two\n");
  git("add", "staged.txt");
  // A file that git ignores is no part of the change, until it is staged all the same. From then on
  // a commit would hold it, so the working tree form holds it too, as the working tree has it.
  write("ignored/kept.txt", "one\n");
  git("add", "--force", "ignored/kept.txt");
  write("ignored/kept.txt", "two\n");

  // The repository as the check finds it: its objects, and what is staged and what is not.
  const state = () => [git("count-objects", "-v"), git("status", "--porcelain=v1"), git("stash", "list"), git("for-each-ref")].join("\n--\n");
  const found = state();

  const committed = ["A src/dür.txt", "A src/new in a commit.txt", "M plan/owners.toml", "M src/committed.txt"];
  assert.deepEqual(key(changed(dir, { base: "main" })), [...committed, "A ignored/kept.txt", "A src/näme.txt", "D removed.txt", "M changed later.txt", "M staged.txt"].sort());
  withMerge(dir, { base: "main" }, (m) => assert.equal(m.read("ignored/kept.txt"), "two\n"));
  assert.deepEqual(key(changed(dir, { base: "main", head: "HEAD" })), committed);
  assert.deepEqual(key(changed(dir)), key(changed(dir, { base: "main" })), "without a remote the change is compared with main");
  assert.throws(() => changed(dir, { base: "no-such-branch" }), /there is no no-such-branch to compare with/);
  assert.throws(() => changed(dir, { base: "main", head: "no-such-commit" }), /there is no commit no-such-commit/);
  assert.equal(baseOf(dir), "main", "without a remote the branch is main");
  assert.equal(baseOf(dir, "b04-interfaces"), "b04-interfaces");

  // The two maps of the check: the branch as it stands, and the merge of the change into it.
  assert.equal(mapAt(dir, first), null, "a commit from before there was a map");
  const tipOf = (text) => text.blocks.B02.map((p) => p.text).slice(-1);
  withMerge(dir, { base: "main", head: "HEAD" }, (m) => {
    assert.equal(m.branch, "main");
    assert.deepEqual(tipOf(m.tip), ["tools/extra/**"], "the map of the branch as it stands now");
    assert.deepEqual(m.tip.blocks.B04.map((p) => p.text), ["crates/core/src/clock/**", "crates/store/src/contract/**"]);
    assert.deepEqual(tipOf(m.head), ["tools/extra/**"], "the merge keeps what the branch took in since");
    assert.deepEqual(m.head.blocks.B04.map((p) => p.text), ["crates/core/src/clock/**", "crates/store/src/contract/**", "crates/store/tests/contract.rs"]);
    const v = judge(m.head, "B04", change("M plan/owners.toml", "A crates/store/tests/contract.rs", "A tools/extra/a.mjs"), m.tip);
    assert.deepEqual(v.claimed, ["crates/store/tests/contract.rs"]);
    assert.deepEqual(v.foreign.map((x) => `${x.path}: ${x.blocks.join("+")}`), ["tools/extra/a.mjs: B02"], "the map of the branch as it stands decides");
    // A file as the merge leaves it: the change's where the change wrote it, the branch's elsewhere.
    assert.equal(m.read("src/committed.txt"), "two\n");
    assert.equal(m.read("kept.txt"), "two\n");
    assert.equal(m.read("no/such/file.txt"), null);
  });
  // The working tree is read with what is not committed, and with the map as the files have it.
  write("plan/owners.toml", withPaths(mapWith("B04", "crates/store/tests/contract.rs"), "B04", "crates/store/tests/more.rs"));
  withMerge(dir, { base: "main" }, (m) => assert.deepEqual(m.head.blocks.B04.map((p) => p.text).slice(-2), ["crates/store/tests/contract.rs", "crates/store/tests/more.rs"]));
  git("checkout", "--quiet", "--", "plan/owners.toml");

  // The check leaves the repository as it found it: no object, no ref, and the index as it was.
  assert.equal(state(), found);

  // The same change as git prints it for a person, with a path outside ASCII in quotes.
  const printed = git("diff", "--name-status", "--no-renames", "main...HEAD");
  assert.match(printed, /"src\/d\\303\\274r\.txt"/);
  assert.deepEqual(key(readChanges(printed)), committed);
});

test("the working tree form starts from the index of the checkout it runs in: a worktree of its own, and an index in two files", (t) => {
  const { dir, git, write, commit } = scratchRepo(t);
  write("plan/owners.toml", MAP);
  write("kept.txt", "one\n");
  commit("base");
  // A worker has a worktree of its own, and that worktree has an index of its own. The worktree
  // lies in a folder that the first checkout ignores, so it is no new file there.
  const linked = path.join(dir, "ignored", "worker");
  git("worktree", "add", "--quiet", "-b", "b05-store", linked, "main");
  fs.writeFileSync(path.join(linked, "kept.txt"), "two\n");
  fs.mkdirSync(path.join(linked, "ignored"));
  fs.writeFileSync(path.join(linked, "ignored", "staged.txt"), "one\n");
  git("-C", linked, "add", "--force", "ignored/staged.txt");
  // What is staged in the first checkout is no part of the worker's change, and the other way round.
  write("only here.txt", "one\n");
  git("add", "only here.txt");
  assert.deepEqual(key(changed(linked, { base: "main" })), ["A ignored/staged.txt", "M kept.txt"]);
  assert.deepEqual(key(changed(dir, { base: "main" })), ["A only here.txt"]);
  assert.equal(git("-C", linked, "status", "--porcelain=v1"), "A  ignored/staged.txt\n M kept.txt\n");

  // Git may keep an index in two files. The check reads the two as one, and writes neither.
  git("update-index", "--split-index");
  const second = () => fs.readdirSync(path.join(dir, ".git")).filter((f) => f.startsWith("sharedindex.")).join(" ");
  const found = second();
  assert.match(found, /^sharedindex\.[0-9a-f]+$/);
  write("kept.txt", "three\n");
  assert.deepEqual(key(changed(dir, { base: "main" })), ["A only here.txt", "M kept.txt"]);
  assert.equal(second(), found);
  assert.equal(git("status", "--porcelain=v1"), ' M kept.txt\nA  "only here.txt"\n');
});

test("the working tree form runs no hook of the checkout", (t) => {
  const { dir, git, write, commit } = scratchRepo(t);
  write("plan/owners.toml", MAP);
  write("kept.txt", "one\n");
  commit("base");
  // Git starts this hook whenever an index is written. The check writes an index of its own.
  const hook = path.join(dir, ".git", "hooks", "post-index-change");
  fs.mkdirSync(path.dirname(hook), { recursive: true });
  fs.writeFileSync(hook, "#!/bin/sh\necho ran >> ignored/hook-ran.txt\n");
  fs.chmodSync(hook, 0o755);
  fs.mkdirSync(path.join(dir, "ignored"));
  const ran = () => fs.existsSync(path.join(dir, "ignored", "hook-ran.txt"));
  // The hook is alive: a write of the index of the checkout starts it.
  write("kept.txt", "two\n");
  git("add", "kept.txt");
  assert.equal(ran(), true, "git starts the hook in this repository");
  fs.rmSync(path.join(dir, "ignored", "hook-ran.txt"));
  write("new.txt", "one\n");
  assert.deepEqual(key(changed(dir, { base: "main" })), ["A new.txt", "M kept.txt"]);
  assert.equal(ran(), false, "the check started the hook of the checkout");
  // Nor where the settings of the checkout name the folder of its hooks.
  git("config", "core.hooksPath", ".git/hooks");
  assert.deepEqual(key(changed(dir, { base: "main" })), ["A new.txt", "M kept.txt"]);
  assert.equal(ran(), false, "the check started the hook that the settings name");
  git("add", "new.txt");
  assert.equal(ran(), true, "and git still starts it for the checkout itself");
});

test("of what git says went wrong, the check shows the line that names the error", () => {
  // The lines after it are hints, which say what to try and not what happened.
  assert.equal(saidBy("error: The following paths and/or pathspecs matched paths that exist\noutside of your sparse-checkout definition, so will not be\nupdated in the index:\nout/new.txt\nhint: If you intend to update such entries, try one of the following:\nhint: * Use the --sparse option.\nhint: Disable this message with \"git config advice.updateSparsePath false\"\n"), "error: The following paths and/or pathspecs matched paths that exist");
  assert.equal(saidBy("warning: in the working copy of 'a', LF will be replaced by CRLF\r\nfatal: not a git repository\r\n"), "fatal: not a git repository");
  assert.equal(saidBy("one line\nthe last line\n\n"), "the last line");
  assert.equal(saidBy(""), "");
  assert.equal(saidBy(null), "");
});

test("a change that takes back what the branch merged from another block is seen to touch it", (t) => {
  const { dir, git, write, commit } = scratchRepo(t);
  write("plan/owners.toml", MAP);
  write("crates/core/src/clock/mod.rs", "// the clock\n");
  write("crates/store/src/sqlite/mod.rs", "// the store\n");
  write("crates/store/src/contract/mod.rs", "// the contract\n");
  commit("base");
  // Two changes leave the branch at one commit: B05 in its folder, and B04 with new ground in the map.
  git("checkout", "--quiet", "-b", "b05-store");
  write("crates/store/src/sqlite/mod.rs", "// the store\n// B05 was here\n");
  commit("B05");
  git("checkout", "--quiet", "-b", "b04-clock", "main");
  write("crates/core/src/clock/mod.rs", "// the clock\n// B04 was here\n");
  write("plan/owners.toml", mapWith("B04", "crates/store/src/views/**"));
  write("crates/store/src/views/mod.rs", "// the views\n");
  commit("B04");
  // The branch takes both in: the first as it is, the second by a merge commit.
  git("checkout", "--quiet", "main");
  git("merge", "--quiet", "--ff-only", "b05-store");
  git("merge", "--quiet", "--no-ff", "--no-edit", "b04-clock");
  // A third change holds both as well, by a merge of its own. In that merge it puts back the file
  // and the map of B04 as they were, drops the new module, and adds a line of its own.
  git("checkout", "--quiet", "-b", "b05-more", "b05-store");
  git("merge", "--quiet", "--no-commit", "--no-ff", "b04-clock");
  write("crates/core/src/clock/mod.rs", "// the clock\n");
  write("plan/owners.toml", MAP);
  fs.rmSync(path.join(dir, "crates/store/src/views"), { recursive: true });
  write("crates/store/src/sqlite/mod.rs", "// the store\n// B05 was here\n// and again\n");
  commit("B05 again");

  // The two have left each other at two commits. Since one of them, the
  // change differs in its own file only: nothing there shows what it takes back.
  const left = git("merge-base", "--all", "main", "b05-more").trim().split("\n");
  assert.equal(left.length, 2);
  assert.ok(left.includes(git("rev-parse", "b05-store").trim()));
  assert.equal(git("diff", "--name-only", "b05-store", "b05-more").trim(), "crates/store/src/sqlite/mod.rs");

  // The merge shows it. It would take the line of B04, its new ground and its module off the branch.
  const taken = ["D crates/store/src/views/mod.rs", "M crates/core/src/clock/mod.rs", "M crates/store/src/sqlite/mod.rs", "M plan/owners.toml"];
  assert.deepEqual(key(changed(dir, { base: "main", head: "b05-more" })), taken);
  assert.deepEqual(key(changed(dir, { base: "main" })), taken, "and so it is from the working tree");
  withMerge(dir, { base: "main", head: "b05-more" }, (m) => {
    assert.deepEqual(m.tip.blocks.B04.map((p) => p.text).slice(-1), ["crates/store/src/views/**"]);
    const v = judge(m.head, "B05", m.changes, m.tip, m.read);
    assert.equal(v.ok, false);
    assert.deepEqual(v.own.map((x) => x.path), ["crates/store/src/sqlite/mod.rs"]);
    assert.deepEqual(v.foreign.map((x) => `${x.path}: ${x.blocks.join("+")}`).sort(), ["crates/core/src/clock/mod.rs: B04", "crates/store/src/views/mod.rs: B04", "plan/owners.toml: B01"]);
    assert.match(v.foreign.find((x) => x.path === "plan/owners.toml").why.join("\n"), /it changes the paths of B04/);
  });
});

test("a change that does not merge into the branch as it stands is not judged", (t) => {
  const { dir, git, write, commit } = scratchRepo(t);
  write("plan/owners.toml", MAP);
  write("docs/a.md", "one\n");
  write("docs/b.md", "one\n");
  commit("base");
  git("checkout", "--quiet", "-b", "b05-store");
  write("docs/a.md", "the change\n");
  commit("work");
  git("checkout", "--quiet", "main");
  write("docs/a.md", "the branch\n");
  commit("main moves on");
  assert.throws(() => changed(dir, { base: "main", head: "b05-store" }), /The change does not merge into main as that branch stands now, so nothing says what it would do there\. In conflict:\n  docs\/a\.md\nBring the change up to date with main, by a merge or a rebase, and run the check again\./);
  // Brought up to date, it is judged again, and the merge commit of the change adds nothing to it.
  git("checkout", "--quiet", "b05-store");
  assert.throws(() => git("merge", "--quiet", "--no-edit", "main"));
  write("docs/a.md", "the change, on the branch\n");
  // That holds while the merge is still under way in the working tree, before it is committed.
  assert.deepEqual(key(changed(dir, { base: "main" })), ["M docs/a.md"]);
  commit("up to date");
  assert.deepEqual(key(changed(dir, { base: "main", head: "b05-store" })), ["M docs/a.md"]);
  assert.deepEqual(key(changed(dir, { base: "main" })), ["M docs/a.md"]);
  // A commit that shares nothing with the branch cannot be merged into it at all.
  git("checkout", "--quiet", "--orphan", "lone");
  commit("lone");
  // Git says why in its own words, and in the language it is set to.
  assert.throws(() => changed(dir, { base: "main", head: "lone" }), /git could not merge the change into main: /);
});

test("the map is a file under the one spelling of its name", (t) => {
  const { dir, git, write, commit, first } = scratchRepo(t);
  // Another spelling is another path: such a commit has no map.
  write("Plan/Owners.toml", MAP);
  const spelt = commit("another spelling");
  assert.equal(mapAt(dir, spelt), null);
  // A link is no file. The check does not follow it.
  git("checkout", "--quiet", "-b", "linked", first);
  const blob = execFileSync("git", ["hash-object", "-w", "--stdin"], { cwd: dir, encoding: "utf8", input: "../elsewhere/owners.toml" }).trim();
  git("update-index", "--add", "--cacheinfo", `120000,${blob},plan/owners.toml`);
  git("commit", "--quiet", "-m", "a link");
  assert.throws(() => mapAt(dir, "HEAD"), /plan\/owners\.toml is not a file in HEAD/);
  assert.throws(() => mapAt(dir, "no-such-commit"), /no-such-commit/, "a failure of git is an error, and no missing map");
});

// The real map, the real plan and the real tree.

const run = (...argv) => spawnSync(process.execPath, [cli, ...argv], { encoding: "utf8" });
// `oldMap` is the text of the map as it was before the change, for a change that adds to the map.
// `files` holds the files of the change that the check reads, path to text, in a folder of the test's
// own in place of this checkout, so that what a block writes in the tree cannot change the answer.
const withChanges = (block, lines, oldMap = null, files = null) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-owners-"));
  fs.writeFileSync(path.join(dir, "changes.txt"), lines.join("\n") + "\n");
  if (oldMap !== null) fs.writeFileSync(path.join(dir, "owners.toml"), oldMap);
  const tree = path.join(dir, "tree");
  if (files !== null) {
    fs.mkdirSync(tree);
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(tree, file)), { recursive: true });
      fs.writeFileSync(path.join(tree, file), text);
    }
  }
  try {
    return run("check", block, "--changes", path.join(dir, "changes.txt"), ...(oldMap !== null ? ["--base-map", path.join(dir, "owners.toml")] : []), ...(files !== null ? ["--files", tree] : []));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
};
const realMap = () => fs.readFileSync(path.join(here, "owners.toml"), "utf8");
// The map as it would have been before a block had one of its paths.
const mapBefore = (pattern) => {
  const before = realMap().replace(`, ${JSON.stringify(pattern)}`, "");
  assert.notEqual(before, realMap(), pattern);
  return before;
};

test("the map of this repository holds against its plan and its tree", () => {
  const r = run("lint");
  assert.equal(r.status, 0, r.stderr);
});

test("in the map of this repository the lists of two blocks never stand on neighbouring lines", () => {
  // Git merges two changes to one file where a line that neither of them changed stands between
  // them. So two blocks that add new ground side by side, each to its own list, merge without a
  // conflict, and neither has to be brought up to date for the other.
  const text = realMap();
  const m = parseMap(text);
  const lineAt = (i) => text.slice(0, i).split("\n").length;
  const lists = Object.entries(m.lists).map(([id, [start, end]]) => ({ id, first: lineAt(start), last: lineAt(end) }));
  lists.sort((a, b) => a.first - b.first);
  assert.equal(lists.length, Object.keys(m.blocks).length);
  for (let i = 1; i < lists.length; i++) assert.ok(lists[i].first - lists[i - 1].last >= 2, `${lists[i - 1].id} and ${lists[i].id} stand on neighbouring lines`);
});

test("the check passes a change inside one block of the plan", () => {
  const r = withChanges("B08", ["M\tcrates/hive-store/src/sqlite/mod.rs", "A\tcrates/hive-store/migrations/0001.sql", "M\tcrates/hive-store/Cargo.toml", "M\tCargo.lock"]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /B08 · .*: 4 paths\. 2 its own, 2 shared\./);
});

test("the check fails a change that crosses two blocks of the plan", () => {
  const r = withChanges("B08", ["M\tcrates/hive-store/src/sqlite/mod.rs", "M\tcrates/hive-store/src/ingest/mod.rs"]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.match(r.stdout, /crates\/hive-store\/src\/ingest\/mod\.rs\n\s+belongs to B07 and B09/);
});

test("the check fails a change outside every block of the plan", () => {
  const r = withChanges("B08", ["A\tcrates/hive-store/benches/append.rs"]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.match(r.stdout, /crates\/hive-store\/benches\/append\.rs\n\s+belongs to nobody\.\n\nA path that nobody owns is new ground\. Under crates\/\*\/src, /);
});

test("the check fails a change to the plan, to the manifest of another crate, and to what configures a build", () => {
  // The check loads the scripts of the plan, so no block but the one that owns them may change them.
  const r = withChanges("B08", ["M\tplan/lib.mjs", "M\tplan/tickets.json", "M\tplan/blocks/1-see.mjs", "M\tcrates/hive-core/Cargo.toml", "M\tCargo.toml", "A\t.cargo/config.toml", "A\tcrates/hive-store/build.rs", "A\tui/.npmrc"]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.match(r.stdout, /8 paths\. 0 its own, 0 shared, 8 not its own\./);
  assert.match(r.stdout, /plan\/lib\.mjs\n\s+belongs to B01, by plan\/\*\*/);
  assert.match(r.stdout, /crates\/hive-core\/Cargo\.toml\n\s+is shared among the blocks that own a path in crates\/hive-core: B03, B04, B07, B09\. B08 owns none there\./);
});

test("the check lets a block plug its module in where the modules of a folder are named", () => {
  // B30 has a subcommand in the folder of the command line and a kind in the folder of the registry.
  const r = withChanges("B30", ["A\tcrates/hive/src/cli/sanitize/args.rs", "M\tcrates/hive/src/cli/mod.rs", "M\tcrates/hive-registry/src/kinds/mod.rs", "M\tcrates/hive-rules/src/lib.rs", "M\tcrates/hive-rules/Cargo.toml"]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /5 paths\. 1 its own, 4 shared\./);
  // The rest of the folder stays with its block.
  assert.equal(withChanges("B30", ["M\tcrates/hive/src/cli/steer/mod.rs"]).status, 1);
  assert.equal(withChanges("B30", ["A\tcrates/hive/src/cli/args.rs"]).status, 1);
});

test("the check lets the skeleton block add an empty module, and no other file, under a path of another block", () => {
  // A contract change that gives a block a folder: the line in the map, the empty module, and its
  // name in the file above, which is shared within the crate. The test holds the module in a folder
  // of its own, as the block that owns the path fills the module of the tree.
  const lines = ["M\tplan/owners.toml", "A\tcrates/hive/src/cli/jobs/mod.rs", "M\tcrates/hive/src/cli/mod.rs", "M\tCargo.toml"];
  const empty = { "crates/hive/src/cli/jobs/mod.rs": "// The command of the jobs.\n\npub mod list;\n" };
  const ok = withChanges("B01", lines, null, empty);
  assert.equal(ok.status, 0, ok.stdout + ok.stderr);
  assert.match(ok.stdout, /4 paths\. 2 its own, 1 shared, 1 added for other blocks\./);
  assert.match(ok.stdout, /Added for other blocks: 1 files of empty crates and modules, under paths of 1 blocks\. B01 made the skeleton and may add such a file, and no other\./);
  // A module that holds code is no empty module.
  const full = withChanges("B01", lines, null, { "crates/hive/src/cli/jobs/mod.rs": "pub mod list;\n\npub fn run() {}\n" });
  assert.equal(full.status, 1, full.stdout + full.stderr);
  assert.match(full.stdout, /B01 made the skeleton and may add the file of an empty crate or module there\. This one is not empty, or it could not be read\./);
  // A file that is not there cannot be read, so nothing says that it is empty.
  const unread = withChanges("B01", ["A\tcrates/hive-store/src/sqlite/deep/mod.rs"], null, empty);
  assert.equal(unread.status, 1, unread.stdout + unread.stderr);
  assert.match(unread.stdout, /B01 made the skeleton and may add the file of an empty crate or module there\. This one is not empty, or it could not be read\./);
  assert.equal(withChanges("B01", ["A\tcrates/hive-store/src/sqlite/store.rs"]).status, 1);
  assert.equal(withChanges("B01", ["M\tcrates/hive-store/src/sqlite/mod.rs"]).status, 1);
  assert.equal(withChanges("B01", ["A\t.github/workflows/extra.yml"]).status, 1);
});

test("the check lets a block that brings a command plug it into the command line, and no block without one", () => {
  const r = withChanges("B34", ["A\tcrates/hive/src/cli/jobs/list.rs", "M\tcrates/hive/src/cli/mod.rs", "M\tcrates/hive/Cargo.toml", "M\tcrates/hive-orch/src/jobs/mod.rs"]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /4 paths\. 2 its own, 2 shared\./);
  // B48 builds the sync with a tracker in the crate of the orchestrator, and owns no path in the binary.
  const none = withChanges("B48", ["M\tcrates/hive/src/cli/mod.rs"]);
  assert.equal(none.status, 1, none.stdout + none.stderr);
  assert.match(none.stdout, /is shared among the blocks that own a path in crates\/hive: .*\. B48 owns none there\./);
  // The folder of a command belongs to its block, also inside the folder of the command line.
  assert.equal(withChanges("B15", ["M\tcrates/hive/src/cli/jobs/mod.rs"]).status, 1);
  assert.equal(withChanges("B15", ["A\tcrates/hive/src/cli/status/mod.rs", "M\tcrates/hive/src/cli/mod.rs"]).status, 0);
  // A command that the tasks of two blocks name is theirs in turn: the block that builds what the
  // command does, and the cockpit block that joins it.
  for (const [block, file] of [["B43", "run"], ["B50", "run"], ["B45", "plan"], ["B50", "plan"], ["B54", "nodes"], ["B59", "nodes"], ["B63", "search"], ["B67", "search"], ["B33", "answer"], ["B35", "rotate"]]) {
    assert.equal(withChanges(block, [`A\tcrates/hive/src/cli/${file}/args.rs`, "M\tcrates/hive/src/cli/mod.rs"]).status, 0, `${block} and ${file}`);
  }
  assert.equal(withChanges("B38", ["A\tcrates/hive/src/cli/answer/args.rs"]).status, 1, "the cockpit for steering has its own folder, and asks for more");
});

test("the map of this repository holds a command in turn only where the plan lets one block join the other", () => {
  const p = loadPlan("ahead");
  const real = parseMap(realMap());
  const files = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard"], { cwd: path.dirname(here), encoding: "utf8" }).split("\n").filter(Boolean);
  const w = { blocks: p.blocks, before: (id) => startsAfter(p, p.byId[id]), files, read: (f) => (fs.existsSync(path.join(path.dirname(here), f)) ? fs.readFileSync(path.join(path.dirname(here), f), "utf8") : null) };
  const unordered = lint(real, w).filter((x) => /puts neither of them first/.test(x));
  // Without the joins of the plan, the four commands of an engine and its cockpit have no order.
  for (const pair of ["run/** belongs to B43 and B50", "plan/** belongs to B45 and B50", "nodes/** belongs to B54 and B59", "search/** belongs to B63 and B67"]) {
    assert.ok(unordered.some((x) => x.includes(pair)), `${pair} not in:\n${unordered.join("\n")}`);
  }
  assert.deepEqual(lint(real, { ...w, joins: (id) => p.byId[id].after }).filter((x) => /puts neither of them first/.test(x)), []);
});

test("the map of this repository shares the snapshots of every log of the kit, a new one as well, and leaves the rest of their folders to their blocks", () => {
  const real = parseMap(realMap());
  // The snapshots of a log that the kit does not hold yet, beside those of one that it holds.
  const shared = {
    "crates/hive/fixtures/cli/findings.txt": "crates/hive/fixtures/cli/*",
    "crates/hive/fixtures/cli/findings.json": "crates/hive/fixtures/cli/*",
    "crates/hive/fixtures/cli/seed.json": "crates/hive/fixtures/cli/*",
    "crates/hive/fixtures/tui/findings.80.txt": "crates/hive/fixtures/tui/*",
    "crates/hive/fixtures/tui/findings.200.txt": "crates/hive/fixtures/tui/*",
    "crates/hive-analyse/fixtures/detect/findings/findings.txt": "crates/hive-analyse/fixtures/detect/*/findings.txt",
    "crates/hive-analyse/fixtures/detect/seed/findings.txt": "crates/hive-analyse/fixtures/detect/*/findings.txt",
  };
  for (const [f, pattern] of Object.entries(shared)) {
    const o = ownerOf(real, f);
    assert.equal(o.kind, "shared", f);
    assert.equal(o.pattern, pattern, f);
    assert.deepEqual(o.among, [], `${f} is shared among all blocks, the block of the kit included`);
  }
  const own = {
    "crates/hive/fixtures/cli/completions/hive.bash": "B15",
    "crates/hive/fixtures/cli/completions/new.sh": "B15",
    "crates/hive/fixtures/tui/frames/one.txt": "B16",
    "crates/hive-analyse/fixtures/detect/quiet.yaml": "B20",
    "crates/hive-analyse/fixtures/detect/quiet/events.jsonl": "B20",
  };
  for (const [f, block] of Object.entries(own)) assert.deepEqual(ownerOf(real, f), { kind: "block", pattern: f.split("/").slice(0, 4).join("/") + "/**", blocks: [block] }, f);
});

test("the map of this repository shares the list of the sketches of the docs, and leaves the rest of the crate to its block", () => {
  const real = parseMap(realMap());
  const o = ownerOf(real, "crates/hive-registry/tests/sketches.txt");
  assert.equal(o.kind, "shared");
  assert.equal(o.pattern, "crates/hive-registry/tests/sketches.txt");
  assert.deepEqual(o.among, [], "the list is shared among all blocks, B11 included");
  for (const f of ["crates/hive-registry/tests/sketches.rs", "crates/hive-registry/tests/other.txt", "crates/hive-registry/src/sketch.rs"]) {
    assert.deepEqual(ownerOf(real, f), { kind: "block", pattern: "crates/hive-registry/**", blocks: ["B11"] }, f);
  }
});

test("the check passes a change that adds new ground to its own block in the map", () => {
  const r = withChanges("B08", ["M\tplan/owners.toml", "A\tcrates/hive-store/src/blobs/store.rs"], mapBefore("crates/hive-store/src/blobs/**"));
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /1 its own, 0 shared, 1 new in the map\./);
  assert.match(r.stdout, /New in the map, added to B08\. Nobody had these paths:\n\s+crates\/hive-store\/src\/blobs\/\*\*/);
});

test("the check fails a change that does more to the map than that", () => {
  // The same change in the name of another block: it changes the list of B08.
  const other = withChanges("B10", ["M\tplan/owners.toml"], mapBefore("crates/hive-store/src/blobs/**"));
  assert.equal(other.status, 1, other.stdout + other.stderr);
  assert.match(other.stdout, /plan\/owners\.toml\n\s+belongs to B01, by plan\/\*\*\n.*does not keep to that:\n\s+it changes the paths of B08/);
  // A folder beside the source of the crate is not open for new ground.
  const beside = withChanges("B08", ["M\tplan/owners.toml", "A\tcrates/hive-store/migrations/0001.sql"], mapBefore("crates/hive-store/migrations/**"));
  assert.equal(beside.status, 1, beside.stdout + beside.stderr);
  assert.match(beside.stdout, /crates\/hive-store\/migrations\/\*\* is not under a folder where a block may add new ground/);
  // Without the old map there is nothing to compare with.
  assert.equal(withChanges("B08", ["M\tplan/owners.toml"]).status, 1);
});

test("in the map of this repository a block cannot take a crate, the web UI, the workflows or the settings of a build as new ground", () => {
  const base = parseMap(realMap());
  const taken = (pattern, block = "B08") => claim(base, parseMap(withPaths(realMap(), block, pattern)), block);
  for (const pattern of ["crates/hive-orch/**", "crates/hive-store/**", "crates/hive-store/src/**", "ui/**", ".github/**", ".cargo/config.toml", "ui/.npmrc", "crates/hive-store/build.rs", "crates/hive-new/src/a/**", "crates/hive-orch/src/extra/**", "crates/hive-store/src/sqlite/extra/**", "ui/src/tabs/extra/**"]) {
    assert.equal(taken(pattern).ok, false, pattern);
  }
  assert.match(taken("crates/hive-orch/src/extra/**").problems.join("\n"), /B08 owns no path in crates\/hive-orch yet/);
  assert.match(taken("ui/src/tabs/extra/**").problems.join("\n"), /B08 owns no path in ui yet/);
  assert.throws(() => taken("Crates/hive-store/src/extra/**"), /differ only in the case of their letters/);
  // What is left is a module or a test of its own, in a crate where the block works already.
  assert.deepEqual(taken("crates/hive-store/src/extra/**"), { ok: true, added: ["crates/hive-store/src/extra/**"], problems: [] });
  assert.equal(taken("crates/hive-store/tests/append.rs").ok, true);
  assert.equal(taken("ui/src/tabs/extra/**", "B18").ok, true);
  // B08 has a command, so it may add a module of its own to the binary, beside the command line.
  assert.equal(taken("crates/hive/src/extra/**").ok, true);
  assert.match(taken("crates/hive/src/cli/extra/**").problems.join("\n"), /belongs to B07 and B15 already, by crates\/hive\/src\/cli\/\*\*/);
  assert.match(taken("crates/hive/src/extra/**", "B48").problems.join("\n"), /B48 owns no path in crates\/hive yet/);
  // A file beside the folder of another block would be the same module.
  assert.match(taken("crates/hive-store/src/ingest.rs").problems.join("\n"), /is one module with crates\/hive-store\/src\/ingest\/\*\*, which belongs to B07 and B09/);
  // So would a folder beside the file of another block. In the web UI that holds for main as well:
  // `./main` is one address for main.ts and for a folder main.
  assert.match(taken("ui/src/main/**", "B18").problems.join("\n"), /ui\/src\/main\/\*\* is one module with ui\/src\/main\.ts, which belongs to B01 and B17/);
  assert.equal(taken("ui/src/App/**", "B18").ok, false);
  // A name that Windows cannot hold, or may take for another, is no ground for a change.
  assert.match(taken("crates/hive-store/src/ingest./**").problems.join("\n"), /Windows cannot hold a file or a folder named "ingest\."/);
  assert.match(taken("crates/hive-store/src/INGEST~1/**").problems.join("\n"), /Windows may take "INGEST~1" for the short name/);
  // The first folder of a block in another crate is asked for. It is no new ground.
  const first = withChanges("B08", ["M\tplan/owners.toml", "A\tcrates/hive/src/cli/db/backup.rs"], mapBefore("crates/hive/src/cli/db/**"));
  assert.equal(first.status, 1, first.stdout + first.stderr);
  assert.match(first.stdout, /B08 owns no path in crates\/hive yet/);
});

test("the check gives a file beside the folder of another block to that block, and not to the block around the two", () => {
  // B17 owns the cockpit tab, and B38 the folder actions in it. `./actions` is one address for
  // actions.ts and for that folder, and the bundler takes the file first.
  const r = withChanges("B17", ["A\tui/src/tabs/cockpit/actions.ts", "A\tui/src/tabs/cockpit/panel.ts"]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.match(r.stdout, /2 paths\. 1 its own, 0 shared, 1 not its own\./);
  assert.match(r.stdout, /ui\/src\/tabs\/cockpit\/actions\.ts\n\s+belongs to B38, by ui\/src\/tabs\/cockpit\/actions\/\*\*\n\s+A file beside a folder of its name is one module with that folder, and goes with it\./);
  assert.equal(withChanges("B38", ["A\tui/src/tabs/cockpit/actions.ts", "A\tui/src/tabs/cockpit/actions.test.ts"]).status, 0);
  // The same in a crate, where the file would be the module in another form.
  assert.equal(withChanges("B03", ["A\tcrates/hive-core/src/clock.rs"]).status, 1);
  assert.equal(withChanges("B04", ["A\tcrates/hive-core/src/clock.rs"]).status, 0);
  assert.equal(withChanges("B15", ["A\tcrates/hive/src/cli/run.rs"]).status, 1);
  assert.equal(withChanges("B43", ["A\tcrates/hive/src/cli/run.rs"]).status, 0);
  const who = run("who", "crates/hive/src/cli/run.rs", "crates/hive/src/cli/running.rs");
  assert.match(who.stdout, /crates\/hive\/src\/cli\/run\.rs\n\s+B43 · .*, then B50 · .*, by crates\/hive\/src\/cli\/run\/\*\*\n\s+A file beside a folder of its name is one module with that folder, and goes with it\.\n/);
  assert.match(who.stdout, /crates\/hive\/src\/cli\/running\.rs\n\s+B07 · .*, then B15 · .*, by crates\/hive\/src\/cli\/\*\*\n$/);
});

test("in the map of this repository a file never goes to a block that does not own the folder of its name", () => {
  // The rule for a file beside a folder, held against every folder that the map names. Whatever
  // the endings of the file and the case of its letters: it goes with the folder, or a pattern of
  // its own names it, or it is nobody's. It never goes to a block that does not own the folder.
  const real = parseMap(realMap());
  const globs = real.rules.filter((r) => r.glob);
  const same = (o, r) => o.kind === r.kind && (r.kind === "block" ? [...o.blocks].sort().join(" ") === [...r.blocks].sort().join(" ") : o.rule === r.rule);
  let files = 0;
  let moved = 0;
  for (const r of globs) {
    // the folder that the pattern names, with a name of its own for every *
    const folder = r.body.map((s) => (s === "*" ? "zz" : s));
    const exact = globs.filter((g) => g.key.length === folder.length && g.key.every((s, i) => s === "*" || s === folder[i].toLowerCase()));
    for (const ending of [".rs", ".ts", ".vue", ".d.ts", ".test.ts", ".spec.ts", ".md", ".json", ".x", ".a.b.c", ".RS"]) {
      for (const at of [folder.join("/"), [...folder.slice(0, -1), folder[folder.length - 1].toUpperCase()].join("/")]) {
        const o = ownerOf(real, at + ending);
        files++;
        if (o.kind === "none") continue;
        if (!o.beside && real.rules.some((x) => x.pattern === o.pattern && !x.glob)) continue;
        assert.ok(exact.some((g) => same(o, g)), `${at + ending} goes by ${o.pattern}, and the folder is ${exact.map((g) => g.pattern).join(", ")}`);
        assert.equal(o.beside, true, at + ending);
        moved++;
      }
    }
  }
  assert.ok(files > 3000 && moved > 1000, `${files} files, ${moved} of them go with their folder`);
});

test("in the map of this repository no file stands in the place of a folder, and nothing lies under a file", () => {
  const real = parseMap(realMap());
  let folders = 0;
  let files = 0;
  for (const r of real.rules) {
    const names = r.body.map((s) => (s === "*" ? "zz" : s));
    // Every folder that a pattern spells out: those above its path, and the folder of a folder pattern.
    for (let n = 1; n <= (r.glob ? names.length : names.length - 1); n++) {
      if (r.body[n - 1] === "*") continue;
      const at = names.slice(0, n).join("/");
      assert.match(ownerOf(real, at).why || "", /^the map has a folder there, by /, `${at}, of ${r.pattern}`);
      folders++;
    }
    // And what would lie under a file that a pattern spells out.
    if (!r.glob && r.body[r.body.length - 1] !== "*") {
      assert.match(ownerOf(real, [...names, "more.rs"].join("/")).why || "", / is a file by the map, and nothing lies under a file$/, r.pattern);
      files++;
    }
  }
  assert.ok(folders > 500 && files > 40, `${folders} folders and ${files} files of the map`);

  // The ways that a review took. A block puts a file where the folder of another block is to be,
  // inside its own folder. The other block could then not write into its folder, nor take the file away.
  const b17 = withChanges("B17", ["A\tui/src/tabs/cockpit/actions", "A\tui/src/tabs/cockpit/panel.ts"]);
  assert.equal(b17.status, 1, b17.stdout + b17.stderr);
  assert.match(b17.stdout, /ui\/src\/tabs\/cockpit\/actions\n\s+belongs to nobody: the map has a folder there, by ui\/src\/tabs\/cockpit\/actions\/\*\*, and a file cannot stand in the place of a folder\./);
  assert.equal(withChanges("B38", ["A\tui/src/tabs/cockpit/actions"]).status, 1, "nor does the block of the folder");
  assert.equal(withChanges("B38", ["A\tui/src/tabs/cockpit/actions/index.ts"]).status, 0);
  assert.equal(withChanges("B02", ["A\ttools/docs-check/definitions"]).status, 1);
  assert.equal(withChanges("B11", ["A\ttools/docs-check/definitions/one.yaml"]).status, 0);
  const who = run("who", "ui/src/tabs/graph", "ui/src/main.ts/more.ts");
  assert.match(who.stdout, /ui\/src\/tabs\/graph\n\s+nobody: the map has a folder there, by ui\/src\/tabs\/graph\/\*\*/);
  assert.match(who.stdout, /ui\/src\/main\.ts\/more\.ts\n\s+nobody: ui\/src\/main\.ts is a file by the map, and nothing lies under a file/);

  // Or it takes such a path as new ground. The list of a block stands on one line or on several.
  const base = parseMap(realMap());
  const withPath = (id, pattern) => {
    const open = new RegExp(`^${id} = \\[$`, "m");
    return open.test(realMap()) ? realMap().replace(open, `${id} = [\n  ${JSON.stringify(pattern)},`) : withPaths(realMap(), id, pattern);
  };
  const taken = (pattern, block) => claim(base, parseMap(withPath(block, pattern)), block);
  assert.match(taken("ui/src/tabs/graph", "B59").problems.join("\n"), /^ui\/src\/tabs\/graph is a folder by the map: ui\/src\/tabs\/graph\/\*\* belongs to B18\. A file cannot stand in the place of a folder$/);
  assert.match(taken("crates/hive-claude/fixtures/hooks", "B32").problems.join("\n"), /^crates\/hive-claude\/fixtures\/hooks is a folder by the map: crates\/hive-claude\/fixtures\/hooks\/\*\* belongs to B07 and B12\./);
  assert.match(taken("ui/src/main.ts/**", "B18").problems.join("\n"), /^ui\/src\/main\.ts\/\*\* lies under ui\/src\/main\.ts, which is a file by the map and belongs to B01 and B17$/);
  assert.equal(taken("crates/hive-claude/fixtures/stream-more/**", "B32").ok, true);
});

test("in the map of this repository a block of the web UI cannot set the packages or the settings for the code of the others", () => {
  // A folder node_modules under ui/src would be nearer to every file there than the install of
  // `just ui`, so the type check and the build would take their packages from it. And a settings
  // file there would be the nearest one for every file of the web UI.
  const base = parseMap(realMap());
  const taken = (pattern, block = "B18") => claim(base, parseMap(withPaths(realMap(), block, pattern)), block);
  assert.deepEqual(taken("ui/src/node_modules/**").problems, ["ui/src/node_modules/**: node_modules is the folder that an install fills, and the tools take their packages from the nearest one. Nothing under that name is a part of the repository"]);
  for (const p of ["ui/src/package.json", "ui/src/tsconfig.json", "ui/src/jsconfig.json", "ui/tests/vitest.config.ts", "ui/src/postcss.config.ts", "ui/src/.npmrc", "ui/src/.eslintrc.json", "ui/src/.browserslistrc", "ui/src/__mocks__/**", "ui/src/@types/**", "ui/src/env.d.ts", "ui/tests/setup.spec.ts", "ui/src/data.json"]) {
    assert.equal(taken(p).ok, false, p);
  }
  for (const p of ["ui/src/widgets/**", "ui/src/use-graph.ts", "ui/src/Graph.vue", "ui/src/graph.css", "ui/tests/graph-more/**"]) assert.deepEqual(taken(p), { ok: true, added: [p], problems: [] }, p);
  // In its own tab a block cannot add one either, where the cards of other blocks lie in that tab.
  const inside = withChanges("B18", ["A\tui/src/tabs/graph/node_modules/vue/index.js", "A\tui/src/tabs/graph/view.ts"]);
  assert.equal(inside.status, 1, inside.stdout + inside.stderr);
  assert.match(inside.stdout, /ui\/src\/tabs\/graph\/node_modules\/vue\/index\.js\n\s+belongs to nobody: node_modules is the folder that an install fills/);
  // The folder that the install writes is not a part of the repository: git ignores it.
  assert.match(fs.readFileSync(path.join(path.dirname(here), ".gitignore"), "utf8"), /^node_modules\/$/m);
});

test("no recipe has npm run a script or a program of the manifest of the web UI", () => {
  // That manifest is shared among the blocks of the web UI, and the rule of the map for it says
  // that no check runs what it names. npm runs the scripts of a manifest on an install. With `npm
  // exec` and with npx it looks for a program in the `bin` of the manifest before it looks into the
  // install, and it installs the package of the manifest with its scripts to run that program. So
  // npm does one thing in a recipe, the install from the lock file without scripts, and the tools
  // are called by their files.
  const recipes = fs.readFileSync(path.join(path.dirname(here), "justfile"), "utf8").split(/\r?\n/).filter((l) => /^[ \t]+\S/.test(l)).map((l) => l.trim().replace(/^[@-]+/, ""));
  assert.ok(recipes.includes("node node_modules/vue-tsc/bin/vue-tsc.js --noEmit"), "the type check is called by its file");
  assert.ok(recipes.includes("node node_modules/vite/bin/vite.js build"), "and so is the build");
  for (const line of recipes) {
    const [program, command, ...rest] = line.split(/\s+/);
    assert.doesNotMatch(program, /^(?:npx|pnpm|pnpx|yarn|bun|bunx)$/, line);
    if (program !== "npm") continue;
    assert.equal(command, "ci", `${line}: npm does one thing in a recipe, the install from the lock file`);
    assert.ok(rest.includes("--ignore-scripts"), `${line}: the install runs no script`);
  }
});

test("the check refuses a block the plan does not have, and a command it does not know", () => {
  assert.equal(withChanges("B99", ["M\tCargo.toml"]).status, 2);
  assert.equal(run("nonsense").status, 2);
  const usage = run();
  assert.equal(usage.status, 0);
  assert.match(usage.stdout, /^Usage: node plan\/owners\.mjs <command> \[options\]\n/);
  assert.match(usage.stdout, /files of the change are never run\.\n$/, "the usage text ends where the comment at the top of the file ends");
});

test("who names the owner of a path", () => {
  const r = run("who", "crates/hive-core/src/clock/mod.rs", "Cargo.lock", "crates/hive-core/Cargo.toml", "nowhere/at/all");
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /crates\/hive-core\/src\/clock\/mod\.rs\n\s+B04 · .*, then B07 · /);
  assert.match(r.stdout, /Cargo\.lock\n\s+shared, by Cargo\.lock\./);
  assert.match(r.stdout, /crates\/hive-core\/Cargo\.toml\n\s+shared among the blocks that own a path in crates\/hive-core \(B03, B04, B07, B09\), by crates\/\*\/Cargo\.toml\./);
  assert.match(r.stdout, /nowhere\/at\/all\n\s+nobody/);
});

test("the plan, its scripts and the map belong to one block, so that no other block can change what the check loads", () => {
  const real = parseMap(realMap());
  const files = fs.readdirSync(here, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => path.relative(path.dirname(here), path.join(e.parentPath, e.name)).split(path.sep).join("/"));
  assert.ok(files.includes("plan/lib.mjs") && files.includes("plan/blocks/0-foundations.mjs") && files.includes("plan/tickets.json"));
  for (const f of files) {
    const o = ownerOf(real, f);
    assert.equal(o.kind, "block", f);
    assert.deepEqual(o.blocks, [real.scaffold], f);
  }
});

test("a ticket says which paths are the block's alone, which it holds in turn and what lies inside them", () => {
  const p = loadPlan("ahead");
  const alone = ticketBody(p, p.byId.B08);
  assert.match(alone, /- \*\*Owns\*\* `crates\/hive-store\/src\/sqlite\/\*\*`, .*\. No other block changes these paths\. The exception is a contract change, which may add an empty module there in the name of B01\.\n/);
  assert.doesNotMatch(alone, /In turn|Inside them/);
  // The exception is said where it can apply: for a path in a crate, and not to the skeleton block itself.
  assert.doesNotMatch(ticketBody(p, p.byId.B01), /The exception is a contract change/);
  assert.doesNotMatch(ticketBody(p, p.byId.B24), /The exception is a contract change/, "B24 owns a workflow and a tool, and no path in a crate");
  assert.match(alone, /- \*\*Check\*\* `just owners B08` holds a change against the ownership map, `plan\/owners\.toml`, which also lists the shared paths with their rules\. `CONTRIBUTING\.md` says what a change may touch\./);
  const turns = ticketBody(p, p.byId.B02);
  assert.match(turns, /No block that is built beside this one changes these paths, apart from what the next line names\./);
  assert.match(turns, /- \*\*Inside them, and not its own\*\*: `tools\/docs-check\/definitions\/\*\*` \(B11\)\./);
  // A file beside the folder of another block goes with that folder. The ticket says so where the
  // block has such a folder inside its own, and nowhere else.
  const goes = / A file that stands beside one of these folders and bears its name, as `x\.rs` or `x\.ts` beside `x\/`, goes with that folder\.\n/;
  assert.match(turns, /`tools\/docs-check\/definitions\/\*\*` \(B11\)\. A file that stands beside one of these folders/);
  let withFolder = 0;
  for (const b of p.blocks) {
    const folder = b.owns.some((o) => o.inside.some((x) => x.pattern.endsWith("/**")));
    if (folder) assert.match(ticketBody(p, b), goes, b.id);
    else assert.doesNotMatch(ticketBody(p, b), /goes with that folder/, b.id);
    withFolder += folder ? 1 : 0;
  }
  assert.ok(withFolder > 5 && withFolder < p.blocks.length / 2, `${withFolder} blocks hold the folder of another block`);
  assert.match(ticketBody(p, p.byId.B13), /No block that is built beside this one changes these paths\./);
  // The folder of the adapter of Claude Code is B12's in turn, and its mod.rs is shared within the
  // crate, so that B13 and B32 plug in their sources there side by side with B12.
  assert.match(ticketBody(p, p.byId.B12), /No block that is built beside this one changes these paths, apart from what the next line names\..*\n- \*\*Inside them, and not its own\*\*: shared, each under the rule the map gives for it, `crates\/hive-claude\/src\/adapter\/mod\.rs`\.\n/);
  assert.match(turns, /- \*\*In turn\*\*, one block after the other and never side by side: with B07 `\.github\/workflows\/ci\.yml`; with B23 `\.github\/workflows\/nightly\.yml`; with B01, B22, B23, B25 and B51 `justfile`\./);
  assert.match(turns, /`justfile` \(the checks that CI runs\)/);
  assert.match(ticketBody(p, p.byId.B23), /`\.github\/workflows\/nightly\.yml` \(lanes\)/);
  assert.match(ticketBody(p, p.byId.B40), /- \*\*Owns\*\* nothing of its own\./);
  // The block that holds the map says what every other block may write into it.
  assert.match(ticketBody(p, p.byId.B01), /- \*\*The map\*\* `plan\/owners\.toml` is among these paths, with one exception: a block may add new ground to its own list in it, as a part of its own change\. `CONTRIBUTING\.md` says where\./);
  assert.doesNotMatch(ticketBody(p, p.byId.B51), /\*\*The map\*\*/);
  // Where one holder joins the other, the ticket of each says who waits for whom.
  assert.match(ticketBody(p, p.byId.B50), /- \*\*In turn\*\*, .*: with B43 `crates\/hive\/src\/cli\/run\/\*\*`; with B45 `crates\/hive\/src\/cli\/plan\/\*\*`\. This block joins B43, and `crates\/hive\/src\/cli\/run\/\*\*` is B43's until B43 is merged\. This block joins B45, /);
  assert.match(ticketBody(p, p.byId.B43), /with B50 `crates\/hive\/src\/cli\/run\/\*\*`\. B50 joins this block, and leaves `crates\/hive\/src\/cli\/run\/\*\*` alone until this block is merged\.\n/);
  assert.doesNotMatch(ticketBody(p, p.byId.B67), /joins B29|B29 joins/, "B67 starts after B29 is merged, so nothing has to be said");
  // A block with a command has its folder in the binary, and the command line names what lies inside it.
  assert.match(ticketBody(p, p.byId.B34), /`crates\/hive\/src\/cli\/jobs\/\*\*`/);
  assert.match(ticketBody(p, p.byId.B15), /- \*\*Inside them, and not its own\*\*: `crates\/hive\/src\/cli\/answer\/\*\*` \(B33\), `crates\/hive\/src\/cli\/check\/\*\*` \(B11\), `crates\/hive\/src\/cli\/db\/\*\*` \(B08\), .*`crates\/hive\/src\/cli\/hook\/\*\*` \(B07 and B12\).*`crates\/hive\/src\/cli\/run\/\*\*` \(B43 and B50\)/);
  assert.match(ticketBody(p, p.byId.B08, { links: true }), /\[`CONTRIBUTING\.md`\]\(https:\/\/github\.com\/roomler\/hive\/blob\/main\/CONTRIBUTING\.md\)/);
  // A folder of a block may hold the folder of another block and files that are shared. The ticket names them.
  const around = ticketBody(p, p.byId.B41);
  assert.match(around, /- \*\*Owns\*\* `crates\/hive-mcp\/\*\*`, `crates\/hive\/src\/setup\/toolbelt\/\*\*`\. No other block changes these paths, apart from what the next line names\. The exception is a contract change, /);
  assert.match(around, /- \*\*Inside them, and not its own\*\*: `crates\/hive-mcp\/src\/connectors\/\*\*` \(B55\), `crates\/hive-mcp\/src\/gateway\/\*\*` \(B66\); shared, each under the rule the map gives for it, `crates\/hive-mcp\/Cargo\.toml`, `crates\/hive-mcp\/src\/lib\.rs`\./);
});

test("the paths of a block are written in the map and not in the block", () => {
  for (const f of fs.readdirSync(path.join(here, "blocks"))) assert.doesNotMatch(fs.readFileSync(path.join(here, "blocks", f), "utf8"), /^\s*owns:/m, f);
});
