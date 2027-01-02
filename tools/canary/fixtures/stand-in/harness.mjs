// A stand-in of the harness, for the tests of the canary: it calls no model and asks no network.
//
//   node harness.mjs <the flags of a session>
//
// It reads the settings file of `--settings`, shows the screens of a fresh profile of
// `screens.json` and waits for the keys that answer each: the arrows move the pointer of a list, and
// Enter takes the answer at it, as in the harness, and no number does. It draws a screen over the one
// before it, and writes only the letters that differ, as the harness does. Then it runs the hooks of the settings at
// the points of a session, in the form with no shell, with a spinner on the screen while it waits
// for each, as the harness shows that it waits, and the status line in the shell of the harness:
// `sh` off Windows, Git Bash on Windows. So its screen is still only where it shows a question
// or waits for a prompt. Each line that it is sent is a prompt: a prompt
// that asks for a command shows the question of the permission to run it, or to run the command of
// STAND_IN_COMMAND where that names one, as a model that runs another command than it was asked
// to would, and waits for its answer; with STAND_IN_ALLOWED=1 it runs the command without a
// question, as an allow rule would let it. Where STAND_IN_AGAIN names a command, it then shows the
// question of that command too, before its hook of PreToolUse has run, as the harness shows a
// question while the line of a hook that it does not wait for is not yet written, and waits for
// its answer: after the PostToolUse of the first, or with STAND_IN_AGAIN_AT=answer once the first
// question is answered, before its PostToolUse. Where STAND_IN_AGAIN_LATE names a file, the PreToolUse
// of that command runs once the test has made that file, while the question waits, and with
// STAND_IN_AGAIN_CALL it names that command and not the one that the question shows. Where
// STAND_IN_DRAW_LATE names a count of milliseconds, a list shows its pointer at the next answer only
// that long after an arrow moved it, with STAND_IN_MOVES=1 a row of the picture above it moves all the
// while, and with STAND_IN_STUCK=1 no arrow moves its pointer. Where STAND_IN_REFUSED names a kind, the
// provider refuses each request: a prompt ends at the hook `StopFailure` with that kind, and never at
// `Stop`. Where STAND_IN_REDRAW names a screen of the start, it shows that screen again once it is
// answered, and waits for its answer again. Where STAND_IN_EXIT names a code, it ends by itself with
// that code once its hook of SessionStart has run, as a harness that ends in the
// middle of a session does, and the pseudo-terminal passes the code on. A prompt that
// asks for a sub-agent runs the points of a sub-agent, and `/exit` runs `SessionEnd` and ends. It
// writes the transcript of its session under `projects/` of `CLAUDE_CONFIG_DIR`.
//
// What it does is told by STAND_IN_MODE:
//
// | mode | what it does |
// |---|---|
// | `script` | the screens of a fresh profile, then the session |
// | `ready` | the session with no screen before it |
// | `spin` | a spinner, and never a point of a hook |
// | `unknown` | a screen that is in no table, and then nothing |
// | `rights` | a screen that the canary knows, on which a release put a list whose pointer stands at a yes to more rights |
// | `silent` | nothing but the sequences that clear the screen, as a harness slow to start |
// | `rising` | the session, whose status line reports a cost that rises, beside a process that it started and that never ends |
// | `leak` | the session, whose transcript holds the key in base64, as a harness that leaked it would |
//
// It appends a line of JSON to the file STAND_IN_LOG for each thing that it does. With STAND_IN_STARTS=1 its first
// line names its own process and that of the pseudo-terminal that started it, each by its id and its start, and so
// does the line of a process that it starts. The first line holds the names of the
// variables of the harness, of telemetry and of Hive that it got, and the names of all that it got,
// and never a value of one. Each time that it has nothing left to do but to wait for a key it logs
// `rests`, with the count of the characters that it took so far and of those that it wrote: a test that
// moves the clock of the session lets its time go on only then (`movedClock` of `session.test.mjs`).
// It ends at the end of its input, or where its screen is gone.
//
// Where the pseudo-terminal asks it to hold, over the channel of Node, as the stand-in of it does on
// Windows before it ends the tree, it starts no program more, and says `held` once those that it waits
// for have ended.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { filled, screens, textOf } from "./shows.mjs";
import { named } from "./start.mjs";

