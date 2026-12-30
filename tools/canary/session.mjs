// One session of the harness, driven through a pseudo-terminal, and the guard that ends it at its
// cap (block B24, steps 1, 2 and 5).
//
// The session is interactive, since the harness draws its status line only so. It runs under the
// pseudo-terminal program of the test kit (`hive-pty`), which starts the harness without a shell,
// passes what the canary writes to it as keys, copies the screen to its standard output, and ends the
// harness with its whole tree of processes when the canary closes its input or asks it to.
//
// Rules, each held by a test of `session.test.mjs`:
//
// - The flags of the harness are those of [`flags`], and no other: the model, the settings of the
//   bench alone, no server of MCP, and the permission mode that asks the person (`default`,
//   which the screen calls manual, as the recordings of the adapter ran it). No flag widens what
//   the session may do ([`widening`]).
// - The session is a script of [`prompts`] on the files of the bench. A question of the harness
//   is answered only where [`SCREENS`] knows it, in the steps that it names, by its words in the
//   part of the screen that the harness draws for the question ([`Screen`]), and at most once in a
//   step. The questions of the start are answered before the first prompt alone, and the question
//   of a permission only in the step `command`, only for the one command `node --version` that
//   the step asks for, and only against the call of the hooks that waits for it: the newest
//   `PreToolUse` that the recording holds since the step's last answer, where no `PostToolUse` of
//   its id follows it, whose command is that command whole ([`answerOf`]). Where no such call is
//   recorded yet, the canary waits for it within the bound of the step, and answers nothing. Every
//   other command that the harness asks to run is a still screen, which ends the session as a
//   finding of the canary, named by the word of [`STILL`].
// - A question is read on the screen that a terminal makes of what the harness writes
//   ([`import("./screen.mjs").screenOfSize`]), since the harness writes only the letters that differ
//   from the screen before. An answer of a list is chosen by its words: the canary moves the pointer
//   of the list to it, and presses Enter only once the screen shows the pointer there ([`nextKey`]). A
//   release that numbers its answers no more, or puts another first, is answered all the same. A screen
//   that Enter alone answers gets it only where the canary knows each of its rows, so that it never says
//   yes to what it does not know: with a row that a release changed or added it is a still screen.
// - A session that does not go on says what its screen showed ([`Seen`]): the kind of the screen, the
//   name of a known one, and of its words only those that the program of the harness itself holds, as
//   the registry gives it to everyone. A name, a path or a part of the key is no word of the program,
//   and no such text of a screen is written to a log, a file of the run or a ticket.
// - Every wait has a bound ([`BOUNDS`]), and the session as a whole has one. An ending names the
//   point of the hooks that the session waited for, so that a hook that never came is told from a
//   question.
// - The guard ends the session at its cap: it reads the cost that the status line reports and the
//   cost that Hive files for the bench's workspace, and ends the session when either reaches the
//   cap ([`guard`]). A reading lags behind what is spent, so the cap of each session leaves a
//   margin below the cap of the night ([`capOfEach`]).
//
// The module reads no clock of its own: `run` takes the clock that `main.mjs` gives, and a test
// gives its own.

import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { screenOfSize } from "./screen.mjs";

/** The model of every session: the cheapest of the harness. */
export const MODEL = "haiku";

/** The size of the pseudo-terminal. */
export const SIZE = { columns: 120, rows: 40 };

/**
 * The flags of the harness, given the bench's settings file and empty MCP file. These and no
 * others: a flag of [`WIDENING`] is refused wherever it comes from.
 * @param {{ settings: string, mcp: string }} files
 * @returns {string[]}
 */
export function flags(files) {
  return ["--model", MODEL, "--setting-sources", "project", "--settings", files.settings, "--mcp-config", files.mcp, "--strict-mcp-config", "--permission-mode", "default"];
}

/** The flags that widen what a session may do, or take a check of the harness away. */
export const WIDENING = ["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions", "--allowedTools", "--allowed-tools", "--add-dir", "--bare", "--permission-prompt-tool", "--permission-prompts", "--plugin-dir", "--agents", "--append-system-prompt", "--append-system-prompt-file", "--system-prompt", "--system-prompt-file", "--ide", "--chrome", "--remote-control"];

/** The permission modes that widen what a session may do. */
export const WIDENING_MODES = ["acceptEdits", "auto", "bypassPermissions", "dontAsk"];

/**
 * Whether a command line widens what a session may do: a flag of [`WIDENING`], in either of its
 * spellings (`--flag value` and `--flag=value`), or a permission mode of [`WIDENING_MODES`].
 * @param {string[]} args
 * @returns {string[]} the flags that widen, empty where none does
 */
export function widening(args) {
  const found = [];
  for (let i = 0; i < args.length; i++) {
    const [flag, joined] = args[i].split(/=(.*)/s);
    if (WIDENING.includes(flag)) found.push(flag);
    if (flag === "--permission-mode" && WIDENING_MODES.includes(joined ?? args[i + 1] ?? "")) found.push(`${flag} ${joined ?? args[i + 1]}`);
  }
  return found;
}

/**
 * A step of the script of a session: what is written to the harness, what ends the step, which is
 * a point of the hooks that the recorder records, and the points that the step makes the harness
 * call on every night, which the night's shapes must hold.
 * @typedef {{ name: string, keys: string, until: string, points: string[] }} Prompt
 */

/** The command that the step `command` asks the harness to run, the one command that the canary allows. */
export const COMMAND = "node --version";

/**
 * The script of a session: a file that the session reads, a command that it asks to run and that
 * the canary allows once, a sub-agent that reads a file and runs no command, and the end. Each is
 * small, so that a session costs cents.
 * @param {{ file: string, second: string }} names paths from the project
 * @returns {Prompt[]}
 */
