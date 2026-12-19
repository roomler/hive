// The coverage ledger: every thing that the design names, by the test that holds it or by the
// written reason why none does (docs/testing.md, the coverage ledger).
//
// Usage: node tools/ledger/ledger.mjs write [--out <file>] | check
//
// `write` writes the page of the ledger, docs/testing/ledger.md, whole from the sources of this
// checkout, or to the file that --out names. `check` writes nothing: it ends with 1 where the page
// in the checkout is not what `write` would write. Both end with 1 where a thing of a row that
// holds is missing, with neither evidence nor a reason, or where a line `Ledger:` names no thing,
// and with 2 where a source does not read. A source that does not read never gives an empty row.
//
// The test of a pull request holds the second half alone, from the sources: every thing has a test
// or a written reason. The page itself lists every skipped test and every line of a checklist, so
// almost every change would have to write it, and two changes in one group of the merge queue would
// each fail the other. The lane `ledger` of the night (tools/nightly/lane.mjs) runs `check`, and a
// page that differs fails it and keeps its ticket until a change in the name of block B23 writes it.
//
// Each row reads its things from one source of the code or the docs, and its evidence from the
// files that hold them: the tests, the fixtures, the examples and the stored output. A thing with no
// evidence of its own is held by a line in the files of the block that owns it, in a comment or in
// prose: `Ledger: <row>: <thing>` names the file that holds the line as its evidence, and
// `Ledger: <row>: <thing>: untested: <reason>` gives the reason why no test holds it. The rows
// `skipped` and `line` only list: they fail nothing.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";
import { isMain } from "../ci/main.mjs";

/** The page of the ledger, from the root of the checkout. */
export const PAGE = "docs/testing/ledger.md";

/** The rows of the ledger, in the order of the page. */
export const ROWS = ["kind", "route", "command", "hook", "definition", "capability", "skipped", "line"];

/** The rows that list and fail nothing. */
export const LISTS = ["skipped", "line"];

/** The source of each row that reads its things from one file. */
export const SOURCES = {
  kind: "crates/hive-core/golden/ledger.txt",
  route: "crates/hive-api/openapi.json",
  command: "docs/architecture.md",
  hook: "crates/hive-claude/src/hooks/point.rs",
  definition: "crates/hive-registry/src/kinds/mod.rs",
  capability: "crates/hive-testkit/src/suite.rs",
};

const GOLDEN = "crates/hive-core/golden/";
const EXAMPLES = "crates/hive-testkit/src/mock_api/examples/";
const SNAPSHOTS = "crates/hive/fixtures/cli/";
const SKETCHES = "crates/hive-registry/tests/sketches.txt";
const SEEDED = "crates/hive-registry/fixtures/seeded/expected.txt";
const METHODS = ["get", "put", "post", "delete", "patch"];

/** A source that does not read: the ledger ends with 2. */
export class Unread extends Error {}

const unread = (file, what) => {
  throw new Unread(`${file}: ${what}`);
};

// ---------------------------------------------------------------------------------------------
// The tree

/**
 * The files of a checkout as git has them, with / between the names: those it tracks and the new
 * ones it does not ignore, without those that are gone, so that a new test counts before it is
 * committed.
 * @param {string} root
 */
export function treeOf(root) {
  const list = (...argv) =>
    execFileSync("git", ["-c", "core.quotePath=false", "ls-files", "-z", ...argv], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 })
      .split("\0")
      .filter(Boolean);
  const gone = new Set(list("--deleted"));
  const files = [...new Set([...list("--cached"), ...list("--others", "--exclude-standard")])].filter((f) => !gone.has(f)).sort();
  return treeFrom(files, (file) => fs.readFileSync(path.join(root, file)));
}

/**
 * A tree of files given in memory, as the tests give one: path to text.
 * @param {Record<string, string>} texts
 */
export const memoryTree = (texts) => treeFrom(Object.keys(texts).sort(), (file) => Buffer.from(texts[file], "utf8"));

/**
 * @param {string[]} files sorted
 * @param {(file: string) => Buffer} bytes
 */
function treeFrom(files, bytes) {
  const cache = new Map();
  /** The text of a file with LF line endings, or null for a file that is not text. */
  const text = (file) => {
    if (!cache.has(file)) {
      const b = bytes(file);
      cache.set(file, b.subarray(0, 8000).includes(0) ? null : b.toString("utf8").replace(/\r\n/g, "\n"));
    }
    return cache.get(file);
  };
  const has = new Set(files);
  /** The text of a source of a row, which has to be there. */
  const source = (file) => {
    if (!has.has(file)) unread(file, "is not in the checkout");
    const t = text(file);
    if (t === null) unread(file, "is not text");
    return t;
  };
  return { files, has: (file) => has.has(file), text, source };
}

/**
 * The texts of the tests: every file under `tests/` of a crate, the scenarios of the kit, the tests
 * of the web UI, and of a source file of a crate its module of tests, from `#[cfg(test)]` before a
 * `mod` with a body. A source file that is a module of tests is read whole.
 */
