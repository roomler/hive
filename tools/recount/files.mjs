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

/**
 * The file of a session and the files of its workers.
 * @param {string} sessionFile the path of `<session id>.jsonl`
 * @returns {File[]}
 */
export function filesOf(sessionFile) {
  void sessionFile;
  throw new Error("to do: filesOf");
}

/**
 * The files of the given sessions, found in the folders of the projects under `projects/`: one
 * level of folders, one name each. A session found twice, or not at all, is said, never guessed.
 * @param {string} projects the folder `projects/` of the harness's configuration folder
 * @param {string[]} sessions the harness's ids of the root sessions of the run
 * @returns {{ found: string[], missing: string[], twice: string[] }}
 */
export function findSessions(projects, sessions) {
  void projects;
  void sessions;
  throw new Error("to do: findSessions");
}

/**
 * The folder `projects/` of the harness on this node: `CLAUDE_CONFIG_DIR`, or `.claude` in the
 * user's home folder.
 * @param {Record<string, string | undefined>} env
 * @param {string} userHome
 * @returns {string}
 */
export function projectsOf(env, userHome) {
  void env;
  void userHome;
  throw new Error("to do: projectsOf");
}
