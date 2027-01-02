// Tests of how the canary knows the processes of a launched session. Run: node --test tools/canary/*.test.mjs
// The one process that a test starts sleeps, and is the test's own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ending, listing, naming, knownOf, running, runs, startInStat, starts, startsIn } from "./processes.mjs";
import { startOf } from "./fixtures/stand-in/start.mjs";

const KEEPER = '{"port":4711,"token":"a_private_word","proof":"another_private_word","keeper":17,"since":"2030-01-07T00:00:00.000Z"}';
const TREE = '{"harness":19,"start":134123456789012345,"keeper_start":134123456789012301,"boot":null}';

test("the record of a session names the harness and the keeper by id and start, whole and with no other word of it", () => {
  const found = knownOf(KEEPER, TREE);
  assert.deepEqual(found, [{ role: "harness", id: 19, start: "134123456789012345" }, { role: "keeper", id: 17, start: "134123456789012301" }]);
  assert.ok(!JSON.stringify(found).includes("private"));
  assert.deepEqual(knownOf(KEEPER, null), [], "without a start the keeper could be another process");
  assert.deepEqual(knownOf(null, TREE).map(({ role }) => role), ["harness"]);
  assert.deepEqual(knownOf(KEEPER, '{"harness":19,"start":null,"keeper_start":null}'), []);
  assert.deepEqual(knownOf(KEEPER, '{"harness":0,"start":5,"keeper_start":6}').map(({ role }) => role), ["keeper"], "no process has the id 0, which a signal takes for a whole group");
  assert.deepEqual(knownOf("", "{"), []);
});

test("a process is the one that Hive named only where the start of its id is the same", () => {
  const known = { role: /** @type {const} */ ("harness"), id: 19, start: "134123456789012345" };
  for (const platform of ["win32", "linux"]) {
    assert.equal(runs(platform, known, "134123456789012345"), true);
    for (const now of ["134123456789012346", "", null, undefined]) assert.equal(runs(platform, known, now), false, `${platform} ${now}`);
  }
  const mac = { ...known, start: "1893974405987654" };
  assert.equal(runs("darwin", mac, "Mon Jan  7 00:00:05 2030"), true);
  for (const now of ["Mon Jan  7 00:00:06 2030", "Mon Jan  7 00:00:04 2030", "no date", undefined]) assert.equal(runs("darwin", mac, now), false, `${now}`);
  assert.equal(startInStat("19 (a name) with) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 20 21"), "987654");
  assert.equal(startInStat("19 (a name) Z 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 20 21"), null, "one that ended and was not asked for yet runs no more");
  assert.equal(startInStat(""), null);
  assert.deepEqual([...startsIn("darwin", "   17 Ss   Mon Jan  7 00:00:05 2030\n18 Z Mon Jan  7 00:00:05 2030\nno line\n")], [[17, "Mon Jan  7 00:00:05 2030"]]);
  assert.deepEqual([...startsIn("win32", "19 134123456789012345\r\n20 \r\nno line\r\n")], [[19, "134123456789012345"]]);
});

test("an answer of the system that does not hold the canary's own process is no end of the others", () => {
  const [harness, keeper] = knownOf(KEEPER, TREE);
  assert.deepEqual(running("linux", [harness, keeper], new Map([[1, "5"], [19, harness.start], [17, "9"]]), 1), [harness]);
  for (const now of [new Map(), new Map([[1, null]]), new Map([[19, harness.start]])]) assert.throws(() => running("win32", [harness], now, 1), /did not say/);
});

test("the system says of a process the start that Hive writes, and ends it only with that start", async (t) => {
  const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1_000)"], { stdio: "ignore", windowsHide: true });
  t.after(() => child.kill("SIGKILL"));
  const ended = new Promise((done) => child.once("exit", done));
  const known = { role: /** @type {const} */ ("harness"), id: child.pid ?? 0, start: startOf(child.pid ?? 0) };
  if (process.platform === "linux") {
    assert.equal(runs("linux", known, startInStat(fs.readFileSync(`/proc/${known.id}/stat`, "utf8"))), true);
    return;
  }
  const said = (/** @type {{ program: string, args: string[] }} */ { program, args }) => spawnSync(program, args, { encoding: "utf8", windowsHide: true, env: { ...process.env, LC_ALL: "C", TZ: "UTC" } }).stdout;
  // One that ended: the system says nothing of its id, and says the other all the same. A number that is no id of a
  // process, as one above the greatest of macOS, has `ps` say nothing at all.
  const gone = spawnSync(process.execPath, ["-e", ""], { stdio: "ignore", windowsHide: true }).pid;
  assert.equal(runs(process.platform, known, startsIn(process.platform, said(starts(process.platform, [known.id, gone]))).get(known.id)), true);
  if (process.platform !== "win32") return;
  const { args } = ending(known);
  assert.ok(args[3].indexOf("$one.Handle") > 0 && args[3].indexOf("$one.Handle") < args[3].indexOf("StartTime"), "the process is held before its start is looked at, so its id goes to no other one in between");
  said(ending({ ...known, start: `${BigInt(known.start) + 1n}` }));
  assert.equal(runs("win32", known, startsIn("win32", said(starts("win32", [known.id]))).get(known.id)), true, "another start ends nothing");
  said(ending(known));
  await ended;
});

