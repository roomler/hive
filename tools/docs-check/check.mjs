// Usage: node tools/docs-check/check.mjs [links] [diagrams] [--root <folder>]
//
// Holds the Markdown pages of the repository against two rules, or against the one that is named:
//   links      every relative link leads to a file or a folder of the repository, and its anchor to
//              a heading of that page. A link to another site is not followed
//   diagrams   every Mermaid diagram parses, with Mermaid's own parser
//
// The pages are the Markdown files that git tracks, and those it would track: a new page counts
// before it is committed. Ends with 0 where all holds, with 1 where a page breaks a rule, and with
// 2 where the check could not run. `diagrams` needs the packages of this folder: `just docs-tools`.
// With --root the pages of another checkout are read, which is how the tests of this check use it.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { check } from "./pages.mjs";

const argv = process.argv.slice(2);
const at = argv.indexOf("--root");
if (at >= 0 && argv[at + 1] === undefined) {
  console.error("--root is followed by a folder.");
  process.exit(2);
}
const root = at >= 0 ? path.resolve(argv[at + 1]) : path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const asked = at >= 0 ? [...argv.slice(0, at), ...argv.slice(at + 2)] : argv;
const KINDS = ["links", "diagrams"];
const unknown = asked.find((a) => !KINDS.includes(a));
if (unknown !== undefined) {
  console.error(`${unknown} is no check of the docs. There are: ${KINDS.join(", ")}.`);
  process.exit(2);
}
const kinds = asked.length ? asked : KINDS;

// Every path of the repository as git has it, with / between the names: the files it tracks and
// the new ones it does not ignore, without those that are gone from the working tree.
function tree() {
  // What git says on an error is kept from the terminal, and the first line of it is shown below.
  const list = (...argv) => execFileSync("git", ["-c", "core.quotePath=false", "ls-files", "-z", ...argv], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] }).split("\0").filter(Boolean);
  const gone = new Set(list("--deleted"));
  return [...new Set([...list("--cached"), ...list("--others", "--exclude-standard")])].filter((f) => !gone.has(f)).sort();
}

let files;
try {
  files = tree();
} catch (e) {
  console.error(`The files of the repository could not be listed: ${String(e.stderr || e.message).trim().split(/\r?\n/)[0]}`);
  process.exit(2);
}
const pages = new Map(files.filter((f) => f.toLowerCase().endsWith(".md")).map((f) => [f, fs.readFileSync(path.join(root, f), "utf8")]));
const result = check(pages, files);
// A page that cannot be read to its end hides its diagrams as well, so that is said for either check.
const problems = result.problems.filter((p) => p.kind === "page" || kinds.includes("links"));

if (kinds.includes("diagrams")) {
  let diagrams;
  try {
    diagrams = await import("./diagrams.mjs");
    await diagrams.load();
  } catch (e) {
    console.error(`The diagrams could not be checked: ${e.message}`);
    process.exit(2);
  }
  const indent = (text) => text.split("\n").map((l) => `      ${l}`).join("\n");
  for (const [page, s] of result.read) {
    for (const d of s.diagrams) {
      const r = await diagrams.parse(d.text);
      if (r.problem) problems.push({ page, line: d.line, text: `the Mermaid diagram does not parse:\n${indent(r.problem)}` });
    }
  }
}

problems.sort((a, b) => (a.page < b.page ? -1 : a.page > b.page ? 1 : a.line - b.line));
for (const p of problems) console.log(`${p.page}:${p.line}: ${p.text}`);
const counted = [`${result.pages} pages`];
if (kinds.includes("links")) counted.push(`${result.links} links inside the repository`);
if (kinds.includes("diagrams")) counted.push(`${result.diagrams} diagrams`);
const list = `${counted.slice(0, -1).join(", ")} and ${counted[counted.length - 1]}`;
if (problems.length) {
  console.log(`\n${list}. ${problems.length} ${problems.length === 1 ? "place does" : "places do"} not hold.`);
  process.exit(1);
}
const holds = [];
if (kinds.includes("links")) holds.push("every link resolves");
if (kinds.includes("diagrams")) holds.push("every diagram parses");
const sentence = holds.join(" and ");
console.log(`${list}. ${sentence[0].toUpperCase()}${sentence.slice(1)}.`);
