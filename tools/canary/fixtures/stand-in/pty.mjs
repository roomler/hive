// A stand-in of the pseudo-terminal program of the test kit, `hive-pty`, for the tests of the
// canary, with its usage:
//
//   node pty.mjs [--columns N] [--rows N] [--cwd DIR] -- <program> [args]
//
// It starts the program with pipes in place of a terminal, in the folder `--cwd`, passes its own
// standard input on as keys, and copies what the program writes, on either stream, to its own
// standard output, as a terminal shows both. At the end of its input it ends the program and every
// process that the program started: their group of processes off Windows, and on Windows the program, by the
// handle that it holds, and with it the job in which Node starts processes, as `hive-pty` ends them through a job
// object. It ends with the program's code, or 1 where the program was ended.
//
// On Windows it first asks the program to hold, over the channel of Node, and ends it once the program says that
// it is held, or after `HOLD`. What a shell of the program started is in no job of Node's, and would run on. Git
// Bash makes a process suspended and wakes it a moment later: where bash is ended between the two, that process
// never runs and never ends, and it keeps the streams of the program open, for which the stand-in waits. The job
// object of `hive-pty` needs no hold: it ends every process in it, those that were never woken too.
//
// With STAND_IN_PTY_DEAF=1 in its environment it ignores the end of its input, so that a test sees
// the canary end a pseudo-terminal that does not end. Where STAND_IN_PTY_LEAVES names a code, it ends
// at the end of its input with that code at once. Off Windows it leaves the program and what it
// started running, as `hive-pty` there ends with 3 where its end did not come within its bound
// (`LATE`) and its guard ends without ending the group. On Windows the job in which Node starts the
// program ends them with the stand-in, as the job object of `hive-pty` ends them with it. Either way
// a test sees the canary hold such an end as one that it did not see end the harness.
import { spawn } from "node:child_process";

const argv = process.argv.slice(2);
const cut = argv.indexOf("--");
if (cut < 0 || cut === argv.length - 1) {
  process.stderr.write("usage: pty.mjs [--columns N] [--rows N] [--cwd DIR] -- <program> [args]\n");
  process.exit(2);
}
/** @type {Record<string, string>} */
const options = {};
for (let i = 0; i < cut; i += 2) options[argv[i]] = argv[i + 1];
const [program, ...args] = argv.slice(cut + 1);
const windows = process.platform === "win32";
/** The longest that the stand-in waits for the program to hold, in milliseconds. */
const HOLD = 5_000;
const child = spawn(program, args, {
  cwd: options["--cwd"],
  env: { ...process.env, COLUMNS: options["--columns"] ?? "80", LINES: options["--rows"] ?? "24" },
  stdio: windows ? ["pipe", "pipe", "pipe", "ipc"] : ["pipe", "pipe", "pipe"],
  detached: !windows,
  windowsHide: true,
});
child.stdout.pipe(process.stdout);
child.stderr.pipe(process.stdout);
child.stdin.on("error", () => {});
process.stdin.on("data", (keys) => child.stdin.write(keys));
let ended = false;
const endTree = () => {
  // Of a child that it did not see end the system keeps the id, so neither end hits another process.
  if (ended || child.exitCode !== null || child.signalCode !== null || child.pid === undefined) return;
  ended = true;
  clearTimeout(holding);
  if (windows) child.kill("SIGKILL");
  else {
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {
      // The group has ended already.
    }
  }
};
/** @type {NodeJS.Timeout | undefined} */
let holding;
const endOnceHeld = () => {
  if (!windows || !child.connected) return endTree();
  holding = setTimeout(endTree, HOLD);
  child.on("message", (said) => {
    if (said === "held") endTree();
  });
  child.send("hold", (error) => {
    if (error) endTree();
  });
};
process.stdin.on("end", () => {
  if (process.env.STAND_IN_PTY_LEAVES) process.exit(Number(process.env.STAND_IN_PTY_LEAVES));
  if (process.env.STAND_IN_PTY_DEAF !== "1") endOnceHeld();
});
child.on("error", () => process.exit(127));
child.on("exit", (code) => {
  clearTimeout(holding);
  process.exitCode = ended ? 1 : (code ?? 1);
  process.stdin.destroy();
});
