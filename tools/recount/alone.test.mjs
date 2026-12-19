// The recount stands alone: it shares no code with Hive, reads no clock, starts no process, and
// names no file that holds a credential. Each rule is held on the text of every module.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SELF = path.basename(fileURLToPath(import.meta.url));

/** Every module of the recount but this test, with its text. */
const modules = fs
  .readdirSync(HERE)
  .filter((name) => name.endsWith(".mjs") && name !== SELF)
  .map((name) => ({ name, text: fs.readFileSync(path.join(HERE, name), "utf8") }));

/**
 * The specifiers of what a text loads: its imports, static and dynamic, and what it exports from
 * another module, `export * from` and `export { x } from` alike.
 */
const imports = (text) => [...text.matchAll(/\b(?:import|export)\s*(?:[^"'()]*?\bfrom\s*)?\(?\s*["']([^"']+)["']/g)].map((m) => m[1]);

// The words below are joined at run time, so that this test does not hold what it refuses. A word
// is refused where a text holds it; a pattern, where it matches.
const REFUSED = [
  ["the credential file of a harness", ["." + "credentials", "cred" + "entials.json"]],
  ["the keychain", ["key" + "chain", "Key" + "chain"]],
  ["a token file of a harness", ["oauth" + "_token", "auth" + "Token"]],
  [
    "the real clock",
    [
      "Date" + ".now(",
      "performance" + ".now(",
      "hr" + "time",
      // `Date()` gives the time of the clock, with or without an argument, and so does `new Date()`.
      new RegExp("(?<!\\bnew\\s+)\\bDate\\s*\\(|\\bnew\\s+Date\\s*\\(\\s*\\)"),
      // `new Date` without parentheses is `new Date()`.
      new RegExp("\\bnew\\s+Date\\b(?!\\s*\\()"),
    ],
  ],
  ["a process of its own", ["child" + "_process"]],
  ["a load beside the imports", ["create" + "Require", "require" + "("]],
  ["the importer of Hive or its projection of cost", ["hive-" + "claude/src", "hive/src/" + "import", "projections/" + "cost", "hive-core/src/" + "cost"]],
];

/**
 * Where a text holds a refused word or matches a refused pattern, what it holds.
 * @param {string} text
 * @param {string | RegExp} word
 * @returns {string | null}
 */
const found = (text, word) => (typeof word === "string" ? (text.includes(word) ? word : null) : (word.exec(text)?.[0] ?? null));

test("every_import_is_of_node_or_of_the_recount", () => {
  for (const { name, text } of modules) {
    for (const spec of imports(text)) {
      const ok = spec.startsWith("node:") || (spec.startsWith("./") && !spec.slice(2).includes("/"));
      assert.ok(ok, `${name} imports ${spec}, which is neither a module of Node nor one of the recount`);
    }
  }
});

test("no_module_names_a_credential_a_clock_a_process_or_the_importer", () => {
  for (const { name, text } of modules) {
    for (const [what, words] of REFUSED) {
      for (const word of words) {
        const held = found(text, word);
        assert.equal(held, null, `${name} names ${what}: ${held}`);
      }
    }
  }
});

test("each_form_that_the_rules_refuse_is_caught", () => {
  // A text of each form, written as a module of the recount would hold it. Each is caught by the
  // rule that names it, so that a rule which misses a form fails here and not in silence.
  const outside = "../" + "ci/scope.mjs";
  const loads = [
    `import { scope } from "${outside}";`,
    `import "${outside}";`,
    `const m = await import("${outside}");`,
    `export * from "${outside}";`,
    `export * as scope from "${outside}";`,
    `export { scope } from "${outside}";`,
    `export {\n  scope,\n} from "${outside}";`,
  ];
  for (const text of loads) assert.deepEqual(imports(text), [outside], text);
  const refused = (text) => REFUSED.some(([, words]) => words.some((word) => found(text, word) !== null));
  for (const text of [
    "const load = create" + "Require(import.meta.url);",
    'const scope = require' + '("../ci/scope.mjs");',
    "const t = process.hr" + "time.bigint();",
    "const t = hr" + "time();",
    "const now = Date" + "();",
    "const now = Date" + "(0);",
    "const now = new Date" + "();",
    "const now = new Date" + ";",
    "const now = new Date" + ".toISOString;",
    "const now = Date" + ".now();",
  ]) {
    assert.ok(refused(text), text);
  }
  // A day read from a text is no read of the clock.
  for (const text of ["Date.parse(at)", "Date.UTC(2030, 0, 9)", "new Date(Date.parse(at)).toISOString()", "new LocalDate(word)", "value instanceof LocalDate"]) {
    assert.ok(!refused(text), text);
  }
});

test("the_recount_has_no_package_of_its_own", () => {
  assert.ok(!fs.existsSync(path.join(HERE, "package.json")), "a package.json would ask for an install that no recipe makes");
  assert.ok(!fs.existsSync(path.join(HERE, "node_modules")), "the recount uses Node alone");
});
