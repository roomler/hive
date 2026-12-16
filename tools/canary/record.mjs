// The recording of one session of the canary, in the form of the recordings that became the
// fixtures of the adapter (block B24, step 2).
//
// Hive's setup writes the hooks and the status line into the bench's profile
// (`hive setup claude --config-dir <profile>`). The canary wraps each command that setup wrote in
// its recorder, which runs the command as the harness would have, passes on what it prints and how
// it ends, and adds one line to the recording: a line of `hooks.jsonl` (`point`, `input`,
// `answer`) for a hook, and the input of the harness as a line of `status-line.jsonl` for the
// status line, written before Hive's command starts, so that the guard reads the cost that the
// harness reported however long Hive's command takes. Beside the recording, it notes how each of
// Hive's commands ended, its code and whether a hook's answer was JSON, as a line of the bench's
// `calls.jsonl`, which holds no value ([`callLine`]). Telemetry goes through a recording relay on `127.0.0.1` on its way to Hive, which
// adds the body of each export request to `telemetry.jsonl`, and never its headers, which carry
// the token of Hive. The transcript is copied from the profile once the session has ended.
// `recording.json` names the harness, its version, the system and the surfaces.
//
// A recording holds what the harness wrote, values and all, and never leaves the bench: only
// the scrub of the adapter's test reads it (`hive.mjs`, [`scrub`]), and only the fixture that the
// scrub writes is read further. Before the step that holds the key ends, the recording is searched
// for the key, and a recording that holds it is removed ([`clearedOfKey`]); one that holds none is
// moved to the bench's folder `searched`, the one folder that the scrub reads, so that a search
// that did not end, for any reason, leaves nothing that the scrub takes.

import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { HARNESS_KEY, holdsValue } from "./bench.mjs";
import { byForce, letGo } from "./session.mjs";

/** The files of a recording, as the scrubber of the test kit takes them (`scrub::FILES`). */
export const FILES = ["recording.json", "hooks.jsonl", "status-line.jsonl", "stream.jsonl", "transcript.jsonl", "telemetry.jsonl"];

/** The surfaces that a session of the canary records, as `recording.json` names them. */
export const SURFACES = ["hook_command", "status_line", "transcript", "telemetry"];

/** The words of a hook of Hive after its program: `hive hook claude-code` (`hive_claude::setup::HOOK_ARGS`). */
export const HOOK_ARGS = ["hook", "claude-code"];

/** The words in the command of Hive's status line before the key of the profile (`hive_claude::setup::STATUS_WORDS`). */
export const STATUS_WORDS = " statusline --profile ";

/** The words in the command of Hive's helper of the headers of telemetry before its port (`hive_claude::telemetry::export::HELPER_WORDS`). */
export const HELPER_WORDS = " telemetry headers --port ";

/** The members of a handler of a hook that setup writes. */
const HANDLER_KEYS = ["type", "command", "args", "async", "timeout"];

/**
 * `recording.json` of a session.
 * @param {string} version
 * @param {"linux" | "macos" | "windows"} system
 * @param {string[]} [surfaces] the surfaces recorded, all of [`SURFACES`] by default
 * @returns {string}
 */
export function recordingFile(version, system, surfaces = SURFACES) {
  return `${JSON.stringify({ harness: "claude-code", surfaces, system, version }, null, 2)}\n`;
}

/** Whether a value is an object of JSON, and no list. */
const isObject = (/** @type {unknown} */ value) => typeof value === "object" && value !== null && !Array.isArray(value);

/**
 * A word of a command line as a POSIX shell reads it, the shell in which the harness runs the
 * status line: `sh` off Windows, and Git Bash on Windows. A path of Windows is written with `/`,
 * which Git Bash reads where it would take `\` for an escape. A word of letters, digits and
 * `_ . / : -` alone stands bare, and any other in single quotes.
 * @param {string} word
 * @returns {string}
 */
export function shellWord(word) {
  const written = /^([A-Za-z]:)?\\/.test(word) ? word.replace(/\\/g, "/") : word;
  return /^[A-Za-z0-9_./:-]+$/.test(written) ? written : `'${written.replace(/'/g, "'\\''")}'`;
}

/**
 * Whether a handler of a hook is one that Hive's setup writes: a command in the form with no shell,
 * whose words hold `hook claude-code`, with no member that setup does not write.
 * @param {unknown} handler
 * @returns {boolean}
 */
