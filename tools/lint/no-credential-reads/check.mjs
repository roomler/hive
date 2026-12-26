// Usage: node tools/lint/no-credential-reads/check.mjs [folder]
//
// No code opens the credential file, the keychain entry or the token file of a harness
// (CONTRIBUTING.md, What stays out of the repository). A login stays where its vendor put it, and
// Hive tells accounts apart by a fingerprint. This check fails where a file of the repository names
// such a place, or calls a store of the system outside the vault, which keeps Hive's own entries there.
//
// It reads every file that git tracks or would add, whatever its language, but prose and recorded
// data (`PASSED`). Each file is read as it stands, and a second time with the texts joined that stand
// beside each other, so that `"auth" + ".json"` is found as well. A file that has to name a place, as
// a rule that refuses it does, stands in ALLOWED with the places that it names and the reason. A line
// of it that names one beside a call that opens a file fails all the same, and so does an entry that
// nothing needs any more. An entry can stand there before its file does, since the file is another
// block's and comes with a change of that block: `awaits` says so, and is taken out once it is there.
//
// What it does not see: a name that is put together in another way, or that a file outside the
// repository gives, a copy of the whole folder of a harness, and, in a file of
// ALLOWED, a name on one line that is opened on another. The reviewer looks for those.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

/** The folder of this check, whose files name what they refuse. */
export const ITSELF = "tools/lint/no-credential-reads/";

/** The folders that call the stores of the system: the vault, for Hive's own entries, and its tests. */
export const STORES = ["crates/hive-vault/src/backends/", "crates/hive-vault/tests/stores/"];

/** What holds no code: prose, recorded data, and what a tool writes. */
const PASSED = /\.(md|jsonl|txt|snapshot|svg|dict|lock)$/;

/** @typedef {{ what: string, word: RegExp, store?: true }} Place */

/** @type {Place[]} Each place that no code names. `store` marks a call of a store of the system. */
export const PLACES = [
  { what: "the credential file of Claude Code", word: /credentials\.json/i },
  { what: "the keychain entry of Claude Code", word: /claude code-credentials/i },
  { what: "the file in which Claude Code keeps its account", word: /\.claude\.json/i },
  { what: "the token file of Codex or OpenCode", word: /\bauth\.json/i },
  { what: "the token file of Gemini CLI", word: /oauth_creds\.json/i },
  { what: "the token files of Copilot", word: /github-copilot/i },
  {
    what: "a store of the system",
    word: /security[-_]framework::|find[-_]generic[-_]password|\bSecKeychain|\bSecItemCopy|\bCred(Read|Enumerate)[AW]?\b|org\.freedesktop\.secrets|\bsecret-tool\b/i,
    store: true,
  },
];

