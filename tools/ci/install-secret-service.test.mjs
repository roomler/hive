// Tests of the script that installs the secret service of the store tests of the vault. Run:
// node --test tools/ci/install-secret-service.test.mjs
// No network and no root: the script finds stand-ins for sudo, apt-get and dpkg, and nothing else of
// the system but the few programs that `tools` names, so it cannot reach the real ones. A stand-in
// that hangs is ended by the real `timeout`, within limits of a fraction of a second.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const SCRIPT = path.join(here, "install-secret-service.sh");
const PROGRAMS = ["gnome-keyring-daemon", "dbus-daemon"];
const LINUX = { skip: process.platform === "linux" ? false : "the script runs on Linux alone" };
const SHORT = { APT_UPDATE_LIMIT: "0.4", APT_INSTALL_LIMIT: "0.4", APT_REPAIR_LIMIT: "0.4", APT_KILL_AFTER: "0.2", APT_PAUSE: "0" };

// What a stand-in does. HANG goes on after the first signal, and so does the sleep that it started,
// so only a kill of both ends it. It notes the number of the sleep, which has to be gone afterwards.
const HANG = `trap '' TERM; sleep 60 & echo $! >> "$ROOM/hung"; wait; wait`;
const FAIL = "exit 100";
const PLACE = PROGRAMS.map((p) => `ln -s "$ROOM/tools/true" "$ROOM/bin/${p}"`).join("; ");
/** One thing in the first `n` calls, and another from then on. */
const first = (n, then, after) => `if [ "$(grep -c "^$SELF" "$ROOM/calls")" -le ${n} ]; then ${then}; else ${after}; fi`;

/** Runs the script with stand-ins: what `update`, `install` and `dpkg` do, and other programs. */
function run(t, { update = "", install = PLACE, dpkg = "", there = [], limits = SHORT, more = {} } = {}) {
  const room = fs.mkdtempSync(path.join(os.tmpdir(), "hive-apt-"));
  t.after(() => fs.rmSync(room, { recursive: true, force: true }));
  for (const folder of ["bin", "tools"]) fs.mkdirSync(path.join(room, folder));
  const found = (name) => (process.env.PATH ?? "").split(":").map((dir) => path.join(dir, name)).find((file) => fs.existsSync(file));
  for (const name of ["bash", "timeout", "sleep", "grep", "ln", "true"]) {
    const real = found(name);
    assert.ok(real, `${name} is on this machine`);
    fs.symlinkSync(real, path.join(room, "tools", name));
  }
  const put = (name, text) => fs.writeFileSync(path.join(room, "bin", name), `#!${found("bash")}\n${text}\n`, { mode: 0o755 });
  put("sudo", 'exec "$@"');
  put("apt-get", `echo "apt-get $*" >> "$ROOM/calls"\ncase " $* " in\n  *" update "*) SELF="apt-get.* update"; ${update || ":"} ;;\n  *" install "*) SELF="apt-get.* install"; ${install || ":"} ;;\n  *) exit 64 ;;\nesac`);
  put("dpkg", `echo "dpkg $*" >> "$ROOM/calls"\nSELF=dpkg; ${dpkg || ":"}`);
  for (const name of there) put(name, "exit 0");
  for (const [name, text] of Object.entries(more)) put(name, text);
  fs.writeFileSync(path.join(room, "calls"), "");
  const ran = spawnSync(path.join(room, "tools", "bash"), [SCRIPT], { encoding: "utf8", timeout: 30_000, env: { ...limits, ROOM: room, PATH: `${path.join(room, "bin")}:${path.join(room, "tools")}` } });
  const lines = (file) => (fs.existsSync(path.join(room, file)) ? fs.readFileSync(path.join(room, file), "utf8").trim().split("\n").filter(Boolean) : []);
  const calls = lines("calls");
  return {
    code: ran.status,
    out: ran.stdout.trim().split("\n"),
    err: ran.stderr,
    calls,
    // The calls by what they are for: "update", "install" or "dpkg --configure -a".
    asked: calls.map((call) => (call.startsWith("dpkg") ? call : /\b(update|install)\b/.exec(call)?.[1])),
    hung: lines("hung").map(Number),
    noted: lines("noted"),
  };
}
/** Whether a process still runs. One that has ended and that nobody has asked for yet does not. */
const runs = (pid) => {
  try {
    return !/^State:\s*Z/m.test(fs.readFileSync(`/proc/${pid}/status`, "utf8"));
  } catch {
    return false;
  }
};
/** Whether a killed process is gone. The system may end it a moment after the script that had it killed, so it is asked
 * again until it is, for ten seconds at most. */