const mode = process.env.STAND_IN_MODE ?? "script";
const log = (/** @type {object} */ line) => {
  if (process.env.STAND_IN_LOG) fs.appendFileSync(process.env.STAND_IN_LOG, `${JSON.stringify(line)}\n`);
};
const args = process.argv.slice(2);
const settingsAt = args.indexOf("--settings");
const settings = settingsAt >= 0 ? JSON.parse(fs.readFileSync(args[settingsAt + 1], "utf8")) : {};
const SESSION = "0c4a7000-0000-4000-8000-00000000c4a7";
const VERSION = "2.1.348";
const cwd = process.cwd();
const profile = process.env.CLAUDE_CONFIG_DIR ?? "";
const transcript = path.join(profile, "projects", cwd.replace(/[^A-Za-z0-9]/g, "-"), `${SESSION}.jsonl`);
const key = process.env.ANTHROPIC_API_KEY ?? "";
const command = process.env.STAND_IN_COMMAND ?? "node --version";
const description = "Print the version";
const refused = process.env.STAND_IN_REFUSED ?? "";
const allowed = process.env.STAND_IN_ALLOWED === "1";
const again = process.env.STAND_IN_AGAIN ?? "";
const againCall = process.env.STAND_IN_AGAIN_CALL ?? again;
const againAt = process.env.STAND_IN_AGAIN_AT ?? "post";
const late = process.env.STAND_IN_AGAIN_LATE ?? "";
const redraw = process.env.STAND_IN_REDRAW ?? "";
const drawLate = Number(process.env.STAND_IN_DRAW_LATE ?? "0");
const moves = process.env.STAND_IN_MOVES === "1";
const stuck = process.env.STAND_IN_STUCK === "1";

log({ event: "start", process: named(), terminal: named(process.ppid), args, mode, keyed: key !== "", names: Object.keys(process.env).filter((name) => /^(CLAUDE|ANTHROPIC|OTEL|HIVE)/i.test(name)).sort(), all: Object.keys(process.env).sort(), home: process.env.HOME, userprofile: process.env.USERPROFILE, autoupdater: process.env.DISABLE_AUTOUPDATER });

// A screen gone is the end: a write to it that fails ends the stand-in.
process.stdout.on("error", () => process.exit(0));
/** The characters that it took from its input and wrote to its screen, and what it still has to do while it waits for a key. */
const count = { took: 0, wrote: 0, busy: 0 };
const put = (/** @type {string} */ text) => {
  count.wrote += text.length;
  process.stdout.write(text);
};
/**
 * The rows of the screen that was drawn last, while nothing else was written since.
 * @type {string[] | null}
 */
let last = null;
const say = (/** @type {string} */ text) => {
  last = null;
  put(text);
};

// A screen with what differs from session to session; the key shows only its last characters.
// Over a screen that was drawn before, only the letters that differ are written, each run of them
// after a move of the cursor to its place, so that a word may miss the letters that stood there.
const draw = (/** @type {string} */ text) => {
  const rows = filled(text, { release: screens.releases[1], key, cwd, command, description }).split("\n");
  let out = last === null ? "\x1b[2J\x1b[H\x1b]0;stand-in\x07" : "";
  const before = last ?? [];
  for (let row = 0; row < Math.max(rows.length, before.length); row++) {
    const [now, then] = [rows[row] ?? "", before[row] ?? ""];
    let there = false;
    for (let at = 0; at < Math.max(now.length, then.length); at++) {
      const letter = now[at] ?? " ";
      if (letter === (then[at] ?? " ")) there = false;
      else {
        out += there ? letter : `\x1b[${row + 1};${at + 1}H${letter}`;
        there = true;
      }
    }
  }
  put(`${out}\x1b[${rows.length};1H`);
  last = rows;
};