/** A call that opens a file, in Rust or in JavaScript, the languages of the files of ALLOWED. */
const OPENS = /\b(read|read_to_string|open|openSync|readFile|readFileSync|createReadStream|copy|copyFile|copyFileSync|include_str!|include_bytes!)\s*\(/;

/** @typedef {{ file: string, names: string[], why: string, awaits?: true }} Allowed */

const [CLAUDE_FILE, CLAUDE_ENTRY, CLAUDE_ACCOUNT, TOKEN, GEMINI, COPILOT, STORE] = PLACES.map((place) => place.what);

/** @type {Allowed[]} */
export const ALLOWED = [
  { file: "crates/hive-orch/src/inbox/rules.rs", names: [CLAUDE_ACCOUNT, STORE], why: "a rule gives no answer to a call that touches one" },
  { file: "crates/hive-orch/src/inbox/rules/tests.rs", names: [CLAUDE_FILE, CLAUDE_ACCOUNT, TOKEN, STORE], why: "the calls that such a rule is held to" },
  { file: "crates/hive-rules/src/guard/launches.rs", names: [CLAUDE_ACCOUNT], why: "the rule that refuses a call which may write it", awaits: true },
  { file: "crates/hive-rules/src/guard/launches/tests.rs", names: [CLAUDE_ACCOUNT], why: "the calls that the rule is held to", awaits: true },
  { file: "crates/hive-rules/src/sanitizer/denied/mod.rs", names: [CLAUDE_FILE, TOKEN], why: "the files that a call may not show" },
  { file: "crates/hive-vault/src/backends/scan.rs", names: [CLAUDE_FILE, CLAUDE_ENTRY, TOKEN, GEMINI, COPILOT], why: "the scan that refuses them in the vault" },
  { file: "crates/hive/src/setup/claude/mod.rs", names: [CLAUDE_FILE, CLAUDE_ACCOUNT], why: "its doc says that setup opens neither" },
  { file: "crates/hive/src/setup/claude/tests.rs", names: [CLAUDE_FILE, CLAUDE_ACCOUNT], why: "the test plants them and sees that setup leaves them" },
  { file: "tools/recount/alone.test.mjs", names: [CLAUDE_FILE], why: "the test that refuses it in the recount" },
];

/**
 * The lines of a text that name a place, each once, with what it names. A line of the joined text is
 * the line on which its first text stands.
 * @param {string} file
 * @param {string} text
 * @returns {{ line: number, what: string }[]}
 */
export function named(file, text) {
  const places = PLACES.filter((place) => !(place.store && STORES.some((folder) => file.startsWith(folder))));
  /** @type {Map<string, { line: number, what: string }>} */
  const found = new Map();
  const look = (/** @type {string} */ read, /** @type {(at: number) => number} */ lineAt) => {
    for (const { what, word } of places) {
      for (const match of read.matchAll(new RegExp(word.source, `${word.flags}g`))) {
        const line = lineAt(match.index);
        found.set(`${line} ${what}`, { line, what });
      }
    }
  };
  const lines = text.split("\n");
  lines.forEach((line, index) => look(line, () => index + 1));
  const { joined, from } = join(text);
  look(joined, (at) => text.slice(0, from(at)).split("\n").length);
  return [...found.values()].sort((a, b) => a.line - b.line);
}

/**
 * A text with the quotes taken out between two texts that a `+`, a comma or nothing but space parts,
 * and where each place of it stood.
 * @param {string} text
 */
function join(text) {
  let joined = "";
  /** @type {[number, number][]} Where each kept piece begins, joined and in the text. */
  const pieces = [[0, 0]];
  let end = 0;
  for (const gap of text.matchAll(/["'`]\s*[+,]?\s*["'`]/g)) {
    joined += text.slice(end, gap.index);
    end = gap.index + gap[0].length;
    pieces.push([joined.length, end]);
  }
  joined += text.slice(end);
  const from = (/** @type {number} */ at) => {
    const [begins, stood] = pieces.findLast(([begins]) => begins <= at) ?? [0, 0];
    return stood + at - begins;
  };
  return { joined, from };
}

/**
 * The files of a checkout that the check reads: those that git tracks or would add.
 * @param {string} root
 * @returns {string[]}
 */
export function files(root) {
  const args = ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"];
  const listed = execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 28 }).split("\0");
  const read = (/** @type {string} */ file) => file && !PASSED.test(file) && !file.startsWith(ITSELF);
  return [...new Set(listed)].filter((file) => read(file) && fs.lstatSync(path.join(root, file), { throwIfNoEntry: false })?.isFile()).sort();
}

/**
 * What is wrong with a checkout, one line each, and how many files were read.
 * @param {string} root
 * @param {Allowed[]} allowed
 */
export function check(root, allowed = ALLOWED) {
  /** @type {string[]} */
  const problems = [];
  const read = files(root);
  if (!read.length) problems.push(`${root}: git lists no file to read, so nothing was checked`);
  for (const file of read) {
    const text = fs.readFileSync(path.join(root, file), "utf8");
    const found = named(file, text);
    const entry = allowed.find((one) => one.file === file);
    const lines = text.split("\n");
    const refused = found.filter(({ line, what }) => !entry?.names.includes(what) || OPENS.test(lines[line - 1]));
    if (refused.length) {
      problems.push(
        [
          `${file} names a login of a harness or a store of the system. No code opens one: Hive records a fingerprint of an account and never a login. Take the line out. A file that has to name a place without opening it stands in ALLOWED of ${ITSELF}check.mjs, which is block B31's`,
          ...refused.map(({ line, what }) => `  ${file}:${line} names ${what}`),
        ].join("\n"),
      );
    }
    for (const what of entry?.awaits ? [] : (entry?.names ?? [])) {
      if (!found.some((one) => one.what === what)) problems.push(`${file} names ${what} no more. Take that out of ALLOWED of ${ITSELF}check.mjs`);
    }
  }
  for (const { file, awaits } of allowed) {
    if (!awaits && !read.includes(file)) problems.push(`${file} stands in ALLOWED of ${ITSELF}check.mjs and is not there. Take the entry out`);
  }
  return { problems, read: read.length };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  const { problems, read } = check(root);
  for (const problem of problems) console.error(problem);
  if (problems.length) process.exitCode = 1;
  else console.log(`${read} files name no login of a harness and no store of the system`);
}