export function prompts(names) {
  const turn = ["UserPromptSubmit", "Stop"];
  return [
    { name: "read", keys: `Read ${names.file} and say its second line, and nothing else.\r`, until: "Stop", points: [...turn, "PreToolUse", "PostToolUse"] },
    { name: "command", keys: `Run the command \`${COMMAND}\` and say what it printed.\r`, until: "Stop", points: [...turn, "PreToolUse", "PostToolUse"] },
    { name: "sub-agent", keys: `Ask a sub-agent to read ${names.second} and count its words, running no command, and say the count.\r`, until: "Stop", points: [...turn, "SubagentStop"] },
    { name: "end", keys: "/exit\r", until: "SessionEnd", points: ["SessionEnd"] },
  ];
}

/** The point of the hooks that a session waits for before its first prompt. */
export const START = "SessionStart";

/**
 * The kinds of shape that a script makes the harness write on every night, as `<surface> <kind>`:
 * each point of the hooks that it calls, the start among them, and the status line, which the
 * harness draws after each turn. A point stands for its kinds with a tool as well, as
 * `hooks PreToolUse` for `hooks PreToolUse Read` (`shape.mjs`, `diff`).
 * @param {Prompt[]} script
 * @returns {string[]}
 */
export function expectedKinds(script) {
  const points = [START, ...script.flatMap((prompt) => prompt.points)];
  return [...new Set(points)].map((point) => `hooks ${point}`).concat("status-line status-line");
}


/**
 * A screen of the harness that the canary knows: the words that name it on the screen, all of
 * which it shows, and the steps of the script in which it is answered, `start` being the wait before
 * the first prompt. Where it is a list, `choose` holds the answers at any of which the canary leaves it,
 * and `beside` the others that may stand in the row below one of them. Where Enter alone answers it,
 * `whole` holds every row of it ([`nextKey`]). One with `command` is the question of whether that one
 * command may run.
 *
 * Its words are matched only in the part of the screen that the harness draws for the question,
 * and never in a command or in the model's text, as far as the screen tells them apart:
 *
 * - A screen without a command is a question of the start, and names the step `start` alone.
 *   Before the first prompt nothing of a command or of the model is on the screen, so all that
 *   the step drew is the harness's own, and its words are matched in all of it. In a later step
 *   the screen holds the model's text and the commands that it ran, and nothing tells a question
 *   without a command from them, so the canary knows no such question there.
 * - A screen with a command is drawn as a header, the command, the model's description of it, the
 *   question and its answers. Its first words are the header, matched only as a line of their
 *   own, the last such line; the first line below the header that shows something is the command,
 *   its white space aside, and must be `command`; and its other words are matched only below
 *   that line. The screen does not tell the description, which lies between the command and the
 *   question, from the harness's question, nor a question that the model's text draws above the
 *   last header from the harness's own: there the words may be matched in the model's text. What
 *   holds the rule there is the call of the hooks that waits for the question: the newest
 *   `PreToolUse` that the recording holds since the step's last answer, where no `PostToolUse` of
 *   its id follows it, is a call of `Bash` with that command whole ([`waitingCall`],
 *   [`answerOf`]). The screen alone cannot tell a command of several lines from one line and the
 *   description below it; the call of the hook can. The harness gives its hooks the call before
 *   it asks, though the line of a hook that does not hold the harness may reach the recording
 *   after the question shows: the canary then waits for it within the bound of the step, and
 *   answers nothing. A call that ran without a question, as an allow rule or the harness's own
 *   list of commands that only read lets one, has its `PostToolUse`, so no later question is
 *   answered against it. The recording cannot tell such a call from the call of a question only
 *   where the line of its `PostToolUse` has not reached it yet when the next question of the same
 *   turn shows, before the line of that question's own call.
 * @typedef {{ name: string, holds: string[], choose?: string[], beside?: string[], whole?: string[], steps: string[], command?: string }} Screen
 */

/**
 * The screens that a fresh profile shows before the first prompt, and the question of the
 * permission to run a command, with the answer that the canary needs: the text style
 * kept as it is, whichever of the known ones that is, the key of the API account taken, the folder of the
 * bench trusted, the notes on
 * security read, the setup of the terminal left for later, each in the step `start` alone, and in
 * the step `command` alone, the command `node --version` allowed once. The words are those of
 * Claude Code 2.1.354 and 2.1.358. Both showed the first four on Linux, one after the other, and were
 * answered. The setup of the terminal is offered in some terminals alone, and the two asked for no
 * permission for this command: the words of these two are read in the program of the harness. A screen
 * whose words differ is a still screen that ends a session as [`STILL`], which is the canary's finding and harms nothing.
 * @type {Screen[]}
 */
export const SCREENS = [
  { name: "text style", holds: ["Choose the text style"], choose: ["Auto (match terminal)", "Dark mode", "Light mode", "Dark mode (colorblind-friendly)", "Light mode (colorblind-friendly)", "Dark mode (ANSI colors only)", "Light mode (ANSI colors only)"], steps: ["start"] },
  { name: "key of the API account", holds: ["Detected a custom API key", "Do you want to use this API key"], choose: ["Yes"], beside: ["No (recommended)"], steps: ["start"] },
  { name: "trust", holds: ["trust", "this folder"], choose: ["Yes, I trust this folder"], beside: ["No, exit"], steps: ["start"] },
  {
    name: "security notes",
    holds: ["Security notes"],
    whole: [
      "Security notes:",
      "1. Claude can make mistakes.",
      "You're responsible for Claude's actions and should always",
      "review them, especially when running code.",
      "2. Due to prompt injection risks, only use it with code you trust",
      "Learn more: https://code.claude.com/docs/en/security",
      "Press Enter to continue",
    ],
    steps: ["start"],
  },
  { name: "terminal setup", holds: ["terminal setup", "recommended settings"], choose: ["No, maybe later with /terminal-setup"], steps: ["start"] },
  { name: "permission", holds: ["Bash command", "Do you want to proceed?"], choose: ["Yes"], steps: ["command"], command: COMMAND },
];

