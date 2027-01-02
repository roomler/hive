// The processes of a session that Hive launched, as the launched steps of the canary know them
// (block B24, ticket #321).
//
// - Hive's keeper of a session and the harness under it are known by what Hive writes of them while the
//   session runs: in the folder of the session in the home of Hive, `tree.json` holds the id and the start
//   of the harness and the start of the keeper, and `keeper.json` the id of the keeper
//   (`crates/hive/src/daemon/launched/keeper.rs`, `Record` and `Reach`). Both files go as the session ends,
//   so they are read before. `keeper.json` holds the token of the keeper beside it: the numbers are taken
//   out of the text by their names, and nothing else of it is kept ([`knownOf`]).
// - A process is one of those only by its id and its start together ([`runs`]), since the system gives the
//   id of a process that ended to another one. The canary ends no process that it does not know so.
// - A process whose command line names a folder of the bench may be one that the session left, or an editor
//   of a person. Nobody can tell by the words, so such a process is named and never ended ([`naming`]).
//
// The module starts nothing: `main.mjs` runs the commands that it gives, and reads the files.

/** Where Hive keeps what it writes of a session, in its home: a folder a session, with these two files. */
export const RECORDS = { folder: "sessions", keeper: "keeper.json", tree: "tree.json" };

/**
 * A process that Hive names: what it is, its id, and its start as the system counts it. The start is a text,
 * since that of Windows is a greater number than JavaScript holds exactly.
 * @typedef {{ role: "keeper" | "harness", id: number, start: string }} Known
 */

/** A process whose command line names a folder of the bench. @typedef {{ id: number, line: string }} Named */

/** A number of a file of JSON by its name, as it is written there, or null where it holds none. */
const numberIn = (/** @type {string | null} */ text, /** @type {string} */ name) => new RegExp(`"${name}"\\s*:\\s*([1-9]\\d*)\\s*[,}]`).exec(text ?? "")?.[1] ?? null;

/**
 * The processes of a session that Hive's two files name with an id and a start. One of which either is
 * missing is none of them: it could not be told from a later process with its id.
 * @param {string | null} keeper the text of `keeper.json`, or null where it is not there
 * @param {string | null} tree the text of `tree.json`
 * @returns {Known[]}
 */
export function knownOf(keeper, tree) {
  /** @type {[Known["role"], string | null, string | null][]} */
  const found = [
    ["harness", numberIn(tree, "harness"), numberIn(tree, "start")],
    ["keeper", numberIn(keeper, "keeper"), numberIn(tree, "keeper_start")],
  ];
  return found.flatMap(([role, id, start]) => (id === null || start === null ? [] : [{ role, id: Number(id), start }]));
}

/**
 * The start of a process in its file `/proc/<id>/stat` of Linux, in ticks since the system started, or null. One that
 * ended, and that its parent did not ask for yet, still has the file and its start, and runs no more.
 * @param {string} text
 * @returns {string | null}
 */
export function startInStat(text) {
  const fields = text.slice(text.lastIndexOf(")") + 1).trim().split(/\s+/);
  return fields[0] === "Z" || fields[0] === "X" ? null : (fields[19] ?? null);
}

/**
 * The command that says the starts of processes, a line each with the id before it, where a command does:
 * Linux says them in `/proc`. On macOS the state stands between the two, as one that ended may still be listed.
 * @param {string} platform
 * @param {number[]} ids
 */
export const starts = (platform, ids) =>
  platform === "win32"
    ? shell(PROCESSES, `Get-Process -Id ${ids.join(",")} -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Id) $($_.StartTime.ToFileTimeUtc())" }`)
    : { program: "ps", args: ["-o", "pid=,stat=,lstart=", "-p", ids.join(",")] };

/** The modules of Windows' own PowerShell that hold the commands of the looks: `Get-Process`, and `Get-CimInstance`. */
const PROCESSES = "Microsoft.PowerShell.Management";
const CIM = "CimCmdlets";

