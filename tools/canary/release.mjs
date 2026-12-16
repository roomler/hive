// The newest release of the harness, and where it stands against the releases that the adapter
// was tested against (block B24, steps 1 and 4).
//
// The newest release is the one that the registry of npm names under the tag `latest` of the
// harness's package. The canary installs the package of its platform alone, at that version,
// without running a script of any package, and starts the one program in it without a shell.
//
// The tested releases are the lines of the tested file of the adapter, `TESTED_FILE`, which block
// B12 holds. A line names a release and how it was tested: by its fixtures, or by the canary,
// which found its shapes equal to those of the fixtures of the release that the line names. A
// green night on a release that the file does not name raises the file by one line, in a change
// that a person lands ([`raised`]).
//
// Nothing here asks the network: the answer of the registry is given, and `main.mjs` asks for it.
// A test gives a recorded answer of its own.

/** The package of the harness in the registry of npm. */
export const PACKAGE = "@anthropic-ai/claude-code";

/** The tested file of the adapter of Claude Code, from the root of the checkout. */
export const TESTED_FILE = "crates/hive-claude/src/versions/tested.txt";

/** The platform packages of the harness, by the system and the processor of a runner. */
export const PLATFORMS = {
  "linux-x64": "@anthropic-ai/claude-code-linux-x64",
  "linux-arm64": "@anthropic-ai/claude-code-linux-arm64",
  "darwin-arm64": "@anthropic-ai/claude-code-darwin-arm64",
  "win32-x64": "@anthropic-ai/claude-code-win32-x64",
};

/**
 * A release of the harness.
 * @typedef {{ version: string, published: string | null }} Release
 */

/**
 * A line of the tested file: the release, how it was tested, and for a release that the canary
 * tested, the release whose fixtures stand for it.
 * @typedef {{ version: string, by: "fixtures" | "canary", like: string | null }} TestedLine
 */

/**
 * Where the newest release stands: named by the tested file, newer than every line of it, or
 * older than its newest line, as after a release that the vendor took back.
 * @typedef {"tested" | "new" | "older"} Standing
 */

/** A version as the harness writes it: three numbers. */
const VERSION = /^(\d+)\.(\d+)\.(\d+)$/;

/**
 * The newest release, from the answer of the registry for the package (`GET /<package>`): the
 * version under the tag `latest`, and when the registry says it was published.
 * @param {unknown} answer
 * @returns {Release}
 */
export function newest(answer) {
  const latest = /** @type {any} */ (answer)?.["dist-tags"]?.latest;
  if (typeof latest !== "string" || !VERSION.test(latest)) throw new Error("the registry names no version of three numbers under the tag latest");
  const published = /** @type {any} */ (answer)?.time?.[latest];
  return { version: latest, published: typeof published === "string" ? published : null };
}

/**
 * Two versions compared by their numbers.
 * @param {string} a
 * @param {string} b
 * @returns {-1 | 0 | 1}
 */
export function compareVersions(a, b) {
  const [x, y] = [a, b].map((v) => {
    const m = VERSION.exec(v);
    if (!m) throw new Error(`no version of three numbers: ${JSON.stringify(v)}`);
    return m.slice(1).map(Number);
  });
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
  return 0;
}

/**
 * The lines of the tested file. A comment starts with `#`. A line is `<version> fixtures`, or
 * `<version> canary <version>`, the second an earlier line of the form `fixtures`. A line of any
 * other form, a version named twice, and a file out of order are refused.
 * @param {string} text
 * @returns {TestedLine[]}
 */
export function testedOf(text) {
  /** @type {TestedLine[]} */
  const lines = [];
  text.split("\n").forEach((raw, index) => {
    const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
    if (line === "" || line.startsWith("#")) return;
    const at = `line ${index + 1} of the tested file`;
    const m = /^(\d+\.\d+\.\d+) (?:(fixtures)|(canary) (\d+\.\d+\.\d+))$/.exec(line);
    if (!m) throw new Error(`${at} is no "<version> fixtures" and no "<version> canary <version>": ${JSON.stringify(line)}`);
    const [version, like] = [m[1], m[4] ?? null];
    if (lines.some((one) => one.version === version)) throw new Error(`${at} names ${version} a second time`);
    const last = lines.at(-1);
    if (last && compareVersions(version, last.version) < 0) throw new Error(`${at} names ${version} after ${last.version}: the lines run from the oldest to the newest`);
    if (like !== null && !lines.some((one) => one.version === like && one.by === "fixtures")) throw new Error(`${at} names ${like} for the fixtures of ${version}, and no earlier line names ${like} fixtures`);
    lines.push({ version, by: m[2] ? "fixtures" : "canary", like });
  });
  return lines;
}

/**
 * Where a release stands against the tested lines.
 * @param {Release} release
 * @param {TestedLine[]} tested
 * @returns {Standing}
 */
export function standing(release, tested) {
  if (tested.some((line) => line.version === release.version)) return "tested";
  const last = tested.at(-1);
  return last === undefined || compareVersions(release.version, last.version) > 0 ? "new" : "older";
}

/**
 * The tested file with the line of a release that a green canary found equal in shape to the
 * fixtures of `like`, at its end. The rest of the file stays byte for byte, with a line end after
 * its last line where it had none. A release that the file names already, one older than its
 * newest line, and a `like` that names no fixtures are refused, as [`testedOf`] refuses them.
 * @param {string} text
 * @param {string} version
 * @param {string} like
 * @returns {string}
 */
export function raised(text, version, like) {
  const end = text.includes("\r\n") ? "\r\n" : "\n";
  const before = text === "" || text.endsWith("\n") ? text : `${text}${end}`;
  const after = `${before}${version} canary ${like}${end}`;
  // The file with the line must read: the release is new, and newer than every line, and `like`
  // names fixtures.
  testedOf(after);
  return after;
}

/**
 * The platform package for a system and a processor, as Node names them.
 * @param {string} platform `process.platform`
 * @param {string} arch `process.arch`
 * @returns {string}
 */
export function platformPackage(platform, arch) {
  const name = PLATFORMS[/** @type {keyof typeof PLATFORMS} */ (`${platform}-${arch}`)];
  if (!name) throw new Error(`the canary runs on no ${platform} on ${arch}`);
  return name;
}

/**
 * The one program of an installed platform package: the file named `claude`, or `claude.exe` on
 * Windows, among the paths of the package relative to its folder. None, or more than one, is an
 * error that names what the package holds of that name.
 * @param {string[]} files
 * @param {string} platform
 * @returns {string}
 */
export function binaryIn(files, platform) {
  const windows = platform === "win32";
  const name = windows ? "claude.exe" : "claude";
  const found = files.filter((file) => {
    const base = file.split(/[\\/]/).at(-1) ?? "";
    return windows ? base.toLowerCase() === name : base === name;
  });
  if (found.length !== 1) throw new Error(`the platform package holds ${found.length} files named ${name}, where it holds one${found.length > 1 ? `: ${found.join(", ")}` : ""}`);
  return found[0];
}