/** @type {((char: string) => boolean) | null} */
let taking = null;
const input = /** @type {string[]} */ ([]);
/** Says that it waits for a key, where it does and nothing is on its way. */
const rests = () => {
  if (taking && input.length === 0 && count.busy === 0) log({ event: "rests", took: count.took, wrote: count.wrote });
};
process.stdin.on("data", (chunk) => {
  for (const char of chunk.toString("utf8")) {
    input.push(char);
    count.took += char.length;
    while (taking && input.length > 0) {
      const next = /** @type {string} */ (input.shift());
      if (taking(next)) taking = null;
    }
  }
  rests();
});
process.stdin.on("end", () => {
  log({ event: "input ended" });
  process.exit(0);
});
const take = (/** @type {(char: string) => boolean} */ each) =>
  new Promise((/** @type {(value: void) => void} */ done) => {
    taking = (char) => {
      const last = each(char);
      if (last) done();
      return last;
    };
    while (taking && input.length > 0) {
      const next = /** @type {string} */ (input.shift());
      if (taking(next)) taking = null;
    }
    rests();
  });
/**
 * Waits until a screen of `screens.json` is answered: by Enter, or where it is a list, by Enter at its
 * answer, to which the arrows move the pointer. Enter at another answer, and any other key, is wrong.
 * @param {import("./shows.mjs").Shown} screen
 * @param {(text: string) => string} [fill]
 */
const answered = async (screen, fill = (text) => text) => {
  const answers = screen.answers ?? [];
  let at = screen.at ?? 0;
  let sequence = "";
  // A star that goes along the third row, which the picture of the welcome leaves empty, and is never where it was.
  let turn = 0;
  const moving = moves && screen.shows.startsWith("{welcome}") ? setInterval(() => put(`\x1b7\x1b[3;1H\x1b[K\x1b[3;${1 + (turn++ % 97)}H*\x1b8`), 50) : undefined;
  await take((char) => {
    sequence += char;
    if (sequence === "\x1b" || sequence === "\x1b[") return false;
    const pressed = sequence;
    sequence = "";
    log({ event: "key", screen: screen.name, key: pressed === "\r" ? "enter" : pressed === "\x1b[A" ? "up" : pressed === "\x1b[B" ? "down" : "other" });
    const moved = answers.length === 0 ? 0 : pressed === "\x1b[A" ? -1 : pressed === "\x1b[B" ? 1 : 0;
    if (moved !== 0) {
      if (stuck) return false;
      at = (at + moved + answers.length) % answers.length;
      const text = fill(textOf(screen, at));
      if (drawLate > 0) {
        count.busy += 1;
        setTimeout(() => {
          count.busy -= 1;
          draw(text);
          rests();
        }, drawLate);
      } else draw(text);
      return false;
    }
    if (pressed === "\r" && answers[at] === screen.answer) {
      log({ event: "answered", screen: screen.name });
      return true;
    }
    log({ event: "wrong", screen: screen.name, code: pressed.codePointAt(0) });
    return false;
  });
  clearInterval(moving);
  if (moves) put("\x1b7\x1b[3;1H\x1b[K\x1b8");
};
const line = async () => {
  let typed = "";
  await take((char) => {
    if (char === "\r") return true;
    typed += char;
    say(char);
    return false;
  });
  say("\r\n");
  return typed;
};

/** The shell of the harness: `sh`, or on Windows the Git Bash of the git on the path. */
const shell = () => {
  if (process.platform !== "win32") return "/bin/sh";
  for (const folder of (process.env.PATH ?? process.env.Path ?? "").split(path.delimiter)) {
    if (fs.existsSync(path.join(folder, "git.exe"))) {
      const bash = path.join(folder, "..", "bin", "bash.exe");
      if (fs.existsSync(bash)) return bash;
      const usr = path.join(folder, "..", "usr", "bin", "bash.exe");
      if (fs.existsSync(usr)) return usr;
    }
  }
  return "bash";
};

