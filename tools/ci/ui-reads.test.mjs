// The files outside ui/ that the sources of the web UI name, held against the table of
// tools/ci/scope.mjs, which sends a change to one of them to the job of the web UI.
//
// Not seen: a path in a command or with a backslash, one from a folder that the source changed to,
// and one from a place that is not known, as `join(given, "..", "page.md")`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { scopeOf } from "./scope.mjs";

const { normalize, join, dirname } = path.posix;
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const tracked = execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }).split("\0").filter(Boolean);
const sources = tracked
  .filter((file) => /^ui\/(.*\.([cm]?[jt]s|vue|css|html)|[^/]*\.json)$/.test(file) && fs.existsSync(path.join(root, file)))
  .map((file) => [file, fs.readFileSync(path.join(root, file), "utf8")]);

// What a source names and does not read, each with the reason.
const ROOT = "the root of the repository";
const NOT_READ = [
  ["ui/tests/kit/record.test.ts", ROOT, "the test gives it in an answer in the name of cargo"],
  ["ui/tests/graph/ends/graph.ends.ts", ROOT, "the flow holds a folder of the person against it, which has to lie outside"],
  ["ui/tests/api/generate.test.ts", "crates/hive-api", "the test makes a checkout of its own with that folder"],
];

// Texts beside each other, as the arguments of `join` are, or one alone.
const TEXTS = /(["'`])[^"'`\s]*\1(?:\s*,\s*(["'`])[^"'`\s]*\2)*/g;

// The places outside ui/ that the sources name, each as { at, folder, file, line }. Texts beside each
// other are one path, what leads up at its begin is cut off, and the rest is held against the paths
// that git lists. A path that is known in part names the folder that is known. `why` stands where a
// path leaves ui/ and what it names is not known.
function namedBy(sources, tracked) {
  const files = new Set(tracked);
  const folders = new Set();
  for (const file of tracked) for (let at = dirname(file); at !== "."; at = dirname(at)) folders.add(at);
  const named = [];
  for (const [file, whole] of sources) {
    const before = named.length;
    let rootAt = 0;
    const text = whole.replace(/^\s*\/\/.*$|^\s*\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/gm, (comment) => comment.replace(/[^\n]/g, " "));
    for (const found of text.matchAll(TEXTS)) {
      const line = text.slice(0, found.index).split("\n").length;
      const said = found[0].split(/\s*,\s*/).map((one) => one.slice(1, -1)).join("/").replace(/^\$\{[^}]*\}\/?/, "").replace(/\?.*$/, "");
      const known = said.replace(/[^/]*(\$\{|\*)[\s\S]*$/, "");
      const up = /(^|\/)\.\.(\/|$)/.test(known);
      const at = normalize(known).replace(/^(\.\.\/)+|^\/+|\/+$/g, "");
      if (at === "crates" || at.startsWith("crates/") || ((up || at.includes("/")) && !/^ui(\/|$)/.test(at) && (files.has(at) || folders.has(at)))) {
        let end = at;
        while (end !== "." && !files.has(end) && !folders.has(end)) end = dirname(end);
        named.push({ at: end, folder: folders.has(end), file, line, ...((end === "." || end === "crates") && { why: "no crate of the repository is known in it" }) });
      } else if (up && join(dirname(file), known).replace(/\/$/, "") === ".") rootAt = line;
      else if (up && /[^./]/.test(known) && ![dirname(file), "ui"].some((from) => /^ui(\/|$)/.test(join(from, known)))) named.push({ at: known, file, line, why: "it leaves ui/ and is no path of the repository" });
    }
    if (rootAt && named.length === before) named.push({ at: ROOT, file, line: rootAt, why: "nothing is seen that is read from there" });
  }
  return named;
}

// What of it the table does not send to the web UI: a folder has to be sent with each file that it
// holds and with one to come.
const unsent = (named, needsUi = (file) => scopeOf([file]).ui) =>
  named
    .filter(({ at, file }) => !NOT_READ.some(([by, what]) => by === file && what === at))
    .filter(({ at, folder, why }) => why || ![...(folder ? [`${at}/to-come`, ...tracked.filter((one) => one.startsWith(`${at}/`))] : [at])].every(needsUi));

test("a change to a file outside ui/ that the web UI reads runs the job of the web UI", () => {
  const named = namedBy(sources, tracked);
  const missing = unsent(named).map(({ at, file, line, why }) => `${file}:${line} names ${at}${why ? `: ${why}` : ""}`);
  assert.deepEqual(missing, [], 'the job of the web UI does not run on a change to what these sources name. Give each file a line with "ui" in the TABLE of tools/ci/scope.mjs, which a contract-change ticket of B02 asks for');
  // The table without one of them, as if its line had been forgotten.
  const places = new Set(named.filter((one) => one.at.startsWith("crates/") && one.at !== "crates/hive-api").map((one) => one.at));
  for (const at of ["crates/hive-api/openapi.json", "crates/hive-testkit/logs", "crates/hive-testkit/src/mock_api/examples"]) assert.ok(places.has(at), `the test does not find that the web UI reads ${at}`);
  for (const at of places) assert.ok(unsent(named, (file) => file !== at && !file.startsWith(`${at}/`)).some((one) => one.at === at), `the test does not miss ${at} in the table`);
});

test("each way in which a source of the web UI names a file is found, and a harmless text is not", () => {
  const X = "crates/hive-core/src/lib.rs";
  const FOLDER = "crates/hive-core/src";
  for (const [text, want] of [
    [`readFileSync(new URL("../../../${X}", import.meta.url), "utf8");`, X],
    ["readFileSync(new URL(`../../../crates/hive-core/src/${name}.rs`, import.meta.url));", FOLDER],
    [`const FILES = ["../../../${X}"];`, X],
    ['readFileSync(join(UI, "..", "crates", "hive-core", "src", "lib.rs"));', X],
    ['readFileSync(join(UI, "..", "crates", "hive-core", "src", name, "a.rs"));', FOLDER],
    ["readFileSync(`${root}/crates/hive-core/src/lib.rs`);", X],
    ['readFileSync(join(root, "docs", "plan.md"));', "docs/plan.md"],
    [`import text from "../../../${X}?raw";`, X],
    ['const all = import.meta.glob("../../../crates/hive-core/src/*.rs");', FOLDER],
    ['const root = new URL("../../..", import.meta.url);', ROOT],
    ["readFileSync(new URL(`../../../crates/${name}/src/lib.rs`, import.meta.url));", "crates"],
    ['readFileSync(new URL("../../../../elsewhere/x.rs", import.meta.url));', "../../../../elsewhere/x.rs"],
  ]) {
    const missing = unsent(namedBy([["ui/tests/one/a.test.ts", `\n${text}\n`]], tracked));
    assert.deepEqual(missing.map((one) => [one.at, one.line]), [[want, 2]], text);
  }
  for (const text of [`// new URL("../../../${X}", import.meta.url)`, 'import { UI } from "../kit/render.ts";', 'const half = list[0]! / 2, plan = join(folder, "plan");', 'if (inside.startsWith("..")) mkdirSync(join(file, ".."));', `const says = "made from ${X}";`]) {
    assert.deepEqual(namedBy([["ui/tests/one/a.test.ts", text]], tracked), [], text);
  }
});