const gone = (pid) => {
  const nap = new Int32Array(new SharedArrayBuffer(4));
  for (let i = 0; i < 1000 && runs(pid); i += 1) Atomics.wait(nap, 0, 0, 10);
  return !runs(pid);
};
const CONFIGURE = "dpkg --configure -a";

test("the first try that works installs both packages, with short waits for a source, and says so in one line", LINUX, (t) => {
  const ran = run(t);
  assert.equal(ran.code, 0, ran.err);
  assert.deepEqual(ran.asked, ["update", "install"]);
  assert.match(ran.calls[1], / install --yes --no-install-recommends gnome-keyring dbus$/);
  for (const call of ran.calls) {
    for (const wait of ["http::Timeout", "https::Timeout", "Retries"]) {
      const given = Number(new RegExp(`-o Acquire::${wait}=(\\d+)`).exec(call)?.[1]);
      assert.ok(given > 0 && given <= 30, `${call}: Acquire::${wait} is short`);
    }
    assert.match(call, /-o Dpkg::Use-Pty=0/, "dpkg stays where the kill of apt-get reaches it");
  }
  assert.deepEqual(ran.out, ["Try 1 of 3 installed the secret service."]);
});

test("an update that hangs and does not end at the first signal is killed, with what it started, and tried three times", LINUX, (t) => {
  const ran = run(t, { update: HANG });
  assert.equal(ran.code, 1);
  assert.deepEqual(ran.asked, ["update", CONFIGURE, "update", CONFIGURE, "update"]);
  assert.deepEqual(ran.out, [1, 2, 3].map((n) => `Try ${n} of 3 failed: apt-get update did not end within 0.4 seconds.`));
  assert.match(ran.err, /^The secret service of the store tests could not be installed in 3 tries: apt-get update did not end within 0\.4 seconds\.$/m);
  assert.equal(ran.hung.length, 3);
  for (const pid of ran.hung) assert.ok(gone(pid), "nothing of a killed call lives on");
});

test("an install that hangs once is killed, what it left is put right, and the second try installs", LINUX, (t) => {
  const ran = run(t, { install: first(1, HANG, PLACE) });
  assert.equal(ran.code, 0, ran.err);
  assert.deepEqual(ran.asked, ["update", "install", CONFIGURE, "update", "install"]);
  assert.deepEqual(ran.out, ["Try 1 of 3 failed: apt-get install did not end within 0.4 seconds.", "Try 2 of 3 installed the secret service."]);
  assert.ok(gone(ran.hung[0]));
});

test("an update that fails is tried again, and one that always fails ends the script with a plain sentence", LINUX, (t) => {
  const once = run(t, { update: first(1, FAIL, ":") });
  assert.equal(once.code, 0, once.err);
  assert.deepEqual(once.out, ["Try 1 of 3 failed: apt-get update ended with code 100.", "Try 2 of 3 installed the secret service."]);
  const always = run(t, { update: FAIL });
  assert.equal(always.code, 1);
  assert.equal(always.asked.filter((what) => what === "update").length, 3);
  assert.match(always.err, /could not be installed in 3 tries: apt-get update ended with code 100\.$/m);
});

test("the repair between two tries has a limit too, and the next try is made where it fails", LINUX, (t) => {
  const ran = run(t, { update: first(1, FAIL, ":"), dpkg: HANG });
  assert.equal(ran.code, 0, ran.err);
  assert.equal(ran.out[1], "Before the next try: dpkg --configure -a did not end within 0.4 seconds.");
  assert.ok(gone(ran.hung[0]));
});