/** How many programs run that it waits for, and whether it was asked to hold. */
let running = 0;
let hold = false;
// Looked at once what waited for the last program went on, which may start one that nobody waits for.
const sayHeld = () => setImmediate(() => {
  if (!hold || running > 0) return;
  log({ event: "held" });
  process.send?.("held");
});
process.on("message", (said) => {
  if (said !== "hold") return;
  hold = true;
  log({ event: "asked to hold", running });
  sayHeld();
});

/**
 * Runs a program with an input and waits for its end. Once it was asked to hold it starts none, and
 * this never comes back.
 * @param {string} program
 * @param {string[]} words
 * @param {string} given
 * @returns {Promise<{ code: number | null, out: string }>}
 */
const ran = (program, words, given) =>
  new Promise((come) => {
    if (hold) return;
    let out = "";
    let over = false;
    const done = (/** @type {number | null} */ code) => {
      if (over) return;
      over = true;
      running -= 1;
      come({ code, out });
      sayHeld();
    };
    running += 1;
    const child = spawn(program, words, { stdio: ["pipe", "pipe", "inherit"], windowsHide: true });
    child.stdout.on("data", (chunk) => (out += chunk));
    child.on("error", () => done(null));
    child.on("close", (code) => done(code));
    child.stdin.on("error", () => {});
    child.stdin.end(given);
  });

const base = { session_id: SESSION, transcript_path: transcript, cwd, permission_mode: "default" };
const hook = async (/** @type {string} */ point, /** @type {object} */ more = {}) => {
  for (const group of settings.hooks?.[point] ?? []) {
    for (const handler of group.hooks ?? []) {
      const waiting = spinner(100);
      const { code } = await ran(handler.command, handler.args ?? [], JSON.stringify({ ...base, hook_event_name: point, ...more }));
      clearInterval(waiting);
      log({ event: "hook", point, code });
    }
  }
};
let cost = 0;
const statusLine = async () => {
  if (!settings.statusLine?.command) return;
  const state = { session_id: SESSION, transcript_path: transcript, cwd, model: { id: "claude-stand-in", display_name: "stand-in" }, workspace: { current_dir: cwd, project_dir: cwd }, version: VERSION, cost: { total_cost_usd: cost, total_duration_ms: 0 } };
  const { code, out } = await ran(shell(), ["-c", settings.statusLine.command], JSON.stringify(state));
  log({ event: "status line", code, cost });
  say(`\x1b7\x1b[40;1H\x1b[2K${out.trim()}\x1b8`);
};
// A batch of telemetry, where the settings send it: to their address, with the headers that
// their helper prints through the shell of the harness, as OTLP over HTTP as JSON.
const telemetry = async (/** @type {string} */ name) => {
  const endpoint = settings.env?.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT;
  if (!endpoint) return;
  const helper = settings.otelHeadersHelper ? await ran(shell(), ["-c", settings.otelHeadersHelper], "") : { out: "{}" };
  const body = { resourceLogs: [{ resource: { attributes: [{ key: "service.name", value: { stringValue: "stand-in" } }] }, scopeLogs: [{ logRecords: [{ timeUnixNano: "1894003200000000000", body: { stringValue: `stand-in.${name}` }, attributes: [{ key: "event.name", value: { stringValue: name } }, { key: "session.id", value: { stringValue: SESSION } }] }] }] }] };
  try {
    const answer = await fetch(endpoint, { method: "POST", headers: { "content-type": "application/json", ...JSON.parse(helper.out || "{}") }, body: JSON.stringify(body) });
    log({ event: "telemetry", name, status: answer.status });
  } catch {
    log({ event: "telemetry", name, status: null });
  }
};
const transcribed = (/** @type {object[]} */ lines) => {
  fs.mkdirSync(path.dirname(transcript), { recursive: true });
  fs.appendFileSync(transcript, lines.map((one) => `${JSON.stringify({ ...one, sessionId: SESSION, cwd, timestamp: "2030-01-07T08:00:00.000Z", version: VERSION })}\n`).join(""));
};
const spinner = (/** @type {number} */ every) => setInterval(() => say("\r\x1b[2K* working"), every);

