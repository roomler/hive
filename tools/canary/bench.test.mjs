// Tests of the bench: where a session runs, and what its processes get. Run: node --test tools/canary/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { benchAt, environment, data, holdsPlanted, planted, spellingsOf, keyOf, MARK, KEY_VARIABLE, HARNESS_KEY, ABOVE } from "./bench.mjs";
import { holdsKey } from "./record.mjs";
import { prompts } from "./session.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

// A file system of names alone: the folders and files that exist, each its real path.
const look = (/** @type {string[]} */ ...exists) => ({ exists: (/** @type {string} */ p) => exists.includes(path.resolve(p)), real: (/** @type {string} */ p) => path.resolve(p) });
const temporary = path.resolve("/runner/temp");

test("a bench is made inside the temporary folder of its run, in a folder that does not exist yet", () => {
  const bench = benchAt(path.join(temporary, "canary"), temporary, look());
  assert.equal(bench.profile, path.join(temporary, "canary", "profile"));
  assert.equal(bench.fixture, path.join(temporary, "canary", "fixture"));
  assert.throws(() => benchAt(path.resolve("/elsewhere/canary"), temporary, look()), /inside the temporary folder/);
  assert.throws(() => benchAt(temporary, temporary, look()), /inside the temporary folder/);
  assert.throws(() => benchAt(path.join(temporary, "canary"), temporary, look(path.join(temporary, "canary"))), /does not exist yet/);
});

test("a bench lies in no checkout of git, at any depth above it", () => {
  const inside = look(path.join(temporary, ".git"));
  assert.throws(() => benchAt(path.join(temporary, "canary"), temporary, inside), /no checkout of git/);
  const above = look(path.resolve("/runner", ".git"));
  assert.throws(() => benchAt(path.join(temporary, "canary"), temporary, above), /no checkout of git/);
});

test("a bench lies below no file of the harness's own, as a home holds them above the temporary folder of Windows", (t) => {
  assert.deepEqual(ABOVE, [".git", "CLAUDE.md", "CLAUDE.local.md", ".claude"]);
  for (const name of ["CLAUDE.md", "CLAUDE.local.md", ".claude"]) {
    for (const at of [temporary, path.resolve("/runner"), path.resolve("/")]) {
      assert.throws(() => benchAt(path.join(temporary, "canary"), temporary, look(path.join(at, name))), /below no file of the harness's own, and a folder above this one holds/, `${name} in ${at}`);
    }
  }
  // On the disk: an invented home that holds the harness's own files, with the temporary folder of
  // Windows below it, as a run by hand on a person's node of Windows would place the bench.
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "canary-home-"));
  t.after(() => fs.rmSync(home, { recursive: true, force: true }));
  const within = { exists: (/** @type {string} */ p) => !path.relative(home, p).startsWith("..") && fs.existsSync(p), real: (/** @type {string} */ p) => fs.realpathSync.native(p) };
  const temp = path.join(home, "AppData", "Local", "Temp");
  fs.mkdirSync(temp, { recursive: true });
  assert.ok(benchAt(path.join(temp, "canary"), temp, within), "a home that holds none of them is no bar");
  fs.mkdirSync(path.join(home, ".claude", "agents"), { recursive: true });
  fs.writeFileSync(path.join(home, ".claude", "CLAUDE.md"), "invented instructions of a person\n");
  assert.throws(() => benchAt(path.join(temp, "canary"), temp, within), /holds \.claude, which the harness would read: give the run a temporary folder outside the person's home \(RUNNER_TEMP\)/);
  fs.rmSync(path.join(home, ".claude"), { recursive: true });
  fs.writeFileSync(path.join(home, "CLAUDE.md"), "invented instructions of a person\n");
  assert.throws(() => benchAt(path.join(temp, "canary"), temp, within), /holds CLAUDE\.md/);
});

test("a bench whose temporary folder is a link into a home that holds the harness's own files is refused, by the real path of the folder", (t) => {
  // On the disk: an invented home that holds the harness's folder and a temporary folder, and a
  // link to that temporary folder from outside the home, a junction on Windows and a symbolic link
  // elsewhere, as a run by hand may be given one.
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "canary-linked-"));
  t.after(() => fs.rmSync(scratch, { recursive: true, force: true }));
  const home = path.join(scratch, "home");
  fs.mkdirSync(path.join(home, ".claude"), { recursive: true });
  fs.mkdirSync(path.join(home, "tmp"));
  const link = path.join(scratch, "outside", "tmp");
  fs.mkdirSync(path.dirname(link));
  fs.symlinkSync(path.join(home, "tmp"), link, "junction");
  // Only the test's own folder is looked at, by its path as given and by its real path, which
  // differ where the temporary folder of the system is itself a link.
  const roots = [scratch, fs.realpathSync.native(scratch)];
  const inside = (/** @type {string} */ p) => roots.some((root) => !path.relative(root, p).startsWith("..") && !path.isAbsolute(path.relative(root, p)));
  const linked = { exists: (/** @type {string} */ p) => inside(p) && fs.existsSync(p), real: (/** @type {string} */ p) => fs.realpathSync.native(p) };
  assert.throws(() => benchAt(path.join(home, "tmp", "canary"), path.join(home, "tmp"), linked), /holds \.claude/, "the temporary folder in the home");
  assert.throws(() => benchAt(path.join(link, "canary"), link, linked), /holds \.claude, which the harness would read/, "and a link to it from outside the home");
  fs.rmSync(path.join(home, ".claude"), { recursive: true });
  assert.ok(benchAt(path.join(link, "canary"), link, linked), "a link into a home that holds none of them is no bar");
});

