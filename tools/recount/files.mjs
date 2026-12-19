// The files of the transcripts of a run, found by their names.
//
// Claude Code keeps the transcript of a session as `<session id>.jsonl` in the folder of its project,
// under `projects/` of its configuration folder, and the transcript of each worker of that session
// as `agent-<worker id>.jsonl` in `<session id>/subagents/` beside it. The recount reads the file of
// each root session that it is given and the workers' files under that session's folder, and no
// other file. It takes files that end in `.jsonl` alone, and follows no link.
//
// It never opens a file of the configuration folder outside `projects/`: no settings, and no file or
// store of the harness's login. It opens every file for reading only. On Windows Node opens a file
// with every sharing flag, so a harness that holds the file open and appends to it is not stopped.

import fs from "node:fs";
import path from "node:path";

/**
 * @typedef {object} File
 * @property {string} path on the node, never published
 * @property {"session" | "worker"} kind
 * @property {string} session the id of its session, from its name or the name of its folder
 * @property {string | null} worker the id of its worker, from its name
 */

/** The ending of the name of a transcript. */
export const ENDING = ".jsonl";

/** The folder of the workers under the folder of a session. */
export const WORKERS = "subagents";

/** The start of the name of a worker's transcript. */
export const WORKER_START = "agent-";

/** The id of a session as a name of a file can hold it: no separator, and no `.` or `..`. */
const SESSION = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;

/**
 * Whether a path is a plain file, and no link.
 * @param {string} at
 */
function plainFile(at) {
  try {
    return fs.lstatSync(at).isFile();
  } catch {
    return false;
  }
}

/**
 * Whether a path is a folder, and no link or junction.
 * @param {string} at
 */
function plainFolder(at) {
  try {
    return fs.lstatSync(at).isDirectory();
  } catch {
    return false;
  }
}

/**
 * The file of a session and the files of its workers.
 * @param {string} sessionFile the path of `<session id>.jsonl`
 * @returns {File[]}
 */
export function filesOf(sessionFile) {
  const name = path.basename(sessionFile);
  if (!name.endsWith(ENDING)) throw new Error(`the file of a session ends in ${ENDING}: ${name}`);
  if (!plainFile(sessionFile)) throw new Error(`the file of a session is a plain file and no link: ${name}`);
  const session = name.slice(0, -ENDING.length);
  /** @type {File[]} */
  const files = [{ path: sessionFile, kind: "session", session, worker: null }];
  const folder = path.join(path.dirname(sessionFile), session);
  const workers = path.join(folder, WORKERS);
  if (!plainFolder(folder) || !plainFolder(workers)) return files;
  const names = fs
    .readdirSync(workers, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.startsWith(WORKER_START) && entry.name.endsWith(ENDING) && entry.name.length > WORKER_START.length + ENDING.length)
    .map((entry) => entry.name)
    .sort();
  for (const worker of names) files.push({ path: path.join(workers, worker), kind: "worker", session, worker: worker.slice(WORKER_START.length, -ENDING.length) });
  return files;
}

/**
 * The files of the given sessions, found in the folders of the projects under `projects/`: one
 * level of folders, one name each. A session found twice, or not at all, is said, never guessed.
 * @param {string} projects the folder `projects/` of the harness's configuration folder
 * @param {string[]} sessions the harness's ids of the root sessions of the run
 * @returns {{ found: string[], missing: string[], twice: string[] }}
 */
export function findSessions(projects, sessions) {
  const wanted = [...new Set(sessions)];
  const named = new Set(wanted.filter((id) => SESSION.test(id)));
  /** @type {Map<string, string[]>} */
  const where = new Map();
  const folders = plainFolder(projects)
    ? fs
        .readdirSync(projects, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
        .sort()
    : [];
  for (const folder of folders) {
    const inside = path.join(projects, folder);
    for (const entry of fs.readdirSync(inside, { withFileTypes: true })) {
      if (!entry.isFile() || !entry.name.endsWith(ENDING)) continue;
      const id = entry.name.slice(0, -ENDING.length);
      if (!named.has(id)) continue;
      where.set(id, [...(where.get(id) ?? []), path.join(inside, entry.name)]);
    }
  }
  /** @type {{ found: string[], missing: string[], twice: string[] }} */
  const out = { found: [], missing: [], twice: [] };
  for (const id of wanted) {
    const paths = where.get(id) ?? [];
    if (paths.length === 0) out.missing.push(id);
    else if (paths.length > 1) out.twice.push(id);
    else out.found.push(paths[0]);
  }
  return out;
}

/**
 * The folder `projects/` of the harness on this node: `CLAUDE_CONFIG_DIR`, or `.claude` in the
 * user's home folder. The paths of a system are given for a test to name another system's.
 * @param {Record<string, string | undefined>} env
 * @param {string} userHome
 * @param {path.PlatformPath} [paths]
 * @returns {string}
 */
export function projectsOf(env, userHome, paths = path) {
  const config = env.CLAUDE_CONFIG_DIR;
  return paths.join(typeof config === "string" && config !== "" ? config : paths.join(userHome, ".claude"), "projects");
}

/**
 * The text of a transcript, read where it lies and for reading only. A link is refused: on POSIX
 * the file is opened with `O_NOFOLLOW` as well.
 * @param {string} file
 * @returns {string}
 */
export function readText(file) {
  if (!plainFile(file)) throw new Error(`a transcript is a plain file and no link: ${path.basename(file)}`);
  const fd = fs.openSync(file, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW ?? 0));
  try {
    return fs.readFileSync(fd, "utf8");
  } finally {
    fs.closeSync(fd);
  }
}

/**
 * The files of a run with their texts, as the recount takes them.
 * @param {File[]} files
 * @returns {{ file: File, text: string }[]}
 */
export function readAll(files) {
  return files.map((file) => ({ file, text: readText(file.path) }));
}