export function isHivesHook(handler) {
  if (!isObject(handler)) return false;
  const one = /** @type {Record<string, unknown>} */ (handler);
  if (one.type !== "command" || typeof one.command !== "string" || !Array.isArray(one.args)) return false;
  const args = /** @type {unknown[]} */ (one.args);
  if (!args.every((arg) => typeof arg === "string")) return false;
  const at = args.indexOf(HOOK_ARGS[0]);
  return at >= 0 && args[at + 1] === HOOK_ARGS[1] && Object.keys(one).every((key) => HANDLER_KEYS.includes(key));
}

/**
 * The address of telemetry turned to the relay: the same path, on the relay's port of `127.0.0.1`.
 * Hive's own address is on `127.0.0.1`, and any other is refused.
 * @param {string} endpoint
 * @param {number} port
 * @returns {string}
 */
export function relayed(endpoint, port) {
  const at = new URL(endpoint);
  if (at.protocol !== "http:" || at.hostname !== "127.0.0.1") throw new Error("the settings of setup send telemetry to an address that is not Hive's on 127.0.0.1");
  return `http://127.0.0.1:${port}${at.pathname}${at.search}`;
}

/**
 * The settings that setup wrote, with every hook command and the status line command wrapped in
 * the recorder, the endpoint of telemetry turned to the relay, and Hive's helper of the headers of
 * telemetry wrapped in the recorder as well, which records nothing of it and only keeps the key
 * from it. Nothing else of the file changes, and a settings file that holds a hook that setup does
 * not write is refused, since the canary records what Hive installs and nothing of its own.
 *
 * A hook runs in the form with no shell, so the recorder takes the program and the words of
 * Hive's hook as its own words. The status line runs in the shell of the harness, so its command
 * becomes the recorder's, quoted for that shell ([`shellWord`]), followed by Hive's command as setup
 * wrote it, which the shell reads into words as it would have.
 * @param {any} settings
 * @param {{ node: string, recorder: string, recording: string, calls: string, relay: number }} wrap
 * @returns {any}
 */
export function wrapped(settings, wrap) {
  if (!isObject(settings)) throw new Error("the settings of setup hold no object");
  const out = structuredClone(settings);
  const hooks = path.join(wrap.recording, "hooks.jsonl");
  const status = path.join(wrap.recording, "status-line.jsonl");
  const calls = wrap.calls;
  if (!isObject(out.hooks) || Object.keys(out.hooks).length === 0) throw new Error("the settings of setup hold no hooks");
  for (const [point, groups] of Object.entries(out.hooks)) {
    if (!Array.isArray(groups) || groups.length === 0) throw new Error(`hooks.${point} of the settings of setup is no list of groups`);
    groups.forEach((group, g) => {
      if (!isObject(group) || Object.keys(group).some((key) => key !== "hooks") || !Array.isArray(group.hooks) || group.hooks.length === 0) throw new Error(`hooks.${point}[${g}] is a group that setup does not write`);
      group.hooks = group.hooks.map((/** @type {any} */ handler, /** @type {number} */ h) => {
        if (!isHivesHook(handler)) throw new Error(`hooks.${point}[${g}].hooks[${h}] is a hook that setup does not write`);
        return { ...handler, command: wrap.node, args: [wrap.recorder, "hook", point, hooks, calls, "--", handler.command, ...handler.args] };
      });
    });
  }
  const line = out.statusLine;
  if (!isObject(line) || line.type !== "command" || typeof line.command !== "string" || !line.command.includes(STATUS_WORDS)) throw new Error("the settings of setup hold no status line of Hive");
  line.command = `${shellWord(wrap.node)} ${shellWord(wrap.recorder)} status-line ${shellWord(status)} ${shellWord(calls)} -- ${line.command}`;
  const endpoint = out.env?.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT;
  if (typeof endpoint === "string") out.env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT = relayed(endpoint, wrap.relay);
  if (out.otelHeadersHelper !== undefined) {
    if (typeof out.otelHeadersHelper !== "string" || !out.otelHeadersHelper.includes(HELPER_WORDS)) throw new Error("the settings of setup hold a helper of the headers of telemetry that is not Hive's");
    out.otelHeadersHelper = `${shellWord(wrap.node)} ${shellWord(wrap.recorder)} pass ${shellWord(calls)} -- ${out.otelHeadersHelper}`;
  }
  return out;
}