test("a process of the bench gets the runner's variables of a list alone, and none that lets it write a later step or names the real home", () => {
  const bench = benchAt(path.join(temporary, "canary"), temporary, look());
  const runner = {
    PATH: "/bin",
    Path: "C:\\Windows",
    SystemRoot: "C:\\Windows",
    LANG: "C.UTF-8",
    TERM: "xterm-256color",
    GITHUB_ENV: "/runner/_temp/_runner_file_commands/set_env_1",
    GITHUB_PATH: "/runner/_temp/_runner_file_commands/add_path_1",
    GITHUB_STEP_SUMMARY: "/runner/_temp/_runner_file_commands/step_summary_1",
    GITHUB_OUTPUT: "/runner/_temp/_runner_file_commands/set_output_1",
    GITHUB_STATE: "/runner/_temp/_runner_file_commands/save_state_1",
    GITHUB_ACTOR: "an-invented-login",
    RUNNER_TEMP: "/runner/_temp",
    ACTIONS_RUNTIME_TOKEN: "an-invented-token",
    CI: "true",
    APPDATA: "/person/AppData/Roaming",
    LOCALAPPDATA: "/person/AppData/Local",
    HOMEDRIVE: "C:",
    HOMEPATH: "\\Users\\person",
    XDG_CONFIG_HOME: "/person/.config",
    USER: "person",
    USERNAME: "person",
    NODE_OPTIONS: "--require /person/preload.js",
  };
  for (const who of [{ harness: false }, { harness: true, key: "the-key" }]) {
    const env = environment(runner, bench, who);
    assert.deepEqual(Object.keys(env).filter((name) => !["HOME", "USERPROFILE", "CLAUDE_CONFIG_DIR", "HIVE_HOME", HARNESS_KEY, "DISABLE_AUTOUPDATER", "OTEL_LOGS_EXPORT_INTERVAL"].includes(name)), ["PATH", "Path", "SystemRoot", "LANG", "TERM"]);
  }
});

test("no process of a bench inherits a variable of the harness, of telemetry or of Hive, and its folders are the bench's", () => {
  const bench = benchAt(path.join(temporary, "canary"), temporary, look());
  const inherited = { PATH: "/bin", CLAUDE_CONFIG_DIR: "/person/profile", ANTHROPIC_API_KEY: "planted", ANTHROPIC_BASE_URL: "http://planted", OTEL_EXPORTER_OTLP_ENDPOINT: "http://planted", HIVE_HOME: "/person/hive", HOME: "/person", claude_code_x: "planted" };
  for (const who of [{ harness: false }, { harness: true, key: "the-key" }]) {
    const env = environment(inherited, bench, who);
    assert.equal(env.PATH, "/bin");
    assert.equal(env.CLAUDE_CONFIG_DIR, bench.profile);
    assert.equal(env.HIVE_HOME, bench.hive);
    assert.equal(env.HOME, bench.home);
    assert.equal(env.USERPROFILE, bench.home);
    assert.ok(!Object.values(env).includes("planted") && !Object.values(env).includes("http://planted"), JSON.stringify(Object.keys(env)));
    assert.equal(env.claude_code_x, undefined);
  }
});

test("a key given with white space around it is taken without it, as the harness takes it, and one with white space within is refused", () => {
  const key = "hive-canary-invented-key-0009-qrstuvwxyzabcdef";
  for (const given of [`${key}\n`, `${key}\r\n`, ` ${key}`, `\t${key} `]) {
    const taken = keyOf({ [KEY_VARIABLE]: given });
    assert.equal(taken, key, JSON.stringify(given));
    // The search of the recording looks for the key as the harness wrote it, plainly, in hex and in
    // base64 at an alignment where a padded key is never found.
    for (const written of [`{"tool_response":{"stdout":"ANTHROPIC_API_KEY=${key}"}}`, Buffer.from(key).toString("hex"), Buffer.from(key).toString("base64")]) assert.ok(holdsKey(written, taken), written);
  }
  assert.throws(() => keyOf({}), /names no key/);
  assert.throws(() => keyOf({ [KEY_VARIABLE]: " \n" }), /names no key/);
  assert.throws(() => keyOf({ [KEY_VARIABLE]: `${key.slice(0, 10)} ${key.slice(10)}` }), /white space within it/);
});

test("the key reaches the harness alone, under the one name that the harness reads", () => {
  const bench = benchAt(path.join(temporary, "canary"), temporary, look());
  assert.equal(environment({}, bench, { harness: true, key: "the-key" })[HARNESS_KEY], "the-key");
  assert.equal(environment({}, bench, { harness: false, key: "the-key" })[HARNESS_KEY], undefined);
  assert.throws(() => environment({}, bench, { harness: true }), new RegExp(KEY_VARIABLE));
});

