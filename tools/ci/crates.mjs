// Usage: node tools/ci/crates.mjs <all | none | name,name,...> [hive | others]
//
// Turns the crates that a change touches into the packages that cargo builds and tests: each named
// crate, every crate of the workspace that depends on one of them, through any number of crates in
// between, and each crate whose program the tests of one of those run (`PROGRAMS`). Prints the
// flags for cargo, `--workspace` or `-p a -p b`, and writes them where the later steps of the job
// read them ($GITHUB_OUTPUT): `flags`, the names as `crates`, and `doc`, the flags for the examples
// in the documentation, which only a crate with a library has. With a part of the crates named
// (`PARTS`), it writes `tests` as well, the flags for the chosen crates of that part, whose tests a
// shard builds and runs. Where no chosen crate has examples, or none is of the part, `doc` or
// `tests` is the word `none`. Neither is ever empty, so an empty value is always a mistake, as a
// step that reads an output by a wrong name makes it, and what reads it does not take it for "none".
//
// The crates and what they depend on come from cargo itself: `cargo metadata --no-deps`. It ends
// with 1 where a package under crates/ lives in a folder that does not bear its name.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { isMain } from "./main.mjs";

// The crates whose programs the tests of a crate run, by the name of that crate. Cargo builds the
// programs of a crate where it builds the tests of that crate, and not where it builds its library
// alone for the tests of another, so a crate here is chosen with the one that names it, and its
// tests run too. The tests of hive run the fake harness of hive-testkit
// (crates/hive/tests/skeleton.rs).
// Without it, the test built the program itself, every crate that it needs, into a target folder
// of its own (crates/hive-testkit/src/fake/args.rs): that took minutes, on Windows more than the
// three that nextest gives a test, for a change to a crate that hive depends on and the kit does not.
export const PROGRAMS = new Map([["hive", ["hive-testkit"]]]);

// The two parts by which the shards of the test job divide the crates, so that a shard builds the
// test programs of its own part alone. `hive` holds the crates named here, and `others` every other
// crate of the workspace, a new one too. The crates of `hive` hold most of the tests and most of
// what they build. Three things tie a crate to `hive`, and a test holds the last two:
// - its tests take long to build or to run, as those of hive and of the test kit do,
// - its tests run the fake harness of the kit, whose program cargo builds with the tests of the kit
//   alone, as those of hive-claude do,
// - hive or the kit turns a feature of it on that no crate of `others` turns on, as hive does for
//   hive-vault: its tests would run without the feature in the other part.
export const PARTS = ["hive", "others"];
export const HIVE_PART = ["hive", "hive-claude", "hive-testkit", "hive-vault"];
export const partOf = (names, part) => names.filter((name) => HIVE_PART.includes(name) === (part === "hive"));

// The names of the affected packages, sorted, or null where the whole workspace is meant. A name
// that the workspace does not have is a crate that the change removed or renamed, and then nobody
// can say what depended on it, so the whole workspace is meant. A crate whose program the tests of
// an affected crate run is chosen as well, and the crates that depend on it are not: its tests are
// built for its program, and they run as the tests of a chosen crate do.
export function affected(metadata, names) {
  const members = new Set(metadata.packages.map((p) => p.name));
  if (names.some((n) => !members.has(n))) return null;
  // A dependency that cargo reads from a path has no source. Only those can be crates of the workspace.
  const users = new Map([...members].map((n) => [n, []]));
  for (const p of metadata.packages) for (const d of p.dependencies) if (d.source === null && members.has(d.name)) users.get(d.name).push(p.name);
  const found = new Set(names);
  const queue = [...names];
  while (queue.length) for (const user of users.get(queue.pop())) if (!found.has(user)) (found.add(user), queue.push(user));
  for (const name of [...found]) for (const program of PROGRAMS.get(name) || []) if (members.has(program)) found.add(program);
  return found.size === members.size ? null : [...found].sort();
}

// The packages of the workspace under crates/ that live in a folder of another name, each with a
// text. The coverage check tells crates apart by their folder, crates/<name>/src/, and holds the
// crates whose tests ran by their package names, so the two names are one.
export function misplaced(metadata) {
  const problems = [];
  for (const p of metadata.packages) {
    const folder = path.relative(metadata.workspace_root, path.dirname(p.manifest_path)).split(path.sep).join("/");
    const inside = folder.match(/^crates\/(.+)$/);
    if (inside && inside[1] !== p.name) problems.push(`The package ${p.name} lives in crates/${inside[1]}. A crate's folder bears the name of its package, crates/${p.name}, because the coverage check tells crates apart by their folder.`);
  }
  return problems;
}

// The word for a list of crates that is rightly empty.
export const NONE = "none";

export const flagsOf = (packages) => (packages === null ? "--workspace" : packages.map((p) => `-p ${p}`).join(" "));

// The flags for `cargo test --doc`. Cargo refuses a package by name that has no target with
// examples to run, and passes over it where the whole workspace is asked for.
export const docFlagsOf = (metadata, packages) => (packages === null ? "--workspace" : flagsOf(packages.filter((n) => metadata.packages.find((p) => p.name === n).targets.some((t) => t.doctest))));

if (isMain(import.meta.url)) {
  const [asked, part, ...more] = process.argv.slice(2);
  if (more.length || (part !== undefined && !PARTS.includes(part)) || !asked || !/^(all|none|[A-Za-z0-9_-]+(,[A-Za-z0-9_-]+)*)$/.test(asked)) {
    console.error("Usage: node tools/ci/crates.mjs <all | none | name,name,...> [hive | others]");
    process.exit(2);
  }
  let packages = [];
  let metadata = null;
  if (asked !== "none") {
    // On Windows cargo is a program with the ending .exe, which the system finds by the bare name.
    metadata = JSON.parse(execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], { encoding: "utf8", maxBuffer: 1 << 28 }));
    const problems = misplaced(metadata);
    if (problems.length) {
      for (const p of problems) console.error(p);
      process.exit(1);
    }
    packages = asked === "all" ? null : affected(metadata, asked.split(","));
  }
  const names = packages === null ? metadata.packages.map((p) => p.name).sort() : packages;
  const flags = packages !== null && !packages.length ? "" : flagsOf(packages);
  const doc = (metadata && docFlagsOf(metadata, packages)) || NONE;
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `flags=${flags}\ndoc=${doc}\ncrates=${packages === null ? "all" : names.join(",")}\n${part ? `tests=${flagsOf(partOf(names, part)) || NONE}\n` : ""}`);
  console.log(flags || "No crate is built.");
  if (packages !== null && names.length) console.log(`${names.length} of ${metadata.packages.length} crates: ${names.join(", ")}.`);
  if (part) console.log(`Of the part ${part}, whose tests this shard builds: ${partOf(names, part).join(", ") || "none"}.`);
}
