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

/** The specifiers of the imports of a text, static and dynamic. */
const imports = (text) => [...text.matchAll(/\bimport\s*(?:[^"'()]*?\bfrom\s*)?\(?\s*["']([^"']+)["']/g)].map((m) => m[1]);

// The words below are joined at run time, so that this test does not hold what it refuses.
const REFUSED = [
  ["the credential file of a harness", ["." + "credentials", "cred" + "entials.json"]],
  ["the keychain", ["key" + "chain", "Key" + "chain"]],
  ["a token file of a harness", ["oauth" + "_token", "auth" + "Token"]],
  ["the real clock", ["Date" + ".now(", "new " + "Date()", "performance" + ".now("]],
  ["a process of its own", ["child" + "_process"]],
  ["the importer of Hive", ["hive-" + "claude/src", "projections/" + "cost", "hive-core/src/" + "cost"]],
];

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
      for (const word of words) assert.ok(!text.includes(word), `${name} names ${what}: ${word}`);
    }
  }
});

test("the_recount_has_no_package_of_its_own", () => {
  assert.ok(!fs.existsSync(path.join(HERE, "package.json")), "a package.json would ask for an install that no recipe makes");
  assert.ok(!fs.existsSync(path.join(HERE, "node_modules")), "the recount uses Node alone");
});