test("where both programs are there nothing is fetched, and where one is missing it is", LINUX, (t) => {
  const both = run(t, { there: PROGRAMS });
  assert.equal(both.code, 0, both.err);
  assert.deepEqual(both.calls, []);
  assert.deepEqual(both.out, ["The secret service is there already: nothing is fetched."]);
  for (const missing of PROGRAMS) {
    const one = run(t, { there: PROGRAMS.filter((p) => p !== missing), install: `ln -s "$ROOM/tools/true" "$ROOM/bin/${missing}"` });
    assert.equal(one.code, 0, one.err);
    assert.deepEqual(one.asked, ["update", "install"], `${missing} is missing`);
  }
});

test("an install that ends well without one of the two programs does not pass", LINUX, (t) => {
  for (const missing of PROGRAMS) {
    const ran = run(t, { install: PROGRAMS.filter((p) => p !== missing).map((p) => `ln -sf "$ROOM/tools/true" "$ROOM/bin/${p}"`).join("; ") });
    assert.equal(ran.code, 1);
    assert.match(ran.err, new RegExp(`apt-get install ended well, and ${missing} is not there\\.$`, "m"));
  }
});

test("each step that runs the script has a limit a little above the sum of all tries, and well below the limit of its job", LINUX, (t) => {
  // The longest run with the limits that the script has by itself: every call goes to its limit and
  // is killed there, and the update ends well at its last moment, so that the install follows. The
  // stand-ins for `timeout` and `sleep` note the seconds and wait for nothing.
  const longest = run(t, {
    limits: {},
    more: {
      timeout: `after=\${1#--kill-after=}; [ "$after" != "$1" ] || exit 65\necho "$2 $after $3" >> "$ROOM/noted"; shift 2; "$@"\ncase " $* " in *" update "*) exit 0 ;; *) exit 137 ;; esac`,
      sleep: 'echo "$1 0 sleep" >> "$ROOM/noted"',
    },
  });
  assert.equal(longest.code, 1);
  const noted = longest.noted.map((line) => line.split(" "));
  assert.deepEqual(noted.map(([limit, , program]) => `${program} ${limit}`), ["apt-get 120", "apt-get 180", "sleep 5", "dpkg 60", "apt-get 120", "apt-get 180", "sleep 5", "dpkg 60", "apt-get 120", "apt-get 180"]);
  const minutes = noted.reduce((sum, [limit, after]) => sum + Number(limit) + Number(after), 0) / 60;
  const folder = path.join(root, ".github", "workflows");
  const held = [];
  for (const file of fs.readdirSync(folder).filter((name) => /\.ya?ml$/.test(name))) {
    const text = fs.readFileSync(path.join(folder, file), "utf8");
    for (const job of text.split(/\n(?= {2}[\w-]+:\n)/).slice(1)) {
      for (const step of job.split(/\n {6}- /).slice(1).filter((body) => body.includes("install-secret-service.sh"))) {
        const where = `.github/workflows/${file}, the job \`${/^ {2}([\w-]+):/.exec(job)?.[1]}\``;
        assert.match(step, /\n {8}if: runner\.os == 'Linux'\n/, `${where}: on Linux alone`);
        assert.match(step, /\n {8}run: bash tools\/ci\/install-secret-service\.sh(\n|$)/, `${where}: with the limits of the script`);
        const own = Number(/\n {8}timeout-minutes: (\d+)\n/.exec(step)?.[1]);
        assert.ok(own > minutes && own <= minutes + 3, `${where}: the step has ${own} minutes, where all tries can take ${minutes.toFixed(1)}`);
        // The limit of the job, or the one that it gives to Linux.
        const whole = Number(/\n {4}timeout-minutes: (?:\$\{\{ startsWith\(matrix\.system, 'linux'\) && )?(\d+)/.exec(job)?.[1]);
        assert.ok(own <= whole / 2, `${where}: the step has ${own} minutes of the ${whole} of the job`);
        held.push(file);
      }
    }
  }
  assert.ok(held.includes("ci.yml"), "the tests of ci.yml install through the script: the reading of the steps misses it");
});
