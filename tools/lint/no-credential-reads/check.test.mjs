// The guard on the repository, and on checkouts of the test that each hold one read of a login.

import { after, test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { ALLOWED, ITSELF, PLACES, check, files, named } from "./check.mjs";

const CHECK = fileURLToPath(new URL("./check.mjs", import.meta.url));
const ROOT = path.resolve(path.dirname(CHECK), "../../..");
const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hive-no-credential-reads-"));
after(() => fs.rmSync(folder, { recursive: true, force: true }));

let made = 0;
/** A checkout of the test that holds these files, by their paths. */
function checkout(/** @type {Record<string, string>} */ held) {
  const root = path.join(folder, String(++made));
  for (const [file, text] of Object.entries(held)) {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  }
  execFileSync("git", ["init", "--quiet", root]);
  return root;
}

const run = (/** @type {string[]} */ ...args) => spawnSync(process.execPath, [CHECK, ...args], { encoding: "utf8" });

test("no_code_of_the_repository_names_a_login_of_a_harness", () => {
  const { problems } = check(ROOT);
  assert.deepEqual(problems, []);
  assert.equal(run().status, 0);
  // The scan reads the code of every part of Hive, so that it never passes on nothing.
  const read = files(ROOT);
  for (const file of ["crates/hive-claude/src/lib.rs", "crates/hive/src/main.rs", "ui/src/main.ts", "ui/src/App.vue", "tools/ci/scope.mjs", "plan/owners.mjs", "justfile", ".github/workflows/ci.yml", "Cargo.toml"]) {
    assert.ok(read.includes(file), `${file} is not read`);
  }
});

/** One read of each place, as code would hold it, in the languages of the repository. */
const SEEDS = [
  ["crates/hive-claude/src/usage/login.rs", 'let login = std::fs::read_to_string(home.join(".claude").join(".credentials.json"))?;', 0],
  ["crates/hive/src/daemon/usage.rs", 'let entry = Entry::new("Claude Code-credentials", user)?;', 1],
  ["crates/hive/src/daemon/who.rs", 'let who = std::fs::read(home.join(".claude.json"))?;', 2],
  ["ui/src/api/login.ts", 'const login = await readFile(`${home}/.codex/auth.json`, "utf8");', 3],
  ["tools/ci/login.mjs", 'fs.readFileSync(path.join(home, ".gemini", "oauth_creds.json"));', 4],
  [".github/login.sh", "cat ~/.config/github-copilot/apps.json", 5],
  ["crates/hive/src/setup/entry.rs", 'Command::new("security").args(["find-generic-password", "-w"]);', 6],
];

test("a_seeded_read_of_a_login_fails_the_check", () => {
  assert.equal(new Set(SEEDS.map(([, , place]) => place)).size, PLACES.length, "each place has a seed");
  const clean = { "crates/hive/src/main.rs": "fn main() {}\n" };
  for (const [file, line, place] of SEEDS) {
    const root = checkout({ ...clean, [file]: `one\n${line}\n` });
    const { problems } = check(root, []);
    assert.equal(problems.length, 1, `${file}: ${problems}`);
    assert.ok(problems[0].endsWith(`  ${file}:2 names ${PLACES[place].what}`), problems[0]);
    // The command says the same, and ends with 1.
    const ran = run(root);
    assert.equal(ran.status, 1);
    assert.ok(ran.stderr.includes(problems[0]), ran.stderr);
  }
  assert.deepEqual(check(checkout(clean), []).problems, []);
});

test("a_name_in_pieces_is_found_on_the_line_where_it_begins", () => {
  for (const text of ['x\nlet at = concat!(".cred", "entials.json");', "x\nconst at = 'auth' +\n  '.json';", 'x\nCRED="oauth_"\'creds.json\'']) {
    assert.deepEqual(named("a.rs", text).map((one) => one.line), [2], text);
  }
  assert.deepEqual(named("a.rs", 'let at = ["oauth", "json"];'), []);
});

test("a_store_of_the_system_is_called_for_the_vault_alone", () => {
  const call = "unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) };";
  assert.deepEqual(named("crates/hive-vault/src/backends/system/windows.rs", call), []);
  assert.equal(named("crates/hive-vault/src/vault/mod.rs", call).length, 1);
  // The vault may not name the login of a harness there.
  assert.equal(named("crates/hive-vault/src/backends/system/macos.rs", 'open("Claude Code-credentials")').length, 1);
});

test("a_file_that_may_name_a_place_may_not_open_it", () => {
  const what = PLACES[0].what;
  const allowed = [{ file: "a.rs", names: [what], why: "a test" }];
  const problems = (/** @type {string} */ text) => check(checkout({ "a.rs": text }), allowed).problems;
  assert.deepEqual(problems('const REFUSED: &str = ".credentials.json";'), []);
  assert.equal(problems('fs::read(home.join(".credentials.json"))').length, 1);
  assert.equal(problems('const REFUSED: [&str; 2] = [".credentials.json", "oauth_creds.json"];').length, 1, "another place");
  assert.match(problems("nothing")[0], /names the credential file of Claude Code no more/);
  assert.match(check(checkout({ "b.rs": "" }), allowed).problems[0], /a\.rs stands in ALLOWED .* and is not there/);
});

test("an_entry_can_stand_before_its_file_and_allows_no_more_for_it", () => {
  const allowed = [{ file: "a.rs", names: [PLACES[0].what], why: "a test", awaits: /** @type {const} */ (true) }];
  const problems = (/** @type {Record<string, string>} */ held) => check(checkout(held), allowed).problems;
  assert.deepEqual(problems({ "b.rs": "" }), []);
  assert.deepEqual(problems({ "a.rs": "nothing" }), []);
  assert.deepEqual(problems({ "a.rs": 'const REFUSED: &str = ".credentials.json";' }), []);
  assert.equal(problems({ "a.rs": 'fs::read(home.join(".credentials.json"))' }).length, 1);
  assert.equal(problems({ "a.rs": 'const REFUSED: &str = "oauth_creds.json";' }).length, 1, "another place");
});

test("the_guard_reads_what_git_would_add_and_opens_nothing_else", () => {
  const root = checkout({ ".gitignore": "target/\n", "target/a.rs": SEEDS[0][1], "b.rs": "", "c.md": SEEDS[0][1] });
  assert.deepEqual(files(root), [".gitignore", "b.rs"]);
  assert.match(check(path.join(checkout({}), "."), []).problems[0], /git lists no file to read/);
  for (const { file, why } of ALLOWED) assert.ok(why.length > 10 && !file.startsWith(ITSELF), file);
});
