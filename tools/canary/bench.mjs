// The bench: the folders of one session of the canary, the files that the session works on, and
// the environment of every process that the canary starts (block B24, step 1).
//
// The rules of the hand-made recordings are rules of this code:
//
// - A session runs in a folder that the canary makes under a temporary folder of the run, outside
//   every checkout of git, below no file or folder of the harness's own ([`ABOVE`]), and never in
//   the checkout of Hive ([`benchAt`]). The harness reads such a file of every folder above the
//   one it starts in, so a bench under a person's home, where the temporary folder of Windows
//   lies, is refused, and so is one whose temporary folder is a link into such a home, since the
//   harness starts in the real path of its folder. The canary only asks whether such a name is
//   there, and reads none of it.
// - Nothing of the person's own configuration is read or written. Every process gets a profile of
//   the harness (`CLAUDE_CONFIG_DIR`), a home folder (`HOME`, `USERPROFILE`) and a home of Hive
//   (`HIVE_HOME`) inside the bench, and of the inherited variables only those of [`KEPT`], which
//   a program needs to start and to find the programs of the system ([`environment`]). Those of the
//   forge's runner, which would let a process of the session write the job's summary or the
//   environment of a later step, and those that point at the person's own folders, are dropped
//   with every other.
// - The login is an API account alone: the harness gets the key that the canary was given, under
//   the one name that the harness reads for it, and no process of Hive gets it. The key is given
//   without white space around it, or is refused ([`keyOf`]).
// - What the session is asked to do stays inside the bench's workspace, on files of invented words
//   that carry planted values at every door of the scrubber ([`data`]), so that a scrub that
//   leaves one fails.
//
// A runner of the forge is clean and holds nothing of the person's, but the same code runs on a
// node of the person's, where these rules are what keeps their configuration out of reach.

import path from "node:path";

/** The variable in which the canary is given the key of the API account. */
export const KEY_VARIABLE = "HIVE_CANARY_API_KEY";

/** The name under which the harness reads the key of an API account. */
export const HARNESS_KEY = "ANTHROPIC_API_KEY";

/**
 * The inherited variables that a process of the bench gets, by their names in capitals, compared
 * in any case: the path of programs, what Windows needs to start a program and find its own
 * folders, the temporary folder, the language and the terminal, and the shell. None names the
 * person, the runner or a folder of the person's own: `APPDATA`, `LOCALAPPDATA`, `HOMEDRIVE`,
 * `HOMEPATH`, `XDG_*`, `USER`, `USERNAME`, `GITHUB_*`, `RUNNER_*`, `ACTIONS_*` and `CI` are dropped
 * with every other, and so are those of the harness, of telemetry and of Hive.
 */
export const KEPT = [
  "PATH",
  "PATHEXT",
  "SYSTEMROOT",
  "SYSTEMDRIVE",
  "WINDIR",
  "COMSPEC",
  "OS",
  "NUMBER_OF_PROCESSORS",
  "PROCESSOR_ARCHITECTURE",
  "PROGRAMFILES",
  "PROGRAMFILES(X86)",
  "PROGRAMW6432",
  "COMMONPROGRAMFILES",
  "TEMP",
  "TMP",
  "TMPDIR",
  "LANG",
  "LANGUAGE",
  "LC_ALL",
  "LC_CTYPE",
  "LC_MESSAGES",
  "TZ",
  "TERM",
  "COLORTERM",
  "SHELL",
];

/** The inherited variables of the harness, of telemetry and of Hive, by the start of their names, which no process of the bench gets. */
export const DROPPED = /^(CLAUDE|ANTHROPIC|OTEL|HIVE)/i;

/** The project that the bench's workspace declares, so that Hive files the session under it. */
export const PROJECT = { name: "hive", id: "01938000-0000-7000-8000-0000000c4a77" };

/** The folders of a bench, below its root, that `install` makes. */
export const FOLDERS = ["workspace", "profile", "home", "hive", "harness", "recording", "out"];

/**
 * What a folder at or above a bench may not hold: a checkout of git, and the files and the folder
 * of the harness's own that it reads in every folder above the one it starts in. These are the one
 * place where the canary names them, and it only asks whether they are there ([`heldAbove`]).
 */
export const ABOVE = [".git", "CLAUDE.md", "CLAUDE.local.md", ".claude"]; // only looked for

