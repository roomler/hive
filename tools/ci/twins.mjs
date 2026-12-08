// Usage: node tools/ci/twins.mjs
//
// Holds that every example in the documentation of the crates that is fenced as `compile_fail` has
// a twin: an example in the same doc that rustdoc compiles, and that has the same lines but for one
// run. That run is what the example refuses. It has one line or more in the example that does not
// compile, and any number of lines or none in its twin, and the lines that the two share hold one
// that is not empty. `just twins` calls the script, and CI calls that.
//
// On the pinned toolchain rustdoc does not hold such an example to the error code in its fence. It
// passes where the example fails for any reason, so after a rename it stays green for the wrong
// one. The twin closes the larger half of that: where a name of the example goes stale, the twin
// stops compiling and the examples fail. The refused line itself can still go stale while the rest
// compiles. That is held by the one who writes the example, who writes the refused line once where
// it is allowed. A line right beside the refused ones that was mended in the twin alone counts as
// part of the one run, and the script does not see it: nothing marks where the run ends.
// docs/testing.md says the rule.
//
// The script reads every `.rs` file under crates/, passing over folders named `target` and
// `node_modules`. A doc is one run of line comments of the same kind on lines that follow each
// other, `///` for the item below or `//!` for the module around, so the doc of one item or of one
// module. `////` is no doc. A line of a doc is compared as it stands in the fence, without the
// marker and one space after it, a hidden line (`# `) included, and a line ends with `\n` or with
// `\r\n` alike. An example is a fence of three or more backticks or tildes. Its words, split at
// commas and spaces, say what rustdoc does with it: an example with `compile_fail` is one that does
// not compile, and one is compiled where it has no word or only these: `rust`, `no_run`,
// `should_panic`, `test_harness`, `standalone_crate`, an edition and an error code. One with
// `ignore`, `text`, another language or any other word is not compiled, and counts as no twin.
//
// Ends with 1 where an example has no twin, and says for each the file, the line of its fence, the
// rule it breaks and what to do.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isMain } from "./main.mjs";

// A line of a doc: its marker, and the rest of the line after the marker and one space.
const DOC = /^\s*(\/\/\/(?!\/)|\/\/!) ?(.*)$/;
// The opening of a fence, and its words. A fence of backticks has none in its words.
const OPENING = /^(\s*)(`{3,}|~{3,})(.*)$/;
// The words of a fence that rustdoc compiles as Rust.
const COMPILED = /^(rust|no_run|should_panic|test_harness|standalone_crate|edition\d{4}|E\d{4})$/;

// The words of a fence, as rustdoc splits them.
const wordsOf = (info) => info.split(/[\s,]+/).filter(Boolean);

// What rustdoc does with an example of these words: "refused" for one that does not compile,
// "compiled" for one that it compiles, and null for one that it does not compile at all.
export function kindOf(words) {
  if (words.includes("compile_fail")) return "refused";
  return words.every((word) => COMPILED.test(word)) ? "compiled" : null;
}

// The docs of a source file, each with its examples. A doc has the line of its first comment, and
// an example has the line of its fence, its words, its kind and its lines, each with its own line in
// the file. Lines are counted from 1.
export function docsOf(text) {
  const docs = [];
  let doc = null;
  text.split(/\r?\n/).forEach((raw, index) => {
    const found = raw.match(DOC);
    if (!found || (doc && doc.marker !== found[1])) doc = null;
    if (!found) return;
    if (!doc) docs.push((doc = { marker: found[1], line: index + 1, lines: [] }));
    doc.lines.push({ line: index + 1, text: found[2] });
  });
  return docs.map(({ line, lines }) => ({ line, examples: examplesOf(lines) }));
}

// The examples among the lines of one doc. A fence that is not closed runs to the end of the doc.
function examplesOf(lines) {
  const examples = [];
  let open = null;
  for (const { line, text } of lines) {
    if (open) {
      const closing = text.match(/^\s*(`{3,}|~{3,})\s*$/);
      if (closing && closing[1][0] === open.fence[0] && closing[1].length >= open.fence.length) {
        examples.push(open.example);
        open = null;
      } else open.example.lines.push({ line, text });
      continue;
    }
    const opening = text.match(OPENING);
    if (!opening || (opening[2][0] === "`" && opening[3].includes("`"))) continue;
    const words = wordsOf(opening[3]);
    open = { fence: opening[2], example: { line, words, kind: kindOf(words), lines: [] } };
  }
  if (open) examples.push(open.example);
  return examples;
}

// The longest common subsequence of two lists of lines, as the pairs of indices that it matches.
function common(a, b) {
  const size = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) size[i][j] = a[i] === b[j] ? size[i + 1][j + 1] + 1 : Math.max(size[i + 1][j], size[i][j + 1]);
  const pairs = [];
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (a[i] === b[j]) pairs.push([i++, j++]);
    else if (size[i + 1][j] >= size[i][j + 1]) i++;
    else j++;
  }
  return pairs;
}