/**
 * A command of PowerShell that loads the one module that it needs by its place, and looks for no other. PowerShell
 * reads every module of the machine to find a command that it has not loaded, and remembers what it read in a folder
 * of the person's, which no process of the bench has: each look then took as long as the machine has modules, 12
 * to 20 seconds on a runner of the forge.
 * @param {string} module
 * @param {string} words
 */
const shell = (module, words) => ({
  program: "powershell",
  args: ["-NoProfile", "-NonInteractive", "-Command", `$PSModuleAutoLoadingPreference = "None"; Import-Module "$PSHOME\\Modules\\${module}\\${module}.psd1"; ${words}`],
});

/**
 * What the command [`starts`] said, by the id, without those that ended.
 * @param {string} platform
 * @param {string} text
 */
export const startsIn = (platform, text) =>
  new Map(
    text.split(/\r?\n/).flatMap((line) => {
      const read = (platform === "darwin" ? /^\s*(\d+)\s+([^Z\s]\S*)\s+(\S.*?)\s*$/ : /^\s*(\d+)(\s+)(\d+)\s*$/).exec(line);
      return read === null ? [] : [/** @type {[number, string]} */ ([Number(read[1]), read[3]])];
    }),
  );

/**
 * Whether a process that Hive names runs, by the start that the system says of its id now. Linux and Windows
 * say it as Hive writes it. `ps` of macOS says the second, in UTC as the canary asks it, where Hive writes microseconds.
 * @param {string} platform
 * @param {Known} known
 * @param {string | null | undefined} now
 * @returns {boolean}
 */
export function runs(platform, known, now) {
  if (!now) return false;
  if (platform !== "darwin") return now === known.start;
  return Date.parse(`${now} UTC`) / 1_000 === Math.floor(Number(known.start) / 1_000_000);
}

/**
 * Those of the processes that Hive names that run, by the starts that the system said. The canary asks for its own
 * as well: an answer that does not hold that one says nothing of the others, and is not taken for their end.
 * @param {string} platform
 * @param {Known[]} known
 * @param {Map<number, string | null>} now
 * @param {number} own
 * @returns {Known[]}
 */
export function running(platform, known, now, own) {
  if (!now.get(own)) throw new Error("the system did not say the starts of the processes");
  return known.filter((one) => runs(platform, one, now.get(one.id)));
}

/**
 * The command that ends a process of Windows by its id and its start: it holds the process before it looks at
 * the start, so the id goes to no other one in between. Elsewhere the canary looks and then sends the signal.
 * @param {Known} known
 */
export const ending = (known) => shell(PROCESSES, `$one = Get-Process -Id ${known.id} -ErrorAction SilentlyContinue; if ($one) { $null = $one.Handle; if ($one.StartTime.ToFileTimeUtc() -eq ${known.start}) { $one.Kill() } }`);

/** The command that lists every process with its id and its command line, a line each. */
export const listing = (/** @type {string} */ platform) =>
  platform === "win32"
    ? shell(CIM, 'Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)" }')
    : { program: "ps", args: ["-A", "-ww", "-o", "pid=,command="] };

/**
 * The processes in a listing ([`listing`]) whose command line names a folder of the bench, in any case and with
 * either slash, but the canary's own.
 * @param {string} text
 * @param {string[]} roots the root of the bench, as given and as its real path
 * @param {number} own
 * @returns {Named[]}
 */
export function naming(text, roots, own) {
  const folded = (/** @type {string} */ path) => path.replace(/[\\/]+/g, "/").toLowerCase();
  const names = roots.map(folded);
  return text.split(/\r?\n/).flatMap((line) => {
    const read = /^\s*(\d+)\s+(.*)$/.exec(line);
    return read !== null && Number(read[1]) !== own && names.some((name) => folded(read[2]).includes(`${name}/`)) ? [{ id: Number(read[1]), line: read[2] }] : [];
  });
}