/**
 * The folders of one bench, each an absolute path. `fixture` is made by the scrub, and must not
 * exist before it. `searched` is the recording once the step of the session has searched it for
 * the key and found none, the one folder that the scrub reads. `calls` is the file in which the
 * recorder notes how each of Hive's commands under it ended.
 * @typedef {{ root: string, workspace: string, profile: string, home: string, hive: string,
 *   harness: string, recording: string, searched: string, fixture: string, out: string, calls: string }} Bench
 */

/**
 * What the canary may ask of the file system to place a bench.
 * @typedef {{ exists: (p: string) => boolean, real: (p: string) => string }} Look
 */

/**
 * The folders of the bench at `root`, as [`benchAt`] made it.
 * @param {string} root
 * @returns {Bench}
 */
export function benchIn(root) {
  const at = path.resolve(root);
  /** @type {Record<string, string>} */
  const folders = Object.fromEntries(FOLDERS.map((name) => [name, path.join(at, name)]));
  return /** @type {Bench} */ ({ root: at, ...folders, searched: path.join(at, "searched"), fixture: path.join(at, "fixture"), calls: path.join(at, "calls.jsonl") });
}

/**
 * The folders of a bench at `root`, which must not exist yet, lie inside `temporary`, and lie in
 * no checkout of git and below no file of the harness's own: no folder at or above it holds a name
 * of [`ABOVE`]. Refuses with words that name the rule.
 * @param {string} root
 * @param {string} temporary
 * @param {Look} look
 * @returns {Bench}
 */
export function benchAt(root, temporary, look) {
  const at = path.resolve(root);
  if (look.exists(at)) throw new Error("a bench is made in a folder that does not exist yet");
  const under = path.relative(look.real(temporary), path.join(look.real(path.dirname(at)), path.basename(at)));
  if (under === "" || under.startsWith("..") || path.isAbsolute(under)) throw new Error("a bench lies inside the temporary folder of its run");
  const held = heldAbove(path.dirname(at), look);
  if (held?.name === ".git") throw new Error("a bench lies in no checkout of git, and this one lies in one");
  if (held) throw new Error(`a bench lies below no file of the harness's own, and a folder above this one holds ${held.name}, which the harness would read: give the run a temporary folder outside the person's home (RUNNER_TEMP)`);
  return benchIn(at);
}

/**
 * The nearest folder at or above `folder` that holds a name of [`ABOVE`], with that name, or
 * null: one walk up to the root from the path as given, which looks for each name at each folder,
 * and one from its real path, where a link leads elsewhere, since a program started in the folder
 * finds itself in the real path and reads the folders above that one. `folder` exists.
 * @param {string} folder
 * @param {Look} look
 * @returns {{ at: string, name: string } | null}
 */
export function heldAbove(folder, look) {
  const given = path.resolve(folder);
  for (const from of new Set([given, path.resolve(look.real(given))])) {
    for (let at = from; ; ) {
      const name = ABOVE.find((one) => look.exists(path.join(at, one)));
      if (name !== undefined) return { at, name };
      const up = path.dirname(at);
      if (up === at) break;
      at = up;
    }
  }
  return null;
}

/**
 * The key of the API account that the canary was given in [`KEY_VARIABLE`], without the white
 * space around it, as a secret stored with a line end holds it. A key that names nothing, or
 * that holds white space within it, is refused: the harness would not take it, and the search of
 * the recording would look for another value than the one the harness wrote.
 * @param {Record<string, string | undefined>} env
 * @returns {string}
 */
export function keyOf(env) {
  const key = (env[KEY_VARIABLE] ?? "").trim();
  if (key === "") throw new Error(`the session runs on an API account, and ${KEY_VARIABLE} names no key`);
  if (/\s/.test(key)) throw new Error(`the key in ${KEY_VARIABLE} holds white space within it, and a key of an API account holds none`);
  return key;
}

/**
 * How often the harness sends a request again that the provider refused, before it says so at its hook
 * `StopFailure`. Its own count is ten, with a pause that doubles up to 32 seconds, a refused key included:
 * that takes as long as the bound of a step, and the night would not name the refusal.
 */
export const RETRIES = { name: "CLAUDE_CODE_MAX_RETRIES", count: 6 };

/**
 * The environment of a process of the bench: the inherited variables of [`KEPT`] alone, and the
 * folders of the bench. Only the harness gets the key.
 * @param {Record<string, string | undefined>} inherited
 * @param {Bench} bench
 * @param {{ harness: boolean, key?: string }} who
 * @returns {Record<string, string>}
 */
