// The tests of the lane browsers of the night (browsers.mjs). They start no browser and no just: a
// stand-in gives the code that each command of the lane ends with.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { commandsOf, ENGINES, resultOf, runLane } from "./browsers.mjs";
import { OUT } from "./lane.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

test("the lane runs the flows in the three engines that the recipes of the flows know", () => {
  assert.deepEqual(ENGINES, ["chromium", "firefox", "webkit"]);
  assert.deepEqual(commandsOf("webkit"), [
    ["just", "ui-ends", "webkit"],
    ["just", "ui-open", "webkit"],
  ]);
  const justfile = fs.readFileSync(path.join(ROOT, "justfile"), "utf8");
  assert.match(justfile, /^ui-ends \$HIVE_ENGINE: ui\r?$/m, "the recipe of the flows takes the engine");
  assert.match(justfile, /^ui-open \$HIVE_ENGINE: ui\r?$/m, "the recipe of the flow of hive open takes the engine");
  for (const engine of ENGINES) assert.ok(justfile.includes(engine), `the recipe of the engines installs ${engine}`);
});

// Node ends a run of tests with success where its pattern matches no file, so the recipe would pass
// with no flow run if the flow moved. The build comes before the flow, which runs what was built.
test("the recipe of the flow of hive open builds hive and runs a flow that git tracks, which no other recipe of the web UI runs", () => {
  const justfile = fs.readFileSync(path.join(ROOT, "justfile"), "utf8");
  /** @param {string} head the start of the line of a recipe */
  const linesOf = (head) => {
    const lines = justfile.split(/\r?\n/);
    const at = lines.findIndex((line) => line.startsWith(head));
    assert.ok(at > 0 && lines[at - 1] === '[working-directory("ui")]', `the recipe ${head} runs in ui/`);
    const end = lines.findIndex((line, i) => i > at && !/^\s+\S/.test(line));
    return lines.slice(at + 1, end).map((line) => line.trim());
  };
  const [build, run, ...more] = linesOf("ui-open $HIVE_ENGINE:");
  assert.deepEqual(more, []);
  assert.equal(build, "cargo build --locked --package hive --bin hive");
  const pattern = /^node\s.*\s--test\s.*"([^"]+)"$/.exec(run ?? "")?.[1] ?? "";
  const tracked = execFileSync("git", ["ls-files", "-z", "--", "ui"], { cwd: ROOT, encoding: "utf8" })
    .split("\0")
    .filter(Boolean)
    .map((file) => path.posix.relative("ui", file));
  const flows = tracked.filter((file) => path.posix.matchesGlob(file, pattern));
  assert.notDeepEqual(flows, [], `the pattern ${pattern} matches no file that git tracks under ui/`);
  for (const line of [...linesOf("ui:"), ...linesOf("ui-ends $HIVE_ENGINE:")]) {
    const other = /\s--test\s.*"([^"]+)"$/.exec(line)?.[1];
    if (other !== undefined) for (const flow of flows) assert.ok(!path.posix.matchesGlob(flow, other), `${flow} needs hive, and ${line} runs it`);
  }
});

test("a recipe that fails in an engine fails the lane by its name, and the others still run", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-browsers-"));
  try {
    /** @type {string[][]} */
    const ran = [];
    /** @type {Record<string, number | null>} */
    const codes = { "ui-ends firefox": 1, "ui-ends webkit": null, "ui-open chromium": 2 };
    const passed = runLane({ system: "linux-x86_64", night: "2027-03-07", image: "ubuntu24-20270301.1", root }, (argv) => {
      ran.push(argv);
      const code = codes[argv.slice(1).join(" ")];
      return code === undefined ? 0 : code;
    });
    assert.equal(passed, false);
    assert.deepEqual(ran, ENGINES.flatMap(commandsOf), "every recipe runs in every engine, also after one failed");
    const result = JSON.parse(fs.readFileSync(path.join(root, OUT, "browsers-linux-x86_64.json"), "utf8"));
    assert.deepEqual(result, {
      lane: "browsers",
      of: "browsers",
      system: "linux-x86_64",
      night: "2027-03-07",
      image: "ubuntu24-20270301.1",
      passed: false,
      failures: [
        "linux-x86_64: chromium: just ui-open chromium ended with code 2",
        "linux-x86_64: firefox: just ui-ends firefox ended with code 1",
        "linux-x86_64: webkit: just ui-ends webkit ended with a signal",
      ],
      flaky: [],
      reports: [],
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("the lane passes where the flows pass in every engine", () => {
  const result = resultOf({ system: "linux-x86_64", night: "2027-03-07" }, ENGINES.flatMap(commandsOf).map((command) => ({ command, code: 0 })));
  assert.equal(result.passed, true);
  assert.deepEqual(result.failures, []);
  assert.equal(result.image, null);
  assert.throws(() => runLane({ system: "linux", night: "2027-03-07", root: "." }, () => 0), /a system is named as the matrix names it/);
});