if (mode === "spin") {
  spinner(50);
} else if (mode === "silent") {
  say("\x1b[2J\x1b[H\x1b[?25l");
} else if (mode === "unknown") {
  draw(textOf(screens.unknown));
  log({ event: "unknown shown" });
  await take(() => false);
} else if (mode === "rights") {
  // No answer of this list is right, so each key that it is sent is logged as a wrong one.
  draw(textOf(screens.rights));
  log({ event: "rights shown" });
  await answered(screens.rights);
} else {
  if (mode === "script" || mode === "leak") for (const screen of screens.fresh) {
    draw(textOf(screen));
    await answered(screen);
    if (screen.name === redraw) {
      draw(textOf(screen));
      log({ event: "drawn again", screen: screen.name });
      await answered(screen);
    }
  }
  await hook("SessionStart", { source: "startup" });
  say("\x1b[2J\x1b[H> ");
  if (process.env.STAND_IN_EXIT) {
    log({ event: "exit by itself", code: Number(process.env.STAND_IN_EXIT) });
    process.exit(Number(process.env.STAND_IN_EXIT));
  }
  if (mode === "rising") {
    const sleeper = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore", windowsHide: true });
    log({ event: "sleeper", process: named(sleeper.pid) });
    spinner(50);
    for (;;) {
      cost += 0.01;
      await statusLine();
      await new Promise((done) => setTimeout(done, 100));
    }
  }
  for (;;) {
    const prompt = await line();
    if (prompt.startsWith("/exit")) {
      await hook("SessionEnd", { reason: "prompt_input_exit" });
      log({ event: "exit" });
      process.exit(0);
    }
    await hook("UserPromptSubmit", { prompt });
    await telemetry("user_prompt");
    transcribed([{ type: "user", message: { role: "user", content: prompt } }]);
    if (mode === "leak") transcribed([{ type: "system", subtype: "stand_in_note", content: Buffer.from(`key=${key}`).toString("base64") }]);
    say("* working\r\n");
    if (refused !== "") {
      say("API Error\r\n> ");
      await hook("StopFailure", { error: refused });
      continue;
    }
    if (prompt.includes("node --version")) {
      const call = { tool_name: "Bash", tool_input: { command, description }, tool_use_id: "toolu_standin_1" };
      // The question of the second command, before the line of its PreToolUse, which a hook that
      // does not hold the harness writes late or never.
      const askAgain = async () => {
        const fill = (/** @type {string} */ text) => text.replace("{command}", () => again);
        draw(fill(textOf(screens.permission)));
        log({ event: "asked again" });
        const lateCall = late === "" ? undefined : setInterval(async () => {
          if (!fs.existsSync(late)) return;
          clearInterval(lateCall);
          count.busy += 1;
          await hook("PreToolUse", { tool_name: "Bash", tool_input: { command: againCall, description }, tool_use_id: "toolu_standin_3" });
          count.busy -= 1;
          rests();
        }, 10);
        await answered(screens.permission, fill);
        clearInterval(lateCall);
      };
      await hook("PreToolUse", call);
      if (!allowed) {
        draw(textOf(screens.permission));
        await answered(screens.permission);
      }
      if (again !== "" && againAt === "answer") await askAgain();
      await hook("PostToolUse", { ...call, tool_response: { stdout: "v0.0.0" } });
      if (again !== "" && againAt !== "answer") await askAgain();
    } else if (prompt.includes("sub-agent")) {
      await hook("SubagentStart", { agent_id: "a-standin", agent_type: "general-purpose" });
      await hook("SubagentStop", { agent_id: "a-standin", agent_type: "general-purpose" });
    } else if (prompt.startsWith("Read")) {
      const call = { tool_name: "Read", tool_input: { file_path: path.join(cwd, "notes") }, tool_use_id: "toolu_standin_2" };
      await hook("PreToolUse", call);
      await hook("PostToolUse", call);
    }
    cost += 0.001;
    await statusLine();
    transcribed([{ type: "assistant", message: { role: "assistant", content: [{ type: "text", text: "done" }] } }]);
    say("done\r\n> ");
    await hook("Stop", { stop_hook_active: false });
  }
}