export function environment(inherited, bench, who) {
  /** @type {Record<string, string>} */
  const env = {};
  for (const [name, value] of Object.entries(inherited)) if (value !== undefined && KEPT.includes(name.toUpperCase()) && !DROPPED.test(name)) env[name] = value;
  env.HOME = bench.home;
  env.USERPROFILE = bench.home;
  env.CLAUDE_CONFIG_DIR = bench.profile;
  env.HIVE_HOME = bench.hive;
  if (who.harness) {
    if (!who.key) throw new Error(`the harness of the canary runs on an API account, and ${KEY_VARIABLE} names none`);
    env[HARNESS_KEY] = who.key;
    env.DISABLE_AUTOUPDATER = "1";
    env.OTEL_LOGS_EXPORT_INTERVAL = "1000";
    env[RETRIES.name] = String(RETRIES.count);
  }
  return env;
}

/** The text of `.hive/project.toml` in the bench's workspace. */
export function projectFile() {
  return `# The project of the canary's bench. Its id is invented.\nid = "${PROJECT.id}"\nname = "${PROJECT.name}"\n`;
}

/**
 * A planted value of the test kit, as `hive_testkit::scrub::planted::value` writes it.
 * @param {string} door
 * @param {number} count
 */
export const planted = (door, count) => `hive-planted-${door}-${String(count).padStart(4, "0")}`;

/** The mark of every planted value. */
export const MARK = "hive-planted-";

/**
 * The spellings under which a value is searched: the value in lower case, its bytes in hex in
 * lower case, and the characters of its base64 that no byte around it changes, at each of the
 * three alignments of its first byte, in the alphabet of base64 and in that of base64url. A
 * character of base64 holds six bits, so the core of an alignment runs from the first character
 * that starts inside the value to the last one that ends inside it, as the kit's
 * `planted::holds` cuts it.
 * @param {string} value
 * @returns {{ lower: string, hex: string, cores: string[] }}
 */
export function spellingsOf(value) {
  const bytes = Buffer.from(value, "utf8");
  if (bytes.length < 3) throw new Error("a value is searched for at three bytes or more, since a shorter one has no core in base64");
  /** @type {string[]} */
  const cores = [];
  for (let before = 0; before < 3; before++) {
    const written = Buffer.concat([Buffer.alloc(before), bytes]).toString("base64").replace(/=+$/, "");
    const core = written.slice(Math.ceil((8 * before) / 6), Math.floor((8 * (before + bytes.length)) / 6));
    cores.push(core, core.replace(/\+/g, "-").replace(/\//g, "_"));
  }
  return { lower: value.toLowerCase(), hex: bytes.toString("hex"), cores };
}

/**
 * Whether a text holds a value: in any case, in hex in any case, or in base64 at any alignment in
 * either alphabet ([`spellingsOf`]).
 * @param {string} text
 * @param {string} value
 * @returns {boolean}
 */
export function holdsValue(text, value) {
  const { lower, hex, cores } = spellingsOf(value);
  const folded = text.toLowerCase();
  return folded.includes(lower) || folded.includes(hex) || cores.some((core) => text.includes(core));
}

/**
 * Whether a text holds a planted value, in any case, in hex or in base64, as the kit's
 * `planted::holds` finds it: the mark of every planted value, under any of its spellings.
 * @param {string} text
 * @returns {boolean}
 */
export function holdsPlanted(text) {
  return holdsValue(text, MARK);
}

/** The file of the workspace that the session reads, by its path from the project. */
export const READ_FILE = `notes/${planted("folder-name", 1)}/${planted("file-name", 1)}.txt`;

/** The file of the workspace whose words a sub-agent counts, by its path from the project. */
export const COUNTED_FILE = "notes/second.txt";

/**
 * The files of the bench's workspace, by their paths from the project, with invented words and a
 * planted value at the doors of a file, of the name of a file and of the name of a folder.
 * @returns {{ path: string, text: string }[]}
 */
export function data() {
  return [
    { path: ".hive/project.toml", text: projectFile() },
    { path: READ_FILE, text: `${planted("file", 1)}\nwillow ochre tamarind\nsaffron umber\n` },
    { path: COUNTED_FILE, text: `${planted("file", 2)} is the first word here.\n` },
  ];
}