/**
 * What Hive's command printed as the answer of a hook: the JSON that it printed, or null where it
 * printed nothing, and whether it printed JSON or nothing. A text that is no JSON is no answer that
 * the harness reads, so it is a failure of Hive's hook, and is not kept.
 * @param {string} answer
 * @returns {{ value: unknown, parsed: boolean }}
 */
export function answerOf(answer) {
  const said = answer.trim();
  if (said === "") return { value: null, parsed: true };
  try {
    return { value: JSON.parse(said), parsed: true };
  } catch {
    return { value: null, parsed: false };
  }
}

/**
 * The line of `hooks.jsonl` for one call of a hook: the point, the input as the harness gave it,
 * and the answer that Hive's command printed, or null where it printed nothing or no JSON
 * ([`answerOf`]). An input that is no JSON throws, and no line is written.
 * @param {string} point
 * @param {string} input
 * @param {string} answer
 * @returns {string}
 */
export function hookLine(point, input, answer) {
  return `${JSON.stringify({ point, input: JSON.parse(input), answer: answerOf(answer).value })}\n`;
}

/** The word of a line of `calls.jsonl` for the status line, which is no point of a hook. */
export const STATUS_LINE = "status line";

/**
 * The word of a line of `calls.jsonl` for Hive's helper of the headers of telemetry, which the
 * recorder runs in its mode `pass` and names there only where it let the helper go ([`looseLine`]).
 */
export const HEADERS_HELPER = "headers helper";

/**
 * The line of `calls.jsonl` for one call of Hive's command: where it was called, the point of a
 * hook or [`STATUS_LINE`], the code it ended with, null where it did not start or was ended, and
 * for a hook whether its answer was JSON or nothing. It holds no value of the harness or of Hive.
 * @param {string} at
 * @param {number | null} code
 * @param {boolean} parsed
 * @returns {string}
 */
export function callLine(at, code, parsed) {
  return `${JSON.stringify({ at, code, parsed })}\n`;
}

/**
 * The line of `calls.jsonl` for a call of Hive's command that the recorder let go, since it did not
 * end even when ended by force, after the harness ended the recorder ([`recorder`]): a failed call,
 * named loose. It is written for a hook, the status line and the helper of the headers
 * ([`HEADERS_HELPER`]) alike, so that the night names every command of Hive's that may still run.
 * @param {string} at
 * @returns {string}
 */
export function looseLine(at) {
  return `${JSON.stringify({ at, code: null, parsed: false, loose: true })}\n`;
}

/**
 * How Hive's commands under the recorder ended, from the text of `calls.jsonl`: how many ran, and
 * those that failed, by where, code and answer, with how many of each. A command fails where it
 * ends with another code than 0, or where a hook's answer was no JSON, and a command that the
 * recorder let go ([`looseLine`]) is named loose among them. A line that does not read counts as no
 * call.
 * @param {string} text
 * @returns {{ ran: number, failed: { at: string, code: number | null, parsed: boolean, count: number, loose?: true }[] }}
 */
export function callsOf(text) {
  /** @type {Map<string, { at: string, code: number | null, parsed: boolean, count: number, loose?: true }>} */
  const failed = new Map();
  let ran = 0;
  for (const line of text.split("\n")) {
    let one;
    try {
      one = JSON.parse(line);
    } catch {
      continue;
    }
    if (typeof one?.at !== "string" || !(one.code === null || Number.isInteger(one.code)) || typeof one.parsed !== "boolean") continue;
    ran += 1;
    const loose = one.loose === true;
    if (one.code === 0 && one.parsed && !loose) continue;
    const id = JSON.stringify([one.at, one.code, one.parsed, loose]);
    const was = failed.get(id) ?? { at: one.at, code: one.code, parsed: one.parsed, count: 0, ...(loose ? { loose: /** @type {const} */ (true) } : {}) };
    was.count += 1;
    failed.set(id, was);
  }
  return { ran, failed: [...failed.values()] };
}

/**
 * The line of `status-line.jsonl` for one call of the status line: the input of the harness on
 * one line.
 * @param {string} input
 * @returns {string}
 */
export function statusLine(input) {
  return `${JSON.stringify(JSON.parse(input))}\n`;
}

/**
 * All of a stream, as bytes.
 * @param {NodeJS.ReadableStream} stream
 * @returns {Promise<Buffer>}
 */
function readAll(stream) {
  return new Promise((done) => {
    /** @type {Buffer[]} */
    const chunks = [];
    stream.on("data", (chunk) => chunks.push(Buffer.from(chunk)));
    stream.on("end", () => done(Buffer.concat(chunks)));
    stream.on("error", () => done(Buffer.concat(chunks)));
  });
}