/**
 * The word under which a still screen is reported: one that shows something and does not change
 * while a step waits for its point, which is a question that the canary does not know, or a point
 * of the hooks that never came.
 */
export const STILL = "a still screen: a question that the canary does not know, or a point of the hooks that never came";

/** The sequences of a terminal: those of control, those of the operating system, and any other escape. */
const SEQUENCES = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[^[\]]|[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/g;

/**
 * The sequences that move the cursor to another line, or clear the screen: a move to a place, up
 * or down, to a row, a clear of the screen, and the return to a saved place. What a terminal draws
 * after one starts a line of its own, whatever stood before it on the line where the cursor was.
 */
const NEW_LINE = /\x1b\[[0-9;]*[HfABEFdJ]|\x1b[8DEM]/g;

/**
 * The text of a screen with the sequences of the terminal taken out, a move of the cursor to the
 * right standing for the spaces that it passes over, a move to another line or a clear of the
 * screen ([`NEW_LINE`]) for a line end, and every line end as `\n`.
 * @param {string} text
 * @returns {string}
 */
const plainOf = (text) =>
  text
    .replace(/\x1b\[(\d*)C/g, (_, n) => " ".repeat(Math.min(Number(n || "1"), 1_000)))
    .replace(NEW_LINE, "\n")
    .replace(SEQUENCES, "")
    .replace(/\r\n?/g, "\n");

/**
 * Whether a screen shows anything once the sequences of the terminal are taken out: a screen that
 * shows nothing is no question, known or not.
 * @param {string} text
 * @returns {boolean}
 */
export const shows = (text) => plainOf(text).trim() !== "";

/** A text without white space and in lower case, as screens are compared. */
const squeezed = (/** @type {string} */ text) => text.replace(/\s+/g, "").toLowerCase();

/**
 * The part of a screen that the harness draws for the question of a command ([`Screen`]): the
 * command, which is the first line that shows something below the last line that is the header
 * alone, with its white space as one space; and the text below that line, where the question
 * stands. The lines of a box that a terminal draws around a question are no part of what it shows.
 * Null where no line is the header alone, or none below it shows anything.
 * @param {string} plain the text of the screen, as [`plainOf`] gives it
 * @param {Screen} screen
 * @returns {{ command: string, below: string } | null}
 */
const questionOf = (plain, screen) => {
  const lines = plain.split("\n").map((line) => line.replace(/[\u2500-\u257f]/g, " ").trim());
  const header = squeezed(screen.holds[0]);
  let at = -1;
  lines.forEach((line, index) => {
    if (squeezed(line) === header) at = index;
  });
  const shown = at < 0 ? -1 : lines.findIndex((line, index) => index > at && line !== "");
  if (shown < 0) return null;
  return { command: lines[shown].replace(/\s+/g, " "), below: lines.slice(shown + 1).join("\n") };
};

/**
 * The screen that a text of the pseudo-terminal shows in a step of the script, with the sequences
 * of the terminal taken out: the first of `screens` that names the step, whose words the part of
 * the screen that the harness draws for the question all holds, and whose command, where it names
 * one, is the one that the screen shows and that the call that waits for the question asked to run
 * ([`Screen`]); or null. Words are compared without white space and in any case, since a terminal
 * may move its cursor where a space stood.
 * @param {string} text
 * @param {Screen[]} screens
 * @param {string | null} step the name of the step, `start` before the first prompt
 * @param {string | null} [asked] the command of the call of `Bash` that waits for the question, as
 *   the hooks recorded it ([`waitingCall`]), null where the call is of another tool or there is none
 * @returns {Screen | null}
 */
export function screenOf(text, screens, step, asked = null) {
  if (!shows(text)) return null;
  const plain = plainOf(text);
  const fits = (/** @type {Screen} */ screen) => {
    if (step === null || !screen.steps.includes(step)) return false;
    if (screen.command === undefined) return screen.holds.every((one) => squeezed(plain).includes(squeezed(one)));
    const question = questionOf(plain, screen);
    if (question === null || asked !== screen.command || question.command !== screen.command) return false;
    return screen.holds.slice(1).every((one) => squeezed(question.below).includes(squeezed(one)));
  };
  return screens.find(fits) ?? null;
}

/**
 * A call of the hooks as the recording holds it: the point, the id of the call of a tool that it
 * names, and at `PreToolUse` its tool and, for `Bash`, its command.
 * @typedef {{ point: string, id: string | null, tool: string | null, command: string | null }} Call
 */

/**
 * What a step has answered so far: the names of the screens that it answered, the count of the calls of
 * the hooks that the recording held at its last answer, or at its start, and the row to which its last
 * arrow moves the pointer, where no answer followed it ([`nextKey`]).
 * @typedef {{ screens: string[], calls: number, asked?: string | null }} Answered
 */

/**
 * The call of a tool that waits for a question: of the calls that the recording holds since the
 * step's last answer, the newest `PreToolUse`, where it names its id and no `PostToolUse` of that
 * id follows it; or null. A call that ran, without a question or after one, has its
 * `PostToolUse`, and a call of a question that the canary answered before lies before its answer.
 * @param {Call[]} since the calls that the recording holds since the step's last answer, in their order
 * @returns {Call | null}
 */
export function waitingCall(since) {
  const at = since.findLastIndex((call) => call.point === "PreToolUse");
  const call = since[at];
  if (call === undefined || call.id === null) return null;
  return since.slice(at + 1).some((after) => after.point.startsWith("PostToolUse") && after.id === call.id) ? null : call;
}

/**
 * What a step does with a screen now: `screen`, the one that it answers, or null; of the screens
 * that the step has not answered yet, since a step answers each at most once, the one that
 * [`screenOf`] knows, given the command of the call that waits for the question
 * ([`waitingCall`]). So a question of permission is answered only against a call that the harness
 * made after the canary's last answer and whose end the recording does not hold, and never against
 * the call of a question answered before, nor against a call that ran without a question. `waiting` is true
 * where no screen is answered only because the call of a question of a command that the screen
 * shows is not recorded yet: the step then waits for it within its bound, and the screen is no
 * still screen while it waits.
 * @param {string} text
 * @param {Screen[]} screens
 * @param {string} step
 * @param {Call[]} calls the calls that the recording holds, in their order
 * @param {Answered} answered
 * @returns {{ screen: Screen | null, waiting: boolean }}
 */
export function answerOf(text, screens, step, calls, answered) {
  const open = screens.filter((screen) => !answered.screens.includes(screen.name));
  const call = waitingCall(calls.slice(answered.calls));
  const screen = screenOf(text, open, step, call?.command ?? null);
  if (screen !== null) return { screen, waiting: false };
  const waiting = call === null && open.some((one) => one.command !== undefined && screenOf(text, [one], step, one.command) !== null);
  return { screen: null, waiting };
}

/** The keys that a session presses to answer a screen. */
export const KEYS = { enter: "\r", up: "\x1b[A", down: "\x1b[B" };

/**
 * An answer of a list as a line of the screen: the pointer where it stands there, its number and the tick of
 * the answer that holds now where it has them, which are no words of it, and its words.
 * @param {string} marks the marks that are taken for the pointer
 */
const answerWith = (marks) => new RegExp(`^[\\s\\u2500-\\u257f]*([${marks}])?\\s*(?:(?:\\d+[.)]|[\\u2713\\u2714\\u221a])\\s+){0,2}(\\S.*?)(?:\\s+[\\u2713\\u2714\\u221a])?[\\s\\u2500-\\u257f]*$`);

/** An answer with the pointer of the harness. */
const ANSWER = answerWith("\u276f>");

/** An answer with a mark that points in other programs: the canary chooses none by one, and names such a list as one. */
const OTHER_ANSWER = answerWith("\u203a\u00bb\u25b8\u25b6\u25ba\u2192\u279c\u27a4");

/**
 * The answers of a list that a screen shows, by their rows, and which the pointer stands at: the last
 * row that starts with the pointer. Null where no row does.
 * @param {string} plain
 * @param {RegExp} [answer]
 * @returns {{ rows: string[], at: number } | null}
 */
const listOf = (plain, answer = ANSWER) => {
  const lines = plain.split("\n").map((line) => answer.exec(line));
  const at = lines.findLastIndex((line) => line?.[1] !== undefined);
  return at < 0 ? null : { rows: lines.map((line) => line?.[2] ?? ""), at };
};

/** What the harness shows above a question of the start: its welcome with its release, and the picture below it, which holds no letter. */
const WELCOME = /^(?:Welcome to Claude Code v[\d.]+|[\s.*\u2580-\u259f]+)$/;

/**
 * The key that a known screen needs next, or null where the canary presses nothing.
 *
 * A screen of which [`SCREENS`] holds every row gets Enter where it shows those rows in their order, nothing
 * between them or below them, and nothing but the welcome of the harness above them ([`WELCOME`]). So a row
 * that a release changes or adds, a choice in whatever form among them, is a screen that the canary does not know.
 *
 * A list gets Enter where its pointer stands at an answer that the canary chooses, and otherwise the arrow
 * that moves the pointer towards the nearest of them. `to` is the row to which that arrow moves it, by its
 * words: given back as `asked`, no key follows until the pointer stands there. So no arrow is on its way when
 * the next key goes out, whatever else moves on the screen. An answer that goes on in the row below is
 * another one: it is whole only where that row is empty, or is an answer by itself, which the table names or
 * which has a number as this one has. The list of the question of a command is read below its command
 * alone ([`Screen`]).
 * @param {string} text the screen
 * @param {Screen} screen
 * @param {string | null} [asked] the row to which the last arrow moves the pointer, null where the last key was none
 * @returns {{ key: "enter" | "up" | "down", to: string | null } | null}
 */
export function nextKey(text, screen, asked = null) {
  const plain = plainOf(text);
  if (screen.whole !== undefined) {
    const rows = plain.split("\n").map((row) => row.trim()).filter((row) => row !== "");
    const from = rows.indexOf(screen.whole[0]);
    return from >= 0 && rows.slice(from).join("\n") === screen.whole.join("\n") && rows.slice(0, from).every((row) => WELCOME.test(row)) ? { key: "enter", to: null } : null;
  }
  const below = screen.command === undefined ? plain : (questionOf(plain, screen)?.below ?? "");
  const list = listOf(below);
  if (list === null || (asked !== null && list.rows[list.at] !== asked)) return null;
  const { rows, at } = list;
  const wanted = (screen.choose ?? []).map(squeezed);
  const named = ["", ...wanted, ...(screen.beside ?? []).map(squeezed)];
  const lines = below.split("\n");
  const numbered = (/** @type {number} */ index) => /^[\s\u2500-\u257f\u276f>]*\d+[.)]\s/.test(lines[index]);
  const alone = (/** @type {number} */ index) => index + 1 === rows.length || named.includes(squeezed(rows[index + 1])) || (numbered(index) && numbered(index + 1));
  // The one nearest to the pointer, since the words of an answer may stand in a line above the list.
  const found = rows.map((_, index) => index).filter((index) => wanted.includes(squeezed(rows[index])) && alone(index)).sort((a, b) => Math.abs(a - at) - Math.abs(b - at))[0];
  if (found === undefined) return null;
  if (found === at) return { key: "enter", to: null };
  const way = found < at ? -1 : 1;
  let to = at + way;
  while (rows[to] === "") to += way;
  return { key: way < 0 ? "up" : "down", to: rows[to] };
}

/**
 * What the screen of a session showed when the session did not go on, as a log, a file of the run and
 * a ticket may name it: its kind, the name of the screen of [`SCREENS`] that it is, null where the
 * canary does not know it, and its words, the newest rows last, of which only those stand that the
 * program of the harness itself holds, with `...` for every other.
 * @typedef {{ kind: "list" | "field" | "key" | "text", name: string | null, words: string[] }} Seen
 */

/** What each kind of [`Seen`] is. */
export const KINDS = { list: "a list of answers with a pointer at one", field: "the field in which a prompt is typed", key: "a text that waits for a key", text: "a text that asks for no key" };

/** The most rows of a screen that a session names, from its last. */
const NAMED_MOST = 16;

/** The fewest words in a row that name a text of the program: fewer may be a name by chance. */
const RUN = 3;

/** The words of which a shorter answer of a list may be made, in lower case and without the marks at their ends: words that name nobody and nothing. */
const PLAIN = new Set("accept allow always back cancel close confirm continue decline deny exit go keep later never no not now off ok on once open quit recommended reject retry skip start stop try yes".split(" "));

/**
 * The words of a row that the program of the harness holds, with `...` for the others: the whole
 * row, or each run of [`RUN`] words or more. A shorter row stands only as an answer of a list, and only
 * where the program holds it whole and it is made of the words of [`PLAIN`]: the program would hold a name
 * of two words by chance. A word with a digit in it, or with a mark between its letters, is none of them.
 * @param {string} row
 * @param {boolean} answer
 * @param {(words: string) => boolean} own
 * @returns {string} empty where nothing of it is the program's
 */
const ownWords = (row, answer, own) => {
  const words = row.split(/\s+/).filter((word) => word !== "");
  const plain = (/** @type {string} */ word) => PLAIN.has(word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "").toLowerCase());
  if (words.length < RUN && !(answer && words.every(plain))) return "";
  if (own(words.join(" "))) return words.join(" ");
  if (words.length < RUN) return "";
  /** @type {string[]} */
  const said = [];
  for (let from = 0; from < words.length; ) {
    let until = from + RUN;
    if (until > words.length || !own(words.slice(from, until).join(" "))) {
      if (said.at(-1) !== "...") said.push("...");
      from += 1;
      continue;
    }
    while (until < words.length && own(words.slice(from, until + 1).join(" "))) until += 1;
    said.push(words.slice(from, until).join(" "));
    from = until;
  }
  return said.length === 1 && said[0] === "..." ? "" : said.join(" ");
};

/**
 * What a screen shows, as it may be named ([`Seen`]), or null where it shows nothing.
 * @param {string} text
 * @param {Screen[]} screens
 * @param {string} step
 * @param {(words: string) => boolean} own whether the program of the harness holds a text
 * @returns {Seen | null}
 */
export function seenOf(text, screens, step, own) {
  if (!shows(text)) return null;
  const plain = plainOf(text);
  const list = listOf(plain) ?? listOf(plain, OTHER_ANSWER);
  const rows = plain.split("\n").map((line, index) => ({ row: (ANSWER.exec(line)?.[2] ?? "").trim(), index })).filter(({ row }) => row !== "").slice(-NAMED_MOST);
  const words = rows.map(({ row, index }) => ownWords(row, list !== null && Math.abs(index - list.at) < NAMED_MOST / 2, own)).filter((row) => row !== "");
  // The pointer of a list has another answer above or below it, and that of the field of the prompt
  // stands alone between two rules, or at the end, with a prompt behind it or nothing. The last pointer
  // decides, since the prompts that were sent stay above the field with a pointer of their own.
  const beside = (/** @type {string[]} */ rows) => /\p{L}/u.test(rows.find((row) => row.trim() !== "") ?? "");
  const pointers = plain.split("\n").filter((line) => /^[\s\u2500-\u257f]*[\u276f>](?:\s|$)/u.test(line));
  const empty = /^[\s\u2500-\u257f]*[\u276f>]\s*[\u2500-\u257f]?$/u.test(pointers.at(-1) ?? "");
  const listed = !empty && list !== null && (beside(list.rows.slice(list.at + 1)) || beside(list.rows.slice(0, list.at).reverse()));
  const kind = listed ? "list" : list !== null || empty ? "field" : /\b(?:enter|esc|any key)\b/i.test(plain) ? "key" : "text";
  return { kind, name: screens.find((screen) => screen.command === undefined && screenOf(text, [screen], step) !== null)?.name ?? null, words };
}

/**
 * What a screen showed, as a sentence of a log goes on: its name or that the canary does not know it,
 * its kind, and its words.
 * @param {Seen} seen
 * @returns {string}
 */
export const screenWords = (seen) =>
  `${KINDS[seen.kind]}${seen.name !== null ? `, the known screen "${seen.name}"` : seen.kind === "field" ? "" : ", which the canary does not know"}${seen.words.length > 0 ? `: ${seen.words.join(" / ")}` : ", and none of its words is one of the program's"}`;

/** The bounds of the waits of a session, in milliseconds. */
export const BOUNDS = { firstScreen: 60_000, step: 180_000, stillScreen: 20_000, session: 900_000, ending: 10_000 };

/** How often a session looks at its recording, its screen and its bounds, in milliseconds. */
export const TICK = 250;

/** How often the guard reads the cost, in milliseconds. */
export const GUARD_EVERY = 1_000;

/** The pause between the words of a prompt and the key that sends it, in milliseconds. */
export const SEND_PAUSE = 500;

/**
 * What the guard reads: the cost of the session so far, in micro-dollars, by the status line and
 * by Hive.
 * @typedef {{ statusLine: number | null, hive: number | null }} Reading
 */

/**
 * The guard's verdict on a reading: go on, or end the session, naming which figure reached the
 * cap. The cap is reached where either figure reaches it, and a figure that is missing counts as
 * nothing.
 * @param {Reading} reading
 * @param {number} cap micro-dollars
 * @returns {{ end: false } | { end: true, by: "status line" | "Hive" }}
 */
export function guard(reading, cap) {
  if (reading.statusLine !== null && reading.statusLine >= cap) return { end: true, by: "status line" };
  if (reading.hive !== null && reading.hive >= cap) return { end: true, by: "Hive" };
  return { end: false };
}

/**
 * The cost that the status line reported last, in micro-dollars: `cost.total_cost_usd` of the
 * last whole line of `status-line.jsonl`, or null where there is none.
 * @param {string} text
 * @returns {number | null}
 */
export function statusLineCost(text) {
  const lines = text.split("\n").slice(0, -1);
  for (let i = lines.length - 1; i >= 0; i--) {
    try {
      const usd = JSON.parse(lines[i])?.cost?.total_cost_usd;
      if (typeof usd === "number" && Number.isFinite(usd) && usd >= 0) return Math.round(usd * 1_000_000);
    } catch {
      // A line that does not read says nothing of the cost.
    }
  }
  return null;
}

/** The cap of a night, in micro-dollars: one US dollar. */
export const NIGHT_CAP = 1_000_000;

/** The cap of one session, in micro-dollars, whatever the night holds. */
export const SESSION_CAP = 300_000;

/**
 * What one session may spend beyond its cap before the guard ends it, in micro-dollars: a request
 * is counted once its answer is in, the guard reads once a second, the end takes up to
 * `BOUNDS.ending`, and the requests in flight are billed. A turn of the model haiku that reaches the
 * cap in its middle spends about four hundredths of a dollar more; the margin holds more than that.
 */
export const MARGIN = 50_000;

/**
 * The cap of each session of a night: what the night holds once each session has its
 * [`MARGIN`], over the sessions, and never more than [`SESSION_CAP`], in micro-dollars. So the
 * sessions of a night spend at most the night's cap, each with its margin.
 * @param {number} night micro-dollars
 * @param {number} sessions
 * @returns {number}
 */
export function capOfEach(night, sessions) {
  if (!Number.isInteger(sessions) || sessions < 1) throw new Error("a night holds one session at least");
  const each = Math.floor((night - sessions * MARGIN) / sessions);
  if (each <= 0) throw new Error(`a night of ${night} micro-dollars holds no margin of ${MARGIN} for each of ${sessions} sessions`);
  return Math.min(SESSION_CAP, each);
}

/**
 * How a session ended: by its script, at its cap, at a bound, at a still screen ([`STILL`]), by
 * the end of the harness before its script ended, by a recording or a file of what Hive printed
 * that held the key, which the step of the session removed or kept out of `out/`
 * ([`import("./record.mjs").clearedOfKey`], `searchedSaid` and `keptOut` of `main.mjs`), and then
 * fails, or not at all, on a re-run of a night, which starts no session
 * (`main.mjs`). `step` names the step that did not end, `start`
 * before the first prompt; `awaited` the point of the hooks that the session waited for when it
 * ended, null where it waited for none; and `code` is the code with which the pseudo-terminal
 * ended of itself, or null where it did not start, or no session ran. A pseudo-terminal that the
 * session ended by force, or that a signal ended which the canary did not send, gives no ending:
 * the session throws ([`run`]). `screen` says what the screen showed where a session ended at a
 * bound, at a still screen or with the harness, and showed anything: it is taken before the end, and named
 * once the harness has ended, since the search of the program takes seconds in which nothing else runs.
 * @typedef {{ ended: "script" | "cap" | "bound" | "still" | "harness" | "key" | "re-run", step: string | null,
 *   awaited: string | null, code: number | null, screen?: Seen }} Ending
 */

/**
 * The clock of a session: the time in milliseconds, and a wait. `main.mjs` gives the real one.
 * @typedef {{ now: () => number, after: (ms: number) => Promise<void> }} Clock
 */

/**
 * A command line: a program and its first words.
 * @typedef {{ program: string, args: string[] }} Command
 */

/**
 * Ends a process by force, where a test gives no stand-in for a process that does not end even so.
 * @param {import("node:child_process").ChildProcess} child
 */
export const byForce = (child) => void child.kill("SIGKILL");

/**
 * Lets a process go that did not end even when it was ended by force: the step holds none of its
 * streams and no longer waits for it, so that the step ends, and fails, while the process may still
 * run and write.
 * @param {import("node:child_process").ChildProcess} child
 */
export function letGo(child) {
  for (const stream of [child.stdin, child.stdout, child.stderr]) stream?.destroy();
  child.unref();
}

/**
 * The exit codes of `hive-pty` that say that the program it started, or what that started, may
 * still run (`crates/hive-testkit/src/pty/mod.rs`), each with what it means: `LATE`, where its end
 * did not come within its bound, and `PANICKED`. Off Windows, `hive-pty` at `LATE` tells its guard
 * that it is done, and the guard ends without ending the group, so that what is left runs on; on
 * Windows its own job object ends what is left as it exits. A session that ends with either code is
 * held, on every system, as one whose pseudo-terminal was ended by force ([`run`]). A harness that
 * itself ends with one of these codes, which `hive-pty` passes on, is held the same way, on the side
 * of caution. 2, a command line that `hive-pty` does not take, comes before the program runs. 127
 * comes before it too, where the terminal did not open or the program did not start, and after its
 * start, where the tree could not be watched or the terminal gave no screen or no keys: there
 * `hive-pty` has ended the tree first, and does not say what that end gave. The canary takes 127 as
 * the harness's own end.
 */
export const UNSEEN_ENDS = { 3: "its end did not come within its bound (LATE)", 101: "it panicked (PANICKED)" };

/**
 * The calls of the hooks that a recording holds so far, a whole line each ([`Call`]): the point,
 * the id of the call of a tool that it names, and at `PreToolUse`, at which the harness gives its
 * hooks a call before it asks whether the call may run, its tool and, for `Bash`, its command.
 * @param {string} file
 * @returns {Call[]}
 */
function callsIn(file) {
  let text;
  try {
    text = fs.readFileSync(file, "utf8");
  } catch {
    return [];
  }
  return text
    .split("\n")
    .slice(0, -1)
    .map((line) => {
      try {
        const { point, input } = JSON.parse(line);
        const id = typeof input?.tool_use_id === "string" ? input.tool_use_id : null;
        const tool = point === "PreToolUse" && typeof input?.tool_name === "string" ? input.tool_name : null;
        const command = tool === "Bash" && typeof input?.tool_input?.command === "string" ? input.tool_input.command : null;
        return { point: String(point), id, tool, command };
      } catch {
        return { point: "", id: null, tool: null, command: null };
      }
    });
}

/**
 * Runs the session: starts the pseudo-terminal `pty` with the harness, answers the known screens,
 * writes the prompts each after the point that ends the one before, reads the guard every second,
 * and ends the tree of processes at the cap, at a bound, or at a still screen.
 *
 * Before the first prompt it waits for `SessionStart`, which the harness runs once its first
 * questions are answered. Each step ends at the point in its `until`, read from `hooks.jsonl` of
 * the recording and never from the screen. A screen is answered only where [`answerOf`] answers
 * it in the step that shows it: once at most in a step, and a question of permission against the
 * call that waits for it alone, which the step waits for within its bound where the recording
 * does not hold it yet. A screen that shows something and stays still for `stillScreen` while a
 * step waits, and waits for no such call, is a still screen ([`STILL`]): a question that the
 * canary does not know, or a point of the hooks that never came, and the ending names that point;
 * a screen that shows nothing waits for the bound of its step, so that a harness slow to start is
 * no question. A screen that was answered and stays as it is, is a still screen too: it did not take
 * the answer. After a key none goes out before the screen shows something else, and after an arrow none
 * before the pointer stands at the row that the arrow asked for ([`nextKey`]). The screen is kept in
 * memory alone, and of its text only the words that the program of the harness holds are returned
 * ([`Seen`]): a screen may show a part of the key.
 *
 * To end, it closes the input of the pseudo-terminal, which ends the harness and every process that
 * it started, and waits for its end within `ending`; past that it ends the pseudo-terminal itself by
 * force (`force`, [`byForce`] where a test gives none), and waits for its end within `ending` again.
 * A pseudo-terminal that ends only so is not seen to end the harness and its hooks under it, which
 * may still write the recording, and one that does not end even so is let go ([`letGo`]). Either way
 * `run` adds the recording to `loose`, so that the step searches none of it, and throws, so that it
 * reads nothing else that they write. A pseudo-terminal that a signal ended which the canary did not
 * send, as the out-of-memory killer sends one, or that ended with a code of `hive-pty` which says
 * that what it started may still run ([`UNSEEN_ENDS`]), is held the same way, whenever it ends so.
 * On Windows an end by a signal from outside gives a code and no signal, and the tree ends with the
 * pseudo-terminal all the same: that of `hive-pty` by its own job object, and that of the stand-in
 * of the tests by the job in which Node starts the harness under it.
 * A widening flag is refused before anything starts ([`widening`]).
 * @param {{ pty: Command, harness: string, args: string[], cwd: string, env: Record<string, string>,
 *   recording: string, cap: number, read: () => Promise<Reading>, prompts: Prompt[], clock: Clock,
 *   bounds?: Partial<typeof BOUNDS>, screens?: Screen[], own?: (words: string) => boolean, force?: (child: import("node:child_process").ChildProcess) => void,
 *   loose?: Set<string> }} plan
 * @returns {Promise<Ending>}
 */
export async function run(plan) {
  const refused = widening(plan.args);
  if (refused.length > 0) throw new Error(`a session starts the harness with no flag that widens what it may do, and these do: ${refused.join(", ")}`);
  if (plan.prompts.length === 0) throw new Error("a session runs a script of one step at least");
  const { clock } = plan;
  const bounds = { ...BOUNDS, ...plan.bounds };
  const screens = plan.screens ?? SCREENS;
  const hooks = path.join(plan.recording, "hooks.jsonl");
  const child = spawn(plan.pty.program, [...plan.pty.args, "--columns", String(SIZE.columns), "--rows", String(SIZE.rows), "--cwd", plan.cwd, "--", plan.harness, ...plan.args], { cwd: plan.cwd, env: plan.env, stdio: ["pipe", "pipe", "ignore"], windowsHide: true });
  const started = clock.now();
  const screen = screenOfSize(SIZE);
  let heard = started;
  /** @type {number | null | undefined} */
  let exited;
  /**
   * The signal that ended the pseudo-terminal, where one did.
   * @type {string | null}
   */
  let signalled = null;
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    screen.write(chunk);
    heard = clock.now();
  });
  child.on("exit", (code, signal) => {
    exited = code;
    signalled = signal;
  });
  child.on("error", () => (exited = exited === undefined ? null : exited));
  child.stdin.on("error", () => {});
  const write = (/** @type {string} */ keys) => {
    if (child.stdin.writable) child.stdin.write(keys);
  };

  /**
   * What a screen shows, for an ending. It searches the program of the harness and blocks this process
   * while it does, so it is asked only once the harness has ended, when no request can be made any more.
   * The guard reads no cost from the decision to end on: what the harness spends until it has ended is
   * a part of [`MARGIN`].
   */
  const seen = (/** @type {string | null} */ shown, /** @type {string} */ name) => {
    const named = shown === null ? null : seenOf(shown, screens, name, plan.own ?? (() => false));
    return named === null ? {} : { screen: named };
  };

  /** Waits within `ending` for the pseudo-terminal to end. */
  const ends = async () => {
    const until = clock.now() + bounds.ending;
    while (exited === undefined && clock.now() < until) await clock.after(TICK);
  };

  /**
   * Throws where the pseudo-terminal ended so that the harness and its hooks under it are not seen
   * to end, and the recording is loose: by a signal that the canary did not send, which ended no
   * tree of its own, or with a code that says that what it started may still run ([`UNSEEN_ENDS`]).
   */
  const notSeenToEnd = () => {
    const unseen = signalled === null && typeof exited === "number" ? UNSEEN_ENDS[/** @type {keyof typeof UNSEEN_ENDS} */ (exited)] : undefined;
    if (signalled === null && unseen === undefined) return;
    plan.loose?.add(plan.recording);
    if (signalled !== null) throw new Error(`the pseudo-terminal of the harness was ended by ${signalled}, which the canary did not send, so the harness and its hooks under it are not seen to end`);
    throw new Error(`the pseudo-terminal of the harness ended with ${exited}, the code of hive-pty where ${unseen}, so the harness and its hooks under it are not seen to end`);
  };

  /**
   * Ends the tree and says how the session ended. A script that ran to its end lets the harness
   * end by itself first, within `ending`. A pseudo-terminal that ends only when it is ended by
   * force, or not even so, or by a signal that the canary did not send, or with a code that says
   * that what it started may still run, leaves the recording loose, and the session throws; one
   * that does not end even when ended by force is let go.
   * @param {Ending["ended"]} ended
   * @param {string} step
   * @param {string | null} awaited
   * @param {string | null} [shown] the screen as it stood before the end, where the ending names it
   * @returns {Promise<Ending>}
   */
  const end = async (ended, step, awaited, shown = null) => {
    if (ended === "script") await ends();
    child.stdin.end();
    await ends();
    if (exited !== undefined) {
      notSeenToEnd();
      return { ended, step, awaited, code: exited, ...seen(shown, step) };
    }
    (plan.force ?? byForce)(child);
    await ends();
    // The end by force ends the pseudo-terminal alone: the harness and its hooks under it are not
    // seen to end, and may still write the recording.
    plan.loose?.add(plan.recording);
    if (exited !== undefined) throw new Error(`the pseudo-terminal of the harness did not end within ${bounds.ending / 1000} s of the end of its input, and was ended by force, so the harness and its hooks under it are not seen to end`);
    letGo(child);
    throw new Error(`the pseudo-terminal of the harness did not end within ${bounds.ending / 1000} s of being ended by force, and is let go`);
  };

  let step = -1;
  let waiting = START;
  let mark = 0;
  let since = started;
  let guarded = -Infinity;
  /** @type {Answered} */
  let answered = { screens: [], calls: 0 };
  // The screen as it stood when the session last wrote.
  let before = screen.text();
  for (;;) {
    const name = step < 0 ? "start" : plan.prompts[step].name;
    // The end of the harness is read after the recording, since a harness that ran its script to
    // the end may end before the next look.
    const gone = exited !== undefined;
    const calls = callsIn(hooks);
    const points = calls.map((call) => call.point);
    if (points.slice(mark).includes(waiting)) {
      if (step === plan.prompts.length - 1) return end("script", name, null);
      step += 1;
      const prompt = plan.prompts[step];
      [waiting, mark, since, before] = [prompt.until, points.length, clock.now(), screen.text()];
      answered = { screens: [], calls: points.length };
      const sent = prompt.keys.endsWith("\r");
      write(sent ? prompt.keys.slice(0, -1) : prompt.keys);
      if (sent) {
        await clock.after(SEND_PAUSE);
        write("\r");
      }
      heard = clock.now();
      continue;
    }
    if (gone) {
      notSeenToEnd();
      return { ended: "harness", step: name, awaited: waiting, code: exited ?? null, ...seen(screen.text(), name) };
    }
    const now = clock.now();
    const shown = screen.text();
    const known = answerOf(shown, screens, name, calls, answered);
    const next = known.screen && shown !== before ? nextKey(shown, known.screen, answered.asked) : null;
    if (known.screen && next !== null) {
      write(KEYS[next.key]);
      answered = next.key === "enter" ? { screens: [...answered.screens, known.screen.name], calls: calls.length } : { ...answered, asked: next.to };
      [before, heard] = [shown, now];
    } else if (known.waiting) {
      // The call of the question is not recorded yet: the step waits for it, within its bound.
      heard = now;
    } else if (now - heard >= bounds.stillScreen && shows(shown)) {
      return end("still", name, waiting, shown);
    }
    if (now - started >= bounds.session || now - since >= (step < 0 ? bounds.firstScreen : bounds.step)) return end("bound", name, waiting, shown);
    if (now - guarded >= GUARD_EVERY) {
      guarded = now;
      /** @type {Reading} */
      let reading;
      try {
        reading = await plan.read();
      } catch {
        reading = { statusLine: null, hive: null };
      }
      if (guard(reading, plan.cap).end) return end("cap", name, waiting);
    }
    await clock.after(TICK);
  }
}