test("the files of the bench carry a planted value at the doors of a file, of a file name and of a folder name", () => {
  const files = data();
  assert.ok(files.some((f) => holdsPlanted(f.text)), "a planted text");
  assert.ok(files.some((f) => /hive-planted-file-name-/.test(f.path)), "a planted file name");
  assert.ok(files.some((f) => /hive-planted-folder-name-/.test(f.path)), "a planted folder name");
  assert.ok(files.some((f) => f.path === ".hive/project.toml" && /name = "hive"/.test(f.text)), "the project hive");
});

test("no module of the canary reads the home folder of the user that runs it, or names a folder of the harness there", () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  // The one list of names that a bench refuses above it is only looked for, never read.
  const only = 'export const ABOVE = [".git", "CLAUDE.md", "CLAUDE.local.md", ".claude"]; // only looked for';
  // The one profile below a home that the canary names is that of the bench's own home.
  const own = 'export const defaultProfile = (/** @type {Bench} */ bench) => path.join(bench.home, ".claude"); // the bench\'s own';
  for (const file of fs.readdirSync(here).filter((name) => name.endsWith(".mjs") && !name.endsWith(".test.mjs"))) {
    const source = fs.readFileSync(path.join(here, file), "utf8");
    if (file === "bench.mjs") for (const line of [only, own]) assert.equal(source.split(line).length, 2, "bench.mjs names each once");
    assert.doesNotMatch(source.split(only).join("").split(own).join(""), /homedir|process\.env\.(HOME|USERPROFILE|CLAUDE_CONFIG_DIR|APPDATA)\b|[\s"'`~/\\]\.claude\b|credentials/i, file);
  }
  const bench = fs.readFileSync(path.join(here, "bench.mjs"), "utf8");
  assert.deepEqual(bench.match(/\bABOVE\b[^\n]*/g)?.filter((line) => !line.startsWith("ABOVE = ") && !line.startsWith("ABOVE`]")), ["ABOVE.find((one) => look.exists(path.join(at, one)));"], "the list is used to ask whether a name is there, and nothing else");
});

test("a planted value is found in base64 at each of its three alignments, in both alphabets, as the kit finds it", () => {
  const value = Buffer.from(planted("file", 7));
  // Bytes around the value that give the characters `+` and `/` in base64, and `-` and `_` in
  // base64url, so that both alphabets are read.
  const around = [Buffer.alloc(0), Buffer.from([0xfb]), Buffer.from([0xff, 0xfe])];
  for (const before of around) {
    for (const after of around) {
      const bytes = Buffer.concat([before, value, after]);
      for (const alphabet of /** @type {const} */ (["base64", "base64url"])) {
        const text = `{"data":"${bytes.toString(alphabet)}"}`;
        assert.ok(!text.includes(MARK), "the value is not there as it is");
        assert.ok(holdsPlanted(text), `${alphabet} with ${before.length} bytes before and ${after.length} after`);
      }
    }
  }
  assert.ok(holdsPlanted(Buffer.from(planted("tool", 1)).toString("hex").toUpperCase()), "hex in capitals");
  assert.ok(holdsPlanted(`path/${planted("folder-name", 1).toUpperCase()}/x`), "the value in capitals");
  assert.ok(!holdsPlanted(Buffer.from("hive-plant-file-0001 and nothing else").toString("base64")), "a word that only looks like the mark");
  const { cores } = spellingsOf(MARK);
  assert.equal(cores.length, 6, "three alignments in two alphabets");
  for (const core of cores) assert.ok(core.length >= Math.floor((8 * MARK.length) / 6) - 2, "a core of an alignment is most of the value");
});

test("no word of the scrubber's own list of invented words is planted, so that a scrub cannot hide one", () => {
  const words = fs.readFileSync(path.join(here, "..", "..", "crates", "hive-testkit", "src", "scrub", "words.rs"), "utf8");
  const literals = (/** @type {string} */ from, /** @type {string} */ to) => {
    const start = words.indexOf(from);
    assert.ok(start >= 0, `words.rs holds ${from}`);
    const end = words.indexOf(to, start);
    return [...words.slice(start, end).matchAll(/"([^"\\]+)"/g)].map((m) => m[1]);
  };
  const invented = new Set([...literals("pub const OWNER", ";"), ...literals("pub fn names", "\n}"), ...literals("pub const WORDS", "];")]);
  assert.ok(invented.has("alder") && invented.has("shop-backend") && invented.has("dev") && invented.size >= 30, `the lists of words.rs read: ${invented.size} words`);
  const planted = [...data().flatMap((file) => [file.path, file.text]), ...prompts({ file: data()[1].path, second: data()[2].path }).map((prompt) => prompt.keys)];
  for (const text of planted) {
    for (const word of text.split(/[^A-Za-z0-9-]+/).flatMap((whole) => [whole, ...whole.split("-")])) {
      assert.ok(!invented.has(word), `the bench plants ${JSON.stringify(word)}, a word of the scrubber's own list`);
    }
  }
});