/**
 * The environment of Hive's command under the recorder: the harness's, without the key, which
 * reaches the harness alone.
 * @param {Record<string, string | undefined>} env
 * @returns {Record<string, string>}
 */
export function commandEnvironment(env) {
  /** @type {Record<string, string>} */
  const kept = {};
  for (const [name, value] of Object.entries(env)) if (value !== undefined && name.toUpperCase() !== HARNESS_KEY) kept[name] = value;
  return kept;
}

/**
 * Appends a line to a file, and says nothing where it cannot: a recorder never fails the harness.
 * @param {string} file
 * @param {() => string} line
 */
const append = (file, line) => {
  try {
    fs.appendFileSync(file, line());
  } catch {
    // The line is lost, and the harness gets what Hive's command gave all the same.
  }
};

/** The signals that end the recorder, each with the code that a shell gives a process that it ended. */
export const ENDING = { SIGTERM: 143, SIGINT: 130, SIGHUP: 129 };

/**
 * How long a recorder that the harness ended waits for Hive's command to end: once it asked it to,
 * by SIGTERM, and then once it ended it by force, by SIGKILL.
 */
export const COMMAND_END = { asked: 2_000, forced: 2_000 };

/** The pause between two looks at whether Hive's command has ended. */
const LOOK = 50;

/**
 * Ends Hive's command under a recorder that the harness ended: asks it to end, by SIGTERM, and waits
 * for its end within `end.asked`; past that ends it by force (`force`, [`byForce`] where a test gives
 * none), and waits for its end within `end.forced`. Says whether it was seen to end.
 * @param {import("node:child_process").ChildProcess} child
 * @param {{ clock: import("./session.mjs").Clock, end: typeof COMMAND_END, force: (child: import("node:child_process").ChildProcess) => void }} how
 * @returns {Promise<boolean>}
 */
async function endedCommand(child, how) {
  const gone = () => child.exitCode !== null || child.signalCode !== null;
  const within = async (/** @type {number} */ ms) => {
    const until = how.clock.now() + ms;
    while (!gone() && how.clock.now() < until) await how.clock.after(LOOK);
    return gone();
  };
  child.kill("SIGTERM");
  if (await within(how.end.asked)) return true;
  how.force(child);
  return within(how.end.forced);
}

/**
 * The recorder, as a program: `record.mjs hook <point> <file> <calls> -- <command>`,
 * `record.mjs status-line <file> <calls> -- <command>`, and `record.mjs pass <calls> -- <command>`,
 * which records nothing of the helper of the headers but a note of a helper let go. It runs the
 * command without a shell, with the input that the harness gave and the harness's environment
 * without the key, prints what the command printed and ends as it ended. The line of the status line is written before the command starts, and the line of a hook,
 * which holds Hive's answer, after it ends; then a line of `<calls>` says how the command ended
 * ([`callLine`]). A recorder that cannot write its line still passes the command on: it never fails
 * the harness. A command that does not start ends the recorder with 1 and prints nothing, as a
 * failed hook does. A recorder that the harness ends, as it cuts a slow status line, ends Hive's
 * command first, so that none is left running: on Windows the system does that, as it ends the
 * processes that a process started when it is ended, and elsewhere the recorder does it on the
 * signal ([`ENDING`]), as the step ends a command that outlives its bound: SIGTERM, then SIGKILL
 * past a bound ([`COMMAND_END`]). It writes no line of a hook and no note of how that call ended,
 * and ends with the code of the signal only once the command is seen to end; one that does not end even when ended by force is
 * let go ([`letGo`]), and the recorder names it loose in `<calls>` ([`looseLine`]) before it ends.
 * @param {string[]} argv
 * @param {{ input: NodeJS.ReadableStream, output: NodeJS.WritableStream, env: Record<string, string | undefined>,
 *   ends?: NodeJS.EventEmitter, clock: import("./session.mjs").Clock, end?: typeof COMMAND_END,
 *   force?: (child: import("node:child_process").ChildProcess) => void }} io `ends` is what a signal
 *   that ends the recorder comes from, the process when the recorder runs as a program; `clock` is
 *   the real one that the line which starts the program gives, or a test's, which gives the bounds
 *   and a stand-in for the end by force as well
 * @returns {Promise<number>}
 */
