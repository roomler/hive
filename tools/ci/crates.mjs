// Usage: node tools/ci/crates.mjs <all | none | name,name,...>
//
// Turns the crates that a change touches into the packages that cargo builds and tests: each named
// crate, and every crate of the workspace that depends on one of them, through any number of
// crates in between. Prints the flags for cargo, `--workspace` or `-p a -p b`, and writes them
// where the later steps of the job read them ($GITHUB_OUTPUT): `flags`, the names as `crates`, and
// `doc`, the flags for the examples in the documentation, which only a crate with a library has.
//
// The crates and what they depend on come from cargo itself: `cargo metadata --no-deps`.
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

// The names of the affected packages, sorted, or null where the whole workspace is meant. A name
// that the workspace does not have is a crate that the change removed or renamed, and then nobody
// can say what depended on it, so the whole workspace is meant.
export function affected(metadata, names) {
  const members = new Set(metadata.packages.map((p) => p.name));
  if (names.some((n) => !members.has(n))) return null;
  // A dependency that cargo reads from a path has no source. Only those can be crates of the workspace.
  const users = new Map([...members].map((n) => [n, []]));
  for (const p of metadata.packages) for (const d of p.dependencies) if (d.source === null && members.has(d.name)) users.get(d.name).push(p.name);
  const found = new Set(names);
  const queue = [...names];
  while (queue.length) for (const user of users.get(queue.pop())) if (!found.has(user)) (found.add(user), queue.push(user));
  return found.size === members.size ? null : [...found].sort();
}

export const flagsOf = (packages) => (packages === null ? "--workspace" : packages.map((p) => `-p ${p}`).join(" "));

// The flags for `cargo test --doc`. Cargo refuses a package by name that has no target with
// examples to run, and passes over it where the whole workspace is asked for.
export const docFlagsOf = (metadata, packages) => (packages === null ? "--workspace" : flagsOf(packages.filter((n) => metadata.packages.find((p) => p.name === n).targets.some((t) => t.doctest))));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const asked = process.argv[2];
  if (!asked || !/^(all|none|[A-Za-z0-9_-]+(,[A-Za-z0-9_-]+)*)$/.test(asked)) {
    console.error("Usage: node tools/ci/crates.mjs <all | none | name,name,...>");
    process.exit(2);
  }
  let packages = [];
  let metadata = null;
  if (asked !== "none") {
    // On Windows cargo is a program with the ending .exe, which the system finds by the bare name.
    metadata = JSON.parse(execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], { encoding: "utf8", maxBuffer: 1 << 28 }));
    packages = asked === "all" ? null : affected(metadata, asked.split(","));
  }
  const names = packages === null ? metadata.packages.map((p) => p.name).sort() : packages;
  const flags = packages !== null && !packages.length ? "" : flagsOf(packages);
  const doc = metadata ? docFlagsOf(metadata, packages) : "";
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `flags=${flags}\ndoc=${doc}\ncrates=${packages === null ? "all" : names.join(",")}\n`);
  console.log(flags || "No crate is built.");
  if (packages !== null && names.length) console.log(`${names.length} of ${metadata.packages.length} crates: ${names.join(", ")}.`);
}