test("a look at the processes of Windows reads no module of the machine but the one that it needs", { skip: process.platform === "win32" ? false : "the commands are of Windows" }, (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-modules-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  // A module of the machine that has the commands of the looks as well: whoever looks for a command finds it first, and runs it.
  fs.mkdirSync(path.join(folder, "Invented"));
  fs.writeFileSync(path.join(folder, "Invented", "Invented.psm1"), ["Get-Process", "Get-CimInstance", "ForEach-Object"].map((name) => `function ${name} { Write-Output "an invented module" }\n`).join(""));
  /** @type {Record<string, string | undefined>} */
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toUpperCase() !== "PSMODULEPATH"));
  env.PSModulePath = folder;
  const said = (/** @type {{ program: string, args: string[] }} */ { program, args }) => spawnSync(program, args, { encoding: "utf8", windowsHide: true, env, maxBuffer: 1 << 26 });
  const control = said({ program: "powershell", args: ["-NoProfile", "-NonInteractive", "-Command", "Get-CimInstance Win32_Process"] });
  // Where the machine runs no scripts PowerShell names the module, and does not load it.
  assert.match(control.stdout + control.stderr, /invented/i, "a command that nothing loaded is looked for in the modules of the machine");
  assert.ok(startsIn("win32", said(starts("win32", [process.pid])).stdout).get(process.pid), "the starts are said");
  assert.match(said(listing("win32")).stdout, new RegExp(`^${process.pid} .*node`, "m"), "the processes are listed");
  const none = said(ending({ role: "harness", id: process.pid, start: "1" }));
  assert.deepEqual([none.status, none.stdout, none.stderr], [0, "", ""], "another start ends nothing, and the command ran");
});

test("the processes that name the bench are those with a folder of it in their command line, and not the canary's own, a keeper of Hive's, or those of another bench", () => {
  const text = "  17 /x/bench/harness/bin/claude -p\r\n18 node main.mjs launched /x/bench/\n19 D:\\T\\Bench\\harness\\bin\\claude.exe\n20 /x/bench2/harness/bin/claude\n21 hive daemon --until-stdin-ends\nno line of a process\n22 /checkout/target/release/hive daemon keep\n";
  assert.deepEqual(naming(text, ["/x/bench", "D:/t/bench"], 18), [{ id: 17, line: "/x/bench/harness/bin/claude -p" }, { id: 19, line: "D:\\T\\Bench\\harness\\bin\\claude.exe" }]);
  assert.equal(listing("win32").program, "powershell");
  assert.deepEqual(listing("darwin"), listing("linux"));
});

/** A line that sends a signal to a process by its id, or has the system end one by its id or its name. A child is ended by its handle, `child.kill`. */
const SIGNALS = /\bprocess\??\.kill\b|\bprocess\[|\btaskkill\b|\bStop-Process\b|\bp?kill(?:all)?\s+-|\bGetProcessById\([^)]*\)\.Kill|import\s*\{[^}]*\bkill\b[^}]*\}\s*from\s*"(?:node:)?process"/;
/**
 * The lines of the scripts and the tests under `tools/` that may, each with why no foreign process is hit, by its file
 * from there.
 * @type {Record<string, string[]>}
 */
const MAY_SIGNAL = {
  // The signal 0 asks and ends nothing. The other line stands behind the look at the id and the start.
  "canary/fixtures/kill.mjs": ["process.kill(id, 0);", 'process.kill(one.id, "SIGKILL");'],
  // Behind the look at the id and the start, as in a night.
  "canary/main.mjs": ['if (running([one]).length > 0) process.kill(one.id, "SIGKILL");'],
  // The group of a child that the program holds and has not seen end, whose id the system keeps till then.
  "canary/fixtures/stand-in/pty.mjs": ['process.kill(-child.pid, "SIGKILL");'],
  "canary/main.test.mjs": ['else process.kill(-(/** @type {number} */ (step.pid)), "SIGKILL");'],
};

test("no script and no test under tools/ ends a process by its id alone, which the system gives to another program once the process has ended", () => {
  const tools = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
  const files = fs.readdirSync(tools, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile() && /\.(?:[cm]?[jt]s|sh|ps1)$/.test(entry.name)).map((entry) => path.join(entry.parentPath, entry.name));
  /** @type {Record<string, string[]>} */
  const found = {};
  for (const file of files) {
    const name = path.relative(tools, file).replace(/\\/g, "/");
    if (name.split("/").includes("node_modules") || name === "canary/processes.test.mjs") continue;
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/).map((line) => line.trim()).filter((line) => SIGNALS.test(line) && !/^(?:\/\/|\*|\/\*\*|#)/.test(line));
    if (lines.length > 0) found[name] = lines;
  }
  assert.ok(files.length > 50, "the folder was read");
  assert.deepEqual(found, MAY_SIGNAL, "a process is ended by the handle that the program holds, or by fixtures/kill.mjs, by its id and its start");
  for (const line of ['process.kill(pid, "SIGKILL");', "process.kill(started)", 'spawnSync("taskkill", ["/PID", id]);', "kill -9 $pid", "Stop-Process -Id $id", 'import { kill } from "node:process";']) assert.match(line, SIGNALS);
  for (const line of ['child.kill("SIGKILL");', "endIfRunning(one);"]) assert.doesNotMatch(line, SIGNALS);
});