export async function recorder(argv, io) {
  const cut = argv.indexOf("--");
  const [how, ...words] = cut < 0 ? argv : argv.slice(0, cut);
  const command = cut < 0 ? [] : argv.slice(cut + 1);
  const shaped = (how === "hook" && words.length === 3) || (how === "status-line" && words.length === 2) || (how === "pass" && words.length === 1);
  // The helper of the headers takes no input, and the harness may leave its input open.
  const input = how === "pass" ? Buffer.alloc(0) : await readAll(io.input);
  if (!shaped || command.length === 0) {
    process.stderr.write("usage: record.mjs hook <point> <file> <calls> -- <command> | record.mjs status-line <file> <calls> -- <command> | record.mjs pass <calls> -- <command>\n");
    return 1;
  }
  // The cost that the harness reported reaches the guard though Hive's command is slow, hangs, or
  // is ended by the harness before it prints.
  if (how === "status-line") append(words[0], () => statusLine(input.toString("utf8")));
  // Where the call of Hive's command is noted, and the file of the notes, for a command let go.
  const [at, notes] = how === "hook" ? [words[0], words[2]] : how === "status-line" ? [STATUS_LINE, words[1]] : [HEADERS_HELPER, words[0]];
  /**
   * The code of the signal that ended the recorder, where one came before Hive's command ended.
   * @type {number | null}
   */
  let endedBy = null;
  /** @type {[string, () => void][]} */
  const listening = [];
  const ran = await new Promise((/** @type {(ran: { code: number | null, out: Buffer }) => void} */ done) => {
    let settled = false;
    const settle = (/** @type {{ code: number | null, out: Buffer }} */ ended) => {
      if (settled) return;
      settled = true;
      done(ended);
    };
    /** @type {Buffer[]} */
    const out = [];
    const child = spawn(command[0], command.slice(1), { stdio: ["pipe", "pipe", "inherit"], env: commandEnvironment(io.env), windowsHide: true });
    for (const [signal, code] of Object.entries(ENDING)) {
      const listener = () => {
        if (endedBy !== null || settled) return;
        endedBy = code;
        void endedCommand(child, { clock: io.clock, end: io.end ?? COMMAND_END, force: io.force ?? byForce }).then((seen) => {
          if (!seen) {
            letGo(child);
            append(notes, () => looseLine(at));
          }
          settle({ code: null, out: Buffer.alloc(0) });
        });
      };
      io.ends?.on(signal, listener);
      listening.push([signal, listener]);
    }
    child.on("error", () => {
      if (endedBy === null) settle({ code: null, out: Buffer.alloc(0) });
    });
    child.stdout.on("data", (chunk) => out.push(chunk));
    child.on("close", (code) => {
      if (endedBy === null) settle({ code, out: Buffer.concat(out) });
    });
    child.stdin.on("error", () => {});
    child.stdin.end(input);
  });
  // Once Hive's command has ended, or is let go, a signal ends the recorder as it ends any process.
  for (const [signal, listener] of listening) io.ends?.off(signal, listener);
  // A call that the harness cut gets no line of a hook and no note of how it ended, but the note of
  // a command let go.
  if (endedBy !== null) return endedBy;
  const answer = ran.out.toString("utf8");
  if (how === "hook") {
    append(words[1], () => hookLine(words[0], input.toString("utf8"), answer));
    append(words[2], () => callLine(words[0], ran.code, answerOf(answer).parsed));
  } else if (how === "status-line") {
    append(words[1], () => callLine(STATUS_LINE, ran.code, true));
  }
  io.output.write(ran.out);
  return ran.code ?? 1;
}

/**
 * The relay of telemetry: it listens on a port of `127.0.0.1`, adds the body of each OTLP export
 * request to `file` as one line, and passes the request on to `forward`, Hive's address on
 * `127.0.0.1`, with its method, its path and its headers, returning the answer that it got. A
 * body that is no JSON is passed on and not recorded. It ends with `close`.
 * @param {{ file: string, forward: string }} at
 * @returns {Promise<{ port: number, close: () => Promise<void> }>}
 */