// How the lines of an example that does not compile stand to those of a compiled one. `before` and
// `after` are the lines that the two share at the start and at the end, and `refused` and `allowed`
// what is left between them in each, and `shared` counts the lines of the start and the end that
// are not empty. The two differ in one run alone where what is left shares no line. Where it does
// share one, the two also differ around it: `places` are then the indices in the refused example at
// which each run of differences starts, and `size` counts the lines of either that are not shared.
// A twin shares a line that is not empty, since a twin that shares none holds no name of the example.
export function compare(refused, twin) {
  const most = Math.min(refused.length, twin.length);
  let before = 0;
  while (before < most && refused[before] === twin[before]) before++;
  let after = 0;
  while (before + after < most && refused[refused.length - 1 - after] === twin[twin.length - 1 - after]) after++;
  const left = refused.slice(before, refused.length - after);
  const right = twin.slice(before, twin.length - after);
  const pairs = common(left, right);
  const places = [before];
  pairs.forEach(([i, j], k) => {
    const next = pairs[k + 1];
    const end = next ? [next[0], next[1]] : [left.length, right.length];
    if (end[0] > i + 1 || end[1] > j + 1) places.push(before + i + 1);
  });
  const shared = [...refused.slice(0, before), ...refused.slice(refused.length - after)].filter((line) => line.trim() !== "").length;
  return { before, after, refused: left.length, allowed: right.length, shared, places, size: left.length + right.length - 2 * pairs.length, one: !pairs.length && left.length > 0 && shared > 0 };
}

// What to do, said once at the end of every problem.
export const NEXT = "Write the twin as the same lines with the refused ones left out or changed, and nothing else changed, in a fence that rustdoc compiles: no word, or `rust`, also with `no_run` or `should_panic`. docs/testing.md says the rule.";

// The problems of one source file, each a text that starts with the file and the line of the fence.
export function problemsOf(text, file) {
  const problems = [];
  for (const doc of docsOf(text)) {
    const compiled = doc.examples.filter((example) => example.kind === "compiled");
    for (const example of doc.examples.filter((e) => e.kind === "refused")) {
      const at = `${file}:${example.line}`;
      const lines = example.lines.map((l) => l.text);
      if (!compiled.length) {
        const others = doc.examples.filter((e) => e.kind === null);
        const besides = others.length ? ` Its doc holds ${others.length === 1 ? "an example" : "examples"} that rustdoc does not compile, which ${others.length === 1 ? "counts" : "count"} as no twin: ${others.map((e) => `line ${e.line} (\`${e.words.join(",")}\`)`).join(", ")}.` : "";
        problems.push(`${at}: the example that does not compile has no twin. Its doc, from line ${doc.line}, holds no example that rustdoc compiles.${besides} ${NEXT}`);
        continue;
      }
      const near = compiled
        .map((twin) => ({ twin, how: compare(lines, twin.lines.map((l) => l.text)) }))
        .sort((x, y) => x.how.size - y.how.size || Math.abs(x.twin.line - example.line) - Math.abs(y.twin.line - example.line) || x.twin.line - y.twin.line);
      if (near.some(({ how }) => how.one)) continue;
      const { twin, how } = near[0];
      const lineAt = (index) => (index < example.lines.length ? example.lines[index].line : example.lines.length ? example.lines.at(-1).line + 1 : example.line + 1);
      const where = !how.refused
        ? `every line of it stands in the nearest, at line ${twin.line}, so it refuses nothing that the twin allows${how.allowed ? `: the twin only adds lines, at line ${lineAt(how.before)}` : ": the two are the same"}.`
        : how.places.length === 1
          ? `the nearest, at line ${twin.line}, shares no line with it that is not empty, so it holds no name of the example.`
          : `the nearest, at line ${twin.line}, differs from it at line ${lineAt(how.places[0])} and again at line ${lineAt(how.places[1])}.`;
      problems.push(`${at}: the example that does not compile has no twin that differs from it in one run of lines alone: ${where} ${NEXT}`);
    }
  }
  return problems;
}

// The source files under a folder, as paths from `root` with `/` between names, in a fixed order.
export function sourcesUnder(root, folder) {
  const found = [];
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory() && entry.name !== "target" && entry.name !== "node_modules") walk(full);
      else if (entry.isFile() && entry.name.endsWith(".rs")) found.push(path.relative(root, full).split(path.sep).join("/"));
    }
  };
  walk(path.join(root, folder));
  return found.sort();
}

// The examples that do not compile under crates/ of a checkout, and the problems among them.
export function check(root) {
  let examples = 0;
  const problems = [];
  for (const file of sourcesUnder(root, "crates")) {
    const text = fs.readFileSync(path.join(root, file), "utf8");
    for (const doc of docsOf(text)) examples += doc.examples.filter((e) => e.kind === "refused").length;
    problems.push(...problemsOf(text, file));
  }
  return { examples, problems };
}

if (isMain(import.meta.url)) {
  const { examples, problems } = check(path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", ".."));
  for (const problem of problems) console.error(problem);
  console.log(problems.length ? `${problems.length} of ${examples} examples that do not compile have no twin.` : `Each of the ${examples} examples that do not compile has its twin.`);
  process.exit(problems.length ? 1 : 0);
}