export function testsOf(tree) {
  const out = [];
  for (const file of tree.files) {
    let part = null;
    if (/^crates\/[^/]+\/tests\//.test(file) && file.endsWith(".rs")) part = "whole";
    else if (file.startsWith("crates/hive-testkit/scenarios/")) part = "whole";
    else if (/^ui\/(tests\/|src\/.*\.test\.ts$)/.test(file)) part = "whole";
    else if (/^crates\/[^/]+\/src\/.*\.rs$/.test(file)) part = /(^|\/)tests(\.rs$|\/)|_tests\.rs$/.test(file) ? "whole" : "module";
    if (part === null) continue;
    const text = tree.text(file);
    if (text === null) continue;
    if (part === "whole") out.push({ file, text });
    else {
      const at = text.search(/#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{/);
      if (at >= 0) out.push({ file, text: text.slice(at) });
    }
  }
  return out;
}

/** The first file of the list whose text the test takes, or null. */
const firstOf = (texts, take) => {
  for (const { file, text } of texts) if (take(text)) return file;
  return null;
};

const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Rust text with its comments blanked, and its strings and characters too where `strings` is set:
 * each blanked character becomes a space and each end of line stays, so that an offset and a line
 * of the result are those of the text. A string is read past either way, so that `//` in a string
 * starts no comment.
 * @param {string} text
 * @param {boolean} strings
 */
export function blank(text, strings = true) {
  const out = text.split("");
  const n = text.length;
  const wipe = (from, to) => {
    for (let k = Math.max(from, 0); k < Math.min(to, n); k++) if (out[k] !== "\n") out[k] = " ";
  };
  const RAW = /b?r(#*)"/y;
  let i = 0;
  while (i < n) {
    const c = text[i];
    const d = text[i + 1];
    if (c === "/" && d === "/") {
      const j = text.indexOf("\n", i) < 0 ? n : text.indexOf("\n", i);
      wipe(i, j);
      i = j;
      continue;
    }
    if (c === "/" && d === "*") {
      let depth = 1;
      let j = i + 2;
      while (j < n && depth) {
        if (text[j] === "/" && text[j + 1] === "*") (depth++, (j += 2));
        else if (text[j] === "*" && text[j + 1] === "/") (depth--, (j += 2));
        else j++;
      }
      wipe(i, j);
      i = j;
      continue;
    }
    RAW.lastIndex = i;
    const raw = (c === "r" || c === "b") && !/\w/.test(text[i - 1] ?? "") ? RAW.exec(text) : null;
    if (raw) {
      const close = text.indexOf(`"${raw[1]}`, RAW.lastIndex);
      const j = close < 0 ? n : close + 1 + raw[1].length;
      if (strings) wipe(RAW.lastIndex, j - 1 - raw[1].length);
      i = j;
      continue;
    }
    if (c === '"') {
      let j = i + 1;
      while (j < n && text[j] !== '"') j += text[j] === "\\" ? 2 : 1;
      if (strings) wipe(i + 1, j);
      i = j + 1;
      continue;
    }
    if (c === "'" && (d === "\\" || text[i + 2] === "'")) {
      const j = d === "\\" ? text.indexOf("'", i + 3) : i + 2;
      if (j < 0 || j - i > 12) {
        i++;
        continue;
      }
      if (strings) wipe(i + 1, j);
      i = j + 1;
      continue;
    }
    i++;
  }
  return out.join("");
}

// ---------------------------------------------------------------------------------------------
// The lines `Ledger:`

const TAG = new RegExp(`Ledger: (${ROWS.join("|")}):(?: (.*))?$`);

/**
 * The lines `Ledger:` of a text: `Ledger: <row>: <thing>` and `Ledger: <row>: <thing>: untested:
 * <reason>`, each to the end of its line. A line of a known row that names no thing, or names
 * `untested:` without a reason, is a problem.
 * @param {string} text
 * @param {string} file
 */
export function tagsOf(text, file = "") {
  const tags = [];
  const problems = [];
  text.split("\n").forEach((line, i) => {
    const m = TAG.exec(line.trimEnd());
    if (!m) return;
    const [, row, rest = ""] = m;
    const r = /^([^\s:]+)(?:: untested: (\S.*))?$/.exec(rest.trim());
    if (!r) {
      problems.push(`${file}:${i + 1}: a line Ledger: names evidence, as Ledger: ${row}: <thing>, or a reason after untested:, as Ledger: ${row}: <thing>: untested: <reason>`);
      return;
    }
    tags.push(r[2] === undefined ? { row, thing: r[1], file, line: i + 1 } : { row, thing: r[1], file, line: i + 1, reason: r[2] });
  });
  return { tags, problems };
}

/** The endings of the files that may hold a line `Ledger:`: code, docs and the text of a fixture, where a comment can stand. */
export const TAGGED = /\.(rs|md|mjs|js|ts|vue|css|toml|ya?ml|txt|sh|ps1)$/;

/**
 * The lines `Ledger:` of the tree, in the files that may hold one, but in the page and in the
 * tools of the ledger, which name them as examples.
 */
export function treeTagsOf(tree) {
  const tags = [];
  const problems = [];
  for (const file of tree.files) {
    if (file === PAGE || file.startsWith("tools/ledger/") || !TAGGED.test(file)) continue;
    const text = tree.text(file);
    if (text === null || !text.includes("Ledger: ")) continue;
    const got = tagsOf(text, file);
    tags.push(...got.tags);
    problems.push(...got.problems);
  }
  return { tags, problems };
}

// ---------------------------------------------------------------------------------------------
// The rows

/**
 * A thing: its name, what the page says of it, the block that it waits for if it is not built
 * yet, its evidence by the column of the row (a file or null), and a reason that its source gives.
 * @typedef {{ name: string, about?: string, waits?: string, evidence: Record<string, string|null>, reason?: string }} Thing
 */

/**
 * A row from its things, the evidence of the lines `Ledger:` and their reasons: each thing with its
 * state, and the things that are missing.
 * @param {Thing[]} things
 * @param {Map<string, string>} evidence the thing to the file of a line `Ledger: <row>: <thing>`
 * @param {Map<string, string>} reasons the thing to the reason of its line `untested:`
 */
export function rowOf(things, evidence = new Map(), reasons = new Map()) {
  const lines = [];
  const missing = [];
  for (const t of things) {
    const files = { ...t.evidence };
    if (evidence.has(t.name)) files.line = evidence.get(t.name);
    const tested = Object.values(files).some((f) => f);
    const reason = reasons.get(t.name) ?? t.reason;
    let state;
    if (t.waits) state = `waits for ${t.waits}`;
    else if (tested) state = "tested";
    else if (reason) state = `untested: ${reason}`;
    else {
      state = "missing";
      missing.push(t.name);
    }
    lines.push({ ...t, evidence: files, state });
  }
  return { lines, missing };
}

/** The kinds: the current version of each kind of the ledger of kinds, by its golden file. */
export function kindsOf(tree) {
  const file = SOURCES.kind;
  const current = new Map();
  tree
    .source(file)
    .split("\n")
    .forEach((line, i) => {
      if (!line.trim() || line.startsWith("#")) return;
      const f = line.trim().split(/\s+/);
      if (f.length !== 5 || !/^[1-9]\d*$/.test(f[2]) || !f[1].startsWith(f[0] + ".")) unread(file, `line ${i + 1} is not a line of a kind: family, kind, version, two hashes`);
      const [family, kind, version] = [f[0], f[1], Number(f[2])];
      if (!current.has(kind) || current.get(kind).version < version) current.set(kind, { family, version });
    });
  if (!current.size) unread(file, "holds no kind");
  return [...current].map(([kind, { family, version }]) => {
    const golden = `${GOLDEN}${kind}/v${version}.jsonl`;
    return { name: kind, about: `${family}, version ${version}`, evidence: { golden: tree.has(golden) ? golden : null } };
  });
}

/**
 * The pattern of the path of a route in the text of a test: each `{parameter}` matches any one
 * name, and the path ends where no name or `/` goes on.
 * @param {string} route
 */
export const routePattern = (route) =>
  new RegExp(
    route
      .split(/\{[^}]*\}/)
      .map(escape)
      .join("[^/\\s\"'`?#]+") + "(?![\\w/{-])",
  );

/** The routes: each operation of the document of the API, by its example and a test that names its path. */
export function routesOf(tree, tests) {
  const file = SOURCES.route;
  let doc;
  try {
    doc = JSON.parse(tree.source(file));
  } catch (e) {
    if (e instanceof Unread) throw e;
    unread(file, `does not parse: ${e.message}`);
  }
  if (!doc || typeof doc.paths !== "object" || !doc.paths) unread(file, "has no paths");
  const things = [];
  for (const [route, item] of Object.entries(doc.paths)) {
    for (const method of METHODS) {
      const op = item[method];
      if (!op) continue;
      if (typeof op.operationId !== "string") unread(file, `${method.toUpperCase()} ${route} has no operationId`);
      const example = `${EXAMPLES}${op.operationId}.json`;
      const pattern = routePattern(route);
      things.push({
        name: op.operationId,
        about: `${method.toUpperCase()} \`${route}\``,
        evidence: { example: tree.has(example) ? example : null, test: firstOf(tests, (t) => pattern.test(t)) },
      });
    }
  }
  if (!things.length) unread(file, "has no operation");
  return things;
}

/**
 * The commands: each row of the table of commands of the architecture that says it is in the
 * binary, by its stored output and a test that runs it. A row that is not in the binary waits for
 * its block.
 */
export function commandsOf(tree, tests) {
  const file = SOURCES.command;
  const lines = tree.source(file).split("\n");
  const head = lines.findIndex((l) => /^\| Command \| Phase \| Block \| In the binary \|/.test(l));
  if (head < 0) unread(file, "has no table of commands with the column In the binary");
  const binary = tests.filter(({ file }) => file.startsWith("crates/hive/") || file.startsWith("crates/hive-testkit/scenarios/"));
  const snapshots = tree.files.filter((f) => f.startsWith(SNAPSHOTS) && f.endsWith(".txt")).map((f) => ({ file: f, text: tree.text(f) ?? "" }));
  const things = [];
  for (const line of lines.slice(head + 2)) {
    if (!line.startsWith("|")) break;
    const cells = line.split("|").slice(1, -1).map((c) => c.trim());
    const m = /^`hive ([a-z][a-z-]*)`$/.exec(cells[0] ?? "");
    if (!m || !/^B\d\d$/.test(cells[2]) || !["yes", "no"].includes(cells[3])) unread(file, `the row ${JSON.stringify(line)} is not a row of a command`);
    const name = m[1];
    const snap = new RegExp(`^-- hive ${escape(name)}(?: |$)`, "m");
    const runs = new RegExp(`(?:[\\[(]|vec!\\[)\\s*"${escape(name)}"\\s*[,\\])]|"hive ${escape(name)}\\b|^\\s*hive ${escape(name)}\\b`, "m");
    things.push({
      name,
      about: `phase ${cells[1]}, ${cells[2]}`,
      waits: cells[3] === "no" ? cells[2] : undefined,
      evidence: { snapshot: firstOf(snapshots, (t) => snap.test(t)), test: firstOf(binary, (t) => runs.test(t)) },
    });
  }
  if (!things.length) unread(file, "has no command in its table");
  return things;
}

/** The hooks: each point that the adapter of the harness reads, by a fixture that holds it and a test that names it. */
export function hooksOf(tree, tests) {
  const file = SOURCES.hook;
  const m = /pub const READ: &'static \[Self\] = &\[([^\]]*)\];/.exec(blank(tree.source(file), false));
  if (!m) unread(file, "has no list READ of the points");
  const names = [...m[1].matchAll(/Self::(\w+)/g)].map((x) => x[1]);
  if (!names.length) unread(file, "lists no point in READ");
  const items = m[1].split(",").filter((item) => item.trim());
  if (items.length !== names.length) unread(file, `lists ${items.length} points in READ and the ledger reads ${names.length}: each is written Self::<Point>`);
  const fixtures = tree.files.filter((f) => /^crates\/[^/]+\/fixtures\//.test(f)).map((f) => ({ file: f, text: tree.text(f) ?? "" }));
  const adapter = tests.filter(({ file }) => file.startsWith("crates/hive-claude/"));
  return names.map((name) => {
    const held = new RegExp(`"hook_event_name"\\s*:\\s*"${name}"`);
    const named = new RegExp(`HookPoint::${name}\\b|"${name}"`);
    return { name, evidence: { fixture: firstOf(fixtures, (t) => held.test(t)), test: firstOf(adapter, (t) => named.test(t)) } };
  });
}

/**
 * Whether a path of the seeded fixtures is a file of a kind: a folder or a file named after the
 * kind, or after its plural.
 * @param {string} file
 * @param {string} kind
 */
export const fileOfKind = (file, kind) =>
  file
    .split("/")
    .map((part) => part.replace(/\.[^.]*$/, ""))
    .some((part) => part === kind || part === kind + "s");

/**
 * The kinds of definition file: each `.with(...)` of the kinds of the registry, by a sketch of the
 * docs that loads as it and a seeded file of it that is refused with its message. A `.later(...)`
 * waits for its block. A call of either form that it does not read fails the reader.
 */
export function definitionsOf(tree) {
  const file = SOURCES.definition;
  const text = blank(tree.source(file), false);
  const things = [];
  const loads = tree.has(SKETCHES) ? tree.text(SKETCHES) ?? "" : "";
  const seeded = (tree.has(SEEDED) ? tree.text(SEEDED) ?? "" : "")
    .split("\n")
    .map((l) => l.split(":")[0])
    .filter(Boolean);
  for (const m of text.matchAll(/\.with\((\w+)::\w+\)|\.later\(Later \{\s*kind: "([\w-]+)",\s*block: "(B\d\d)"/g)) {
    if (m[1]) {
      const kind = m[1];
      const sketch = new RegExp(`: loads, ${escape(kind)}$`, "m").test(loads);
      const refused = seeded.some((f) => fileOfKind(f, kind));
      things.push({ name: kind, evidence: { loads: sketch ? SKETCHES : null, refused: refused ? SEEDED : null } });
    } else things.push({ name: m[2], waits: m[3], evidence: { loads: null, refused: null } });
  }
  if (!things.some((t) => !t.waits)) unread(file, "has no kind built with .with(...)");
  const calls = (text.match(/\.(?:with|later)\(/g) || []).length;
  if (calls !== things.length) unread(file, `holds ${calls} calls .with(...) or .later(...) and the ledger reads ${things.length}: each is written .with(module::Kind) or .later(Later { kind: "...", block: "B.." })`);
  return things;
}

/** The names of the functions of the Rust files of the tree, each to the first file that defines it. */
function functionsOf(tree) {
  const at = new Map();
  for (const file of tree.files) {
    if (!file.endsWith(".rs") || !file.startsWith("crates/")) continue;
    for (const m of (tree.text(file) ?? "").matchAll(/\bfn\s+(\w+)/g)) if (!at.has(m[1])) at.set(m[1], file);
  }
  return at;
}

/** The capabilities: each line of the conformance suite, by its tests, its reason, or the block it waits for. */
export function capabilitiesOf(tree) {
  const file = SOURCES.capability;
  const text = tree.source(file);
  const start = text.indexOf("pub const LINES: &[(Capability, Line)] = &[");
  if (start < 0) unread(file, "has no LINES of the capabilities");
  const end = text.indexOf("\n];", start);
  const body = text.slice(start, end < 0 ? undefined : end);
  const parts = body.split(/(?=Capability::\w+,)/).slice(1);
  if (!parts.length) unread(file, "lists no capability in LINES");
  const fns = functionsOf(tree);
  return parts.map((part) => {
    const name = /^Capability::(\w+)/.exec(part)[1];
    const strings = [...part.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((s) => s[1]);
    if (/Line::Tests\(/.test(part)) {
      const found = strings.map((s) => fns.get(s) ?? null);
      return { name, about: `${strings.length} tests`, evidence: { tests: found.every(Boolean) && found.length ? found[0] : null } };
    }
    if (/Line::Elsewhere\(/.test(part)) return { name, reason: strings[0], evidence: { tests: null } };
    const block = /block:\s*"(B\d\d)"/.exec(part);
    if (/Line::Waits\s*\{/.test(part) && block) return { name, waits: block[1], evidence: { tests: null } };
    return unread(file, `the line of ${name} is no Line::Tests, Line::Elsewhere or Line::Waits`);
  });
}

const SYSTEM = /\b(?:windows|unix|target_os|target_family|target_vendor)\b/;

/** The doc lines and attributes above the line `i`, each trimmed, to the first line that ends an item. */
function headOf(lines, i) {
  const head = [];
  for (let j = i - 1; j >= 0; j--) {
    const t = lines[j].trim();
    if (t.startsWith("///") || t.startsWith("#[")) head.unshift(t);
    else if (!t || /[{};]$/.test(t) || t.startsWith("//")) break;
    else head.unshift(t);
  }
  return head;
}

/** The text of the lines of doc of a head, `///`, on one line. */
const docOf = (head) =>
  head
    .filter((t) => t.startsWith("///"))
    .map((t) => t.slice(3).trim())
    .join(" ")
    .trim();

/** The first paragraph of the inner doc, `//!`, of the lines from `from` on. */
function innerDocOf(lines, from) {
  const out = [];
  for (let j = from; j < lines.length; j++) {
    const t = lines[j].trim();
    if (!t.startsWith("//!")) {
      if (out.length || (t && !t.startsWith("#!["))) break;
      continue;
    }
    if (!t.slice(3).trim()) {
      if (out.length) break;
      continue;
    }
    out.push(t.slice(3).trim());
  }
  return out.join(" ");
}

/** The cfg of a system among the attributes of a head, or undefined. */
const systemCfgOf = (attrs) => [...attrs.matchAll(/#\[cfg\(((?:[^\[\]]|\[[^\]]*\])*)\)\]/g)].find((c) => SYSTEM.test(c[1]))?.[1];

const MOD = /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*([{;])/;

/**
 * The file of a module `mod <name>;` declared in a file: beside a root of a crate or a `mod.rs`,
 * and in the folder of the file otherwise, as `<name>.rs` or `<name>/mod.rs`.
 */
function moduleFileOf(tree, file, name) {
  const root = /\/(?:mod|lib|main)\.rs$/.test(file) || /^crates\/[^/]+\/(?:tests|benches|examples)\/[^/]+\.rs$/.test(file) || /\/src\/bin\/[^/]+\.rs$/.test(file);
  const dir = root ? file.slice(0, file.lastIndexOf("/")) : file.slice(0, -3);
  return [`${dir}/${name}.rs`, `${dir}/${name}/mod.rs`].find((f) => tree.has(f)) ?? null;
}

/**
 * The tests that a cfg of a system leaves out on some system: each with the reason of its doc, or
 * of its `ignore`. A whole file of tests that a cfg leaves out is one line. A test inside a module
 * that a cfg of a system leaves out, `mod <name> { ... }` or `mod <name>;` and its file, is listed
 * with the cfg of the module, and with its own doc or else the doc of the module.
 */
export function skippedOf(tree) {
  const things = [];
  const read = new Map();
  /** The lines of a Rust file of a crate, and those with its comments, strings and characters blanked. */
  const parsed = (file) => {
    if (!read.has(file)) {
      const text = file.endsWith(".rs") && file.startsWith("crates/") ? tree.text(file) : null;
      read.set(file, text === null ? null : { lines: text.split("\n"), bare: blank(text).split("\n") });
    }
    return read.get(file);
  };
  // The files of the modules that a cfg of a system leaves out, each with its cfg and its doc, and
  // the files of the modules declared within one of them.
  const gated = new Map();
  const mark = (file, gate) => {
    const p = parsed(file);
    if (!p) return;
    p.lines.forEach((line, i) => {
      const m = MOD.exec(p.bare[i]);
      if (!m || m[2] !== ";") return;
      const head = headOf(p.lines, i);
      const own = systemCfgOf(head.filter((t) => !t.startsWith("///")).join(" "));
      const child = moduleFileOf(tree, file, m[1]);
      if (!child || gated.has(child) || !(own || gate)) return;
      const next = { cfg: (own ?? gate.cfg).replace(/\s+/g, " "), module: own ? m[1] : gate.module, doc: docOf(head) || innerDocOf(parsed(child)?.lines ?? [], 0) || gate?.doc || "" };
      gated.set(child, next);
      mark(child, next);
    });
  };
  for (const file of tree.files) if (parsed(file)?.lines.some((l) => /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;/.test(l))) mark(file, gated.get(file) ?? null);
  for (const file of tree.files) {
    const p = parsed(file);
    if (!p || !p.lines.some((l) => l.includes("#["))) continue;
    const { lines, bare } = p;
    if (file.includes("/tests/")) {
      const inner = lines.map((l) => /^#!\[cfg\((.*)\)\]\s*$/.exec(l)).find((m) => m && SYSTEM.test(m[1]));
      if (inner) {
        const doc = lines.filter((l) => l.startsWith("//!")).map((l) => l.slice(3).trim()).join(" ").trim();
        things.push({ name: file, about: inner[1], evidence: { file }, reason: doc || undefined });
        continue;
      }
    }
    // The modules with a body that a cfg of a system leaves out: the lines they span, their cfg and their doc.
    const spans = [];
    bare.forEach((line, i) => {
      const m = MOD.exec(line);
      if (!m || m[2] !== "{") return;
      const head = headOf(lines, i);
      const cfg = systemCfgOf(head.filter((t) => !t.startsWith("///")).join(" "));
      if (!cfg) return;
      let depth = 0;
      let end = i;
      for (let j = i, k = line.indexOf("{"); j < bare.length; j++, k = 0) {
        for (const ch of bare[j].slice(k)) depth += ch === "{" ? 1 : ch === "}" ? -1 : 0;
        end = j;
        if (depth <= 0) break;
      }
      spans.push({ from: i, to: end, cfg: cfg.replace(/\s+/g, " "), module: m[1], doc: docOf(head) || innerDocOf(lines, i + 1) });
    });
    lines.forEach((line, i) => {
      const fn = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)/.exec(line);
      if (!fn) return;
      const head = headOf(lines, i);
      const attrs = head.filter((t) => !t.startsWith("///")).join(" ");
      if (!/#\[(?:[\w:]+::)?test\b/.test(attrs)) return;
      const name = `${file.split("/")[1]} ${fn[1]}`;
      const cfg = systemCfgOf(attrs);
      const ignore = /#\[cfg_attr\(\s*([^,]*\b(?:windows|unix|target_os|target_family)\b[^,]*?),\s*ignore(?:\s*=\s*"((?:[^"\\]|\\.)*)")?/.exec(attrs);
      const gate = cfg ? cfg : ignore ? `ignored on ${ignore[1].trim()}` : null;
      const doc = docOf(head);
      if (gate) {
        things.push({ name, about: gate.replace(/\s+/g, " "), evidence: { file }, reason: (ignore && ignore[2]) || doc || undefined });
        return;
      }
      const module = spans.filter((s) => s.from < i && i <= s.to).pop() ?? gated.get(file);
      if (module) things.push({ name, about: `${module.cfg}, by mod ${module.module}`, evidence: { file }, reason: doc || module.doc || undefined });
    });
  }
  return things;
}

/**
 * The lines of kind `script` of the checklists of the blocks, as `B14.2` (the second line of the
 * checklist of B14), with the file of a line `Ledger: line:` that names it.
 * @param {{ id: string, done: [string, string][] }[]} blocks
 */
export function checklistOf(blocks) {
  const things = [];
  for (const b of blocks) (b.done || []).forEach(([kind, text], i) => kind === "script" && things.push({ name: `${b.id}.${i + 1}`, about: text, evidence: {} }));
  return things;
}

// ---------------------------------------------------------------------------------------------
// The whole ledger

/**
 * The ledger of a tree: each row with its lines, the things that are missing, and the problems of
 * the lines `Ledger:`. Throws Unread where a source does not read.
 * @param {ReturnType<typeof memoryTree>} tree
 * @param {{ id: string, done: [string, string][] }[]} blocks the blocks of the plan
 */
export function ledgerOf(tree, blocks) {
  const tests = testsOf(tree);
  const things = {
    kind: kindsOf(tree),
    route: routesOf(tree, tests),
    command: commandsOf(tree, tests),
    hook: hooksOf(tree, tests),
    definition: definitionsOf(tree),
    capability: capabilitiesOf(tree),
    skipped: skippedOf(tree),
    line: checklistOf(blocks),
  };
  const { tags, problems } = treeTagsOf(tree);
  const rows = {};
  const missing = [];
  for (const row of ROWS) {
    const names = new Set(things[row].map((t) => t.name));
    const evidence = new Map();
    const reasons = new Map();
    for (const t of tags.filter((t) => t.row === row)) {
      if (!names.has(t.thing)) problems.push(`${t.file}:${t.line}: Ledger: ${row}: ${t.thing} names no ${row} of the ledger`);
      else if (t.reason !== undefined) reasons.set(t.thing, t.reason);
      else if (!evidence.has(t.thing)) evidence.set(t.thing, t.file);
    }
    rows[row] = rowOf(things[row], evidence, reasons);
    if (row === "skipped") for (const l of rows[row].lines) l.state = l.reason ? "listed" : "no reason given";
    if (row === "line") for (const l of rows[row].lines) l.state = l.state === "tested" ? "named" : "not named";
    if (!LISTS.includes(row)) missing.push(...rows[row].missing.map((name) => `${row} ${name}`));
  }
  return { rows, missing, problems };
}

/**
 * The ledger of a checkout, with the blocks of its plan.
 * @param {string} root
 * @param {ReturnType<typeof treeOf>} tree the files of the checkout, read once
 */
export async function readAll(root, tree = treeOf(root)) {
  const { load } = await import(pathToFileURL(path.join(root, "plan", "lib.mjs")).href);
  return ledgerOf(tree, load().blocks);
}

// ---------------------------------------------------------------------------------------------
// The page

/**
 * The head of each section: its title, the name of its first column, what it says, its source, and
 * its columns, which are fixed: whether it has the column About, and the column of each kind of
 * evidence that its reader gives. The file of a line `Ledger:` stands in the column State, so that
 * the first such line does not change the head and every row of a table.
 */
const HEADS = {
  kind: ["Event kinds", "Kind", "The current version of each kind of the ledger of kinds, by its golden file, which the tests of `hive-core` read back.", SOURCES.kind, true, ["golden"]],
  route: ["Routes of the API", "Operation", "Each operation of the document of the API, by the example of the mock and the first test that names its path, each parameter as any one name.", SOURCES.route, true, ["example", "test"]],
  command: ["Commands", "Command", "Each command of the table of commands that is in the binary, by its stored output and the first test that runs it. A command that is not in the binary waits for its block.", SOURCES.command, true, ["snapshot", "test"]],
  hook: ["Hook events", "Point", "Each point that the adapter of Claude Code reads, by the first fixture that holds it and the first test that names it.", SOURCES.hook, false, ["fixture", "test"]],
  definition: ["Kinds of definition file", "Kind", "Each kind of the registry, by a sketch of the docs that loads as it and a seeded file of it that is refused with its message. A kind that is not built waits for its block.", SOURCES.definition, false, ["loads", "refused"]],
  capability: ["Capabilities", "Capability", "Each line of the conformance suite of the adapters, by its tests, by the reason why no test of the suite holds it, or by the block it waits for.", SOURCES.capability, true, ["tests"]],
  skipped: ["Tests left out on a system", "Test", "Each test that a cfg of a system leaves out on some system, by its own cfg, by the cfg of its file or by the cfg of its module, or that it ignores on some system, with the reason of its doc or else of the doc of its module. This row lists and fails nothing.", null, true, ["file"]],
  line: ["Lines of the checklists", "Line", "Each line of kind `script` of the checklist of a block, by a line `Ledger: line:` in the files that hold it. This row lists and fails nothing.", null, true, []],
};

/**
 * A text as one cell of a table, on one line. A bar is escaped everywhere, since the table splits
 * its cells before it reads a span of code. Outside a span of code a backslash is escaped, and a
 * `<` is written as an entity, so that `<folder>` shows as it is written and not as a tag; inside
 * one both are shown as they are, and so stay as they are.
 */
export const cell = (s) =>
  String(s)
    .replace(/\s+/g, " ")
    .trim()
    .split(/(`[^`]*`)/)
    .map((part, i) => (i % 2 ? part.split("|").join("\\|") : part.replace(/[\\|<]/g, (c) => (c === "<" ? "&lt;" : `\\${c}`))))
    .join("");
const link = (file) => (file ? `[${file}](../../${file})` : "none");

/**
 * The order of the rows of a section: by name, a code unit at a time, and by file where two names
 * are the same. It is the same on every system and whatever order a source gives, so a thing that
 * one change adds lands between the rows of its neighbours by name, and two changes that add
 * different things touch different lines of the page.
 * @param {{ name: string, evidence: Record<string, string | null> }} a
 * @param {{ name: string, evidence: Record<string, string | null> }} b
 */
export const byName = (a, b) => {
  const [x, y] = [[a.name, Object.values(a.evidence).join(" ")], [b.name, Object.values(b.evidence).join(" ")]];
  return x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : x[1] < y[1] ? -1 : x[1] > y[1] ? 1 : 0;
};

/**
 * What a section holds in all, by its states: `74 in all: 74 tested.` The page does not hold these
 * lines, since every change that adds a thing would change them, and two such changes beside each
 * other in the merge queue would then meet on one line. The command prints them.
 * @param {(Thing & { state: string })[]} lines
 */
export const totalOf = (lines) => {
  const counts = {};
  for (const l of lines) {
    const state = l.state.split(":")[0].replace(/ for .*/, "");
    counts[state] = (counts[state] || 0) + 1;
  }
  return `${lines.length} in all: ${Object.entries(counts).sort().map(([k, n]) => `${n} ${k}`).join(", ") || "none"}.`;
};

/**
 * The page of the ledger, from its rows. Each thing is one line of a table, in the order of
 * `byName`, and no line of the page counts or dates the things, so a change that adds, changes or
 * takes away a thing changes the line of that thing and no other.
 * @param {Record<string, { lines: (Thing & { state: string })[] }>} rows
 */
export function pageOf(rows) {
  const out = [
    "# The coverage ledger",
    "",
    "This page is written whole by `node tools/ledger/ledger.mjs write`, from the sources that each section names, and is not edited by hand. The lane `ledger` of the nightly workflow writes it again from the main branch and fails where it differs, and the test of a change in `just tools` fails where a thing has neither a test nor a written reason. Each thing is one row, in the order of its name, and the page holds no totals: the command prints what each section holds in all. [The testing page](../testing.md#the-coverage-ledger) says what the ledger is for.",
    "",
    "A thing is tested where a file of the repository holds it as evidence, or where a line `Ledger: <row>: <thing>` in the files of the block that owns it names that file. It is untested where a line `Ledger: <row>: <thing>: untested: <reason>` gives the reason, it waits for a block that has not built it, and it is missing otherwise. A missing thing fails the check.",
  ];
  for (const row of ROWS) {
    const [title, col, says, source, about, kinds] = HEADS[row];
    const lines = [...rows[row].lines].sort(byName);
    for (const l of lines) {
      const other = Object.keys(l.evidence).find((k) => k !== "line" && !kinds.includes(k));
      if (other) throw new Error(`the row ${row} has no column for the evidence ${other} of ${l.name}`);
    }
    out.push("", `## ${title}`, "", `Row \`${row}\`. ${says}${source ? ` From [${source.split("/").pop()}](../../${source}).` : ""}`, "");
    if (row === "line") {
      out.push(...linePage(lines));
      continue;
    }
    out.push(`| ${col} |${about ? " About |" : ""}${kinds.map((k) => ` ${k[0].toUpperCase()}${k.slice(1)} |`).join("")} State |`);
    out.push(`|---|${about ? "---|" : ""}${kinds.map(() => "---|").join("")}---|`);
    for (const l of lines) {
      const state = cell(row === "skipped" ? (l.reason ? l.reason : "no reason given") : l.state);
      const named = l.evidence.line ? `, by a line Ledger: in ${link(l.evidence.line)}` : "";
      out.push(`| ${cell(`\`${l.name}\``)} |${about ? ` ${cell(l.about ?? "")} |` : ""}${kinds.map((k) => ` ${link(l.evidence[k])} |`).join("")} ${state}${named} |`);
    }
  }
  return out.join("\n") + "\n";
}

/** The row of the lines: per block, how many of its lines a line `Ledger: line:` names, and each line that one names. */
function linePage(lines) {
  const out = [];
  const byBlock = new Map();
  for (const l of lines) {
    const b = l.name.split(".")[0];
    if (!byBlock.has(b)) byBlock.set(b, []);
    byBlock.get(b).push(l);
  }
  out.push("| Block | Lines of kind script | Named by a line Ledger: | Not named |", "|---|---|---|---|");
  for (const [b, ls] of [...byBlock].sort(([x], [y]) => (x < y ? -1 : x > y ? 1 : 0))) {
    const named = ls.filter((l) => l.state === "named");
    out.push(`| ${b} | ${ls.length} | ${named.map((l) => `${l.name} ${link(l.evidence.line)}`).join(", ") || "none"} | ${ls.length - named.length} |`);
  }
  return out;
}

// ---------------------------------------------------------------------------------------------
// The command

/**
 * The command, which ends with the code that it returns, and prints what each section holds in all.
 * The tests give it a root, a reader of the ledger and writers of its errors and its totals of their
 * own.
 * @param {string[]} argv
 */
export async function main(argv, { root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", ".."), read = readAll, error = console.error, log = console.log } = {}) {
  const [what, ...rest] = argv;
  if (!["write", "check"].includes(what) || (what === "check" && rest.length) || (what === "write" && rest.length && (rest.length !== 2 || rest[0] !== "--out"))) {
    error("Usage: node tools/ledger/ledger.mjs write [--out <file>] | check");
    return 2;
  }
  let ledger;
  try {
    ledger = await read(root);
  } catch (e) {
    if (!(e instanceof Unread)) throw e;
    error(`The ledger could not be read: ${e.message}`);
    return 2;
  }
  const page = pageOf(ledger.rows);
  let code = 0;
  if (what === "write") fs.writeFileSync(rest.length ? path.resolve(rest[1]) : path.join(root, PAGE), page);
  else {
    const now = fs.existsSync(path.join(root, PAGE)) ? fs.readFileSync(path.join(root, PAGE), "utf8").replace(/\r\n/g, "\n") : null;
    if (now !== page) {
      error(`${PAGE} is not what the ledger writes from this checkout: run node tools/ledger/ledger.mjs write.`);
      code = 1;
    }
  }
  for (const row of ROWS) log(`${row}: ${totalOf(ledger.rows[row].lines)}`);
  for (const m of ledger.missing) error(`missing: ${m} has neither a test nor a written reason`);
  for (const p of ledger.problems) error(p);
  if (ledger.missing.length || ledger.problems.length) code = 1;
  return code;
}

if (isMain(import.meta.url)) process.exitCode = await main(process.argv.slice(2));