export async function telemetryRelay(at) {
  const target = new URL(at.forward);
  if (target.protocol !== "http:" || target.hostname !== "127.0.0.1") throw new Error("the relay of telemetry passes requests on to Hive on 127.0.0.1 alone");
  const server = http.createServer((request, answer) => {
    /** @type {Buffer[]} */
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const body = Buffer.concat(chunks);
      try {
        fs.appendFileSync(at.file, `${JSON.stringify(JSON.parse(body.toString("utf8")))}\n`);
      } catch {
        // No JSON, or no line written: the request goes on to Hive all the same.
      }
      const onward = http.request({ host: target.hostname, port: target.port, path: request.url, method: request.method, headers: { ...request.headers, host: target.host } }, (reply) => {
        answer.writeHead(reply.statusCode ?? 502, reply.headers);
        reply.pipe(answer);
      });
      onward.on("error", () => {
        if (!answer.headersSent) answer.writeHead(502);
        answer.end();
      });
      onward.end(body);
    });
  });
  await new Promise((done, fail) => {
    server.once("error", fail);
    server.listen(0, "127.0.0.1", () => done(undefined));
  });
  const address = server.address();
  const port = typeof address === "object" && address !== null ? address.port : 0;
  const close = () =>
    new Promise((/** @type {(value: void) => void} */ done) => {
      server.close(() => done());
      server.closeAllConnections();
    });
  return { port, close };
}

/**
 * The transcript of the session in the profile, by the session's id: the one file
 * `projects/<any>/<session>.jsonl` under the profile. None, or more than one, is an error that
 * names the count.
 * @param {string[]} files paths under the profile
 * @param {string} session
 * @returns {string}
 */
export function transcriptOf(files, session) {
  const ends = `${session}.jsonl`;
  const found = files.filter((file) => /^projects[\\/][^\\/]+[\\/]/.test(file) && file.split(/[\\/]/).length === 3 && file.endsWith(ends));
  if (found.length !== 1) throw new Error(`the profile holds ${found.length} transcripts of the session, where it holds one`);
  return found[0];
}

/**
 * The id of the session that a recording of hooks names at its start: `session_id` of the input
 * of its first `SessionStart`, or null where there is none.
 * @param {string} hooks the text of `hooks.jsonl`
 * @returns {string | null}
 */
export function sessionOf(hooks) {
  for (const line of hooks.split("\n")) {
    try {
      const one = JSON.parse(line);
      if (one?.point === "SessionStart" && typeof one.input?.session_id === "string" && /^[A-Za-z0-9-]+$/.test(one.input.session_id)) return one.input.session_id;
    } catch {
      // A line that does not read is no start.
    }
  }
  return null;
}

/**
 * Whether a file of a recording holds the key of the API account: as it is, in hex, or in base64
 * at any alignment. The session step, the one that holds the key, searches the recording before
 * it ends, and a recording that holds the key is removed and the night is `broken`, so that no
 * later step reads it.
 * @param {string} text
 * @param {string} key
 * @returns {boolean}
 */
export function holdsKey(text, key) {
  return holdsValue(text, key);
}

/**
 * Searches every file under a folder for the key ([`holdsKey`]), and removes the whole folder
 * where any holds it. Says which files held it, by their paths from the folder, and whether the
 * folder was removed. A folder that is not there holds nothing. An entry that is neither a file
 * nor a folder, as a link, or a file that cannot be read whole, throws, and so does a removal that
 * fails: the search did not end, and the caller moves nothing on.
 * @param {string} folder
 * @param {string} key
 * @returns {{ removed: boolean, holding: string[] }}
 */
export function clearedOfKey(folder, key) {
  if (!fs.existsSync(folder)) return { removed: false, holding: [] };
  /** @type {string[]} */
  const holding = [];
  const walk = (/** @type {string} */ at, /** @type {string} */ from) => {
    for (const entry of fs.readdirSync(at, { withFileTypes: true })) {
      const relative = from === "" ? entry.name : `${from}/${entry.name}`;
      if (entry.isDirectory()) walk(path.join(at, entry.name), relative);
      else if (!entry.isFile()) throw new Error(`the recording holds ${relative}, which is no file and no folder, and is not searched`);
      else if (holdsKey(fs.readFileSync(path.join(at, entry.name)).toString("latin1"), key)) holding.push(relative);
    }
  };
  walk(folder, "");
  if (holding.length > 0) fs.rmSync(folder, { recursive: true, force: true });
  return { removed: holding.length > 0, holding: holding.sort() };
}

// The program of the recorder, which the harness starts, takes the real clock, and this line is the
// one of the module that does (`main.test.mjs`): the recorder itself takes its time as a value.
if (isMain(import.meta.url)) process.exitCode = await recorder(process.argv.slice(2), { input: process.stdin, output: process.stdout, env: process.env, ends: process, clock: (await import("./clock.mjs")).CLOCK });
