// The thread that watches the thread of the flows (`./watch.ts`, which decides). Where that one took no
// turn for the whole bound, this one ends the process:
//
// - A script that goes on for ever is stopped by the debugger of Node, which gives where it is, and the
//   process ends with 1 from there, by the way on which it ends its browsers and its mock.
// - A thread that waits in a call of the system hears no debugger. The processes that it started are then
//   said, with their state, and ended, and then the process itself, by a signal.

import { execFileSync } from "node:child_process";
import { writeSync } from "node:fs";
import { type Debugger, Session } from "node:inspector";
import { parentPort, workerData } from "node:worker_threads";

import { LOOKS, type News, Watch, type Watched } from "./watch.ts";

/** How long the program that lists or ends processes may take, in milliseconds. */
const PROGRAM_MS = 10_000;

const { turns, ms, hears } = workerData as Watched;
const say = (what: string): void => void writeSync(2, `${what}\n`);

const watch = new Watch(ms, hears, {
  in(after, act) {
    const timer = setTimeout(act, after);
    return () => clearTimeout(timer);
  },
  say: (what) => say(`\n${what}`),
  stops,
  kills,
});
/** Looks as often as a bound of `ms` milliseconds asks. */
function looks(ms: number): NodeJS.Timeout {
  const each = setInterval(() => {
    if (watch.looks(Atomics.load(turns, 0))) clearInterval(each);
  }, ms / LOOKS);
  return each;
}
let looking = looks(ms);
parentPort!.on("message", (news: News) => {
  watch.told(news);
  if (!("still" in news)) return;
  clearInterval(looking);
  looking = looks(news.still);
});

function stops(): void {
  const session = new Session();
  session.connectToMainThread();
  // A frame names its script by a number alone.
  const scripts = new Map<string, string>();
  session.on("Debugger.scriptParsed", ({ params }: { params: Debugger.ScriptParsedEventDataType }) => void scripts.set(params.scriptId, params.url));
  session.on("Debugger.paused", ({ params }: { params: Debugger.PausedEventDataType }) => {
    try {
      for (const { functionName, location } of params.callFrames.slice(0, 10)) say(`    at ${functionName || "<anonymous>"} (${scripts.get(location.scriptId)}:${location.lineNumber + 1}:${(location.columnNumber ?? 0) + 1})`);
      session.post("Debugger.evaluateOnCallFrame", { callFrameId: params.callFrames[0]!.callFrameId, expression: "process.exit(1)" });
    } catch (error) {
      watch.fails(error);
    }
  });
  session.post("Debugger.enable");
  session.post("Debugger.pause");
}

function kills(): void {
  try {
    if (process.platform === "win32") {
      execFileSync("taskkill", ["/pid", String(process.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true, timeout: PROGRAM_MS });
      return;
    }
    const all = execFileSync("ps", ["-A", "-o", "pid=,ppid=,stat=,args="], { encoding: "utf8", timeout: PROGRAM_MS });
    for (const [, pid, parent, does] of all.matchAll(/^\s*(\d+)\s+(\d+)\s+(.*)$/gm)) {
      if (Number(parent) !== process.pid || / ps -A /.test(does!)) continue;
      say(`It had started the process ${pid}: ${does!.slice(0, 150)}`);
      // A browser leads a group of its own, and the mock does not.
      for (const target of [-Number(pid), Number(pid)]) {
        try {
          process.kill(target, "SIGKILL");
        } catch {
          // There is none.
        }
      }
    }
  } finally {
    // Whatever became of the program: an error here would end this thread alone.
    process.kill(process.pid, "SIGKILL");
  }
}
