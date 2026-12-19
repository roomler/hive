// The tests of the lane browsers of the night (browsers.mjs). They start no browser and no just: a
// stand-in gives the code that the flows of each engine end with.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { commandOf, ENGINES, resultOf, runLane } from "./browsers.mjs";
import { OUT } from "./lane.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

test("the lane runs the flows in the three engines that the recipe of the flows knows", () => {
  assert.deepEqual(ENGINES, ["chromium", "firefox", "webkit"]);
  assert.deepEqual(commandOf("webkit"), ["just", "ui-ends", "webkit"]);
  const justfile = fs.readFileSync(path.join(ROOT, "justfile"), "utf8");
  assert.match(justfile, /^ui-ends \$HIVE_ENGINE: ui$/m, "the recipe of the flows takes the engine");
  for (const engine of ENGINES) assert.ok(justfile.includes(engine), `the recipe of the engines installs ${engine}`);
});

test("an engine whose flows fail fails the lane by its name, and the others still run", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hive-browsers-"));
  try {
    /** @type {string[][]} */
    const ran = [];
    const codes = { chromium: 0, firefox: 1, webkit: null };
    const passed = runLane({ system: "linux-x86_64", night: "2027-03-07", image: "ubuntu24-20270301.1", root }, (argv) => {
      ran.push(argv);
      return codes[/** @type {"chromium" | "firefox" | "webkit"} */ (argv[2])];
    });
    assert.equal(passed, false);
    assert.deepEqual(ran, ENGINES.map(commandOf), "every engine runs, also after one failed");
    const result = JSON.parse(fs.readFileSync(path.join(root, OUT, "browsers-linux-x86_64.json"), "utf8"));
    assert.deepEqual(result, {
      lane: "browsers",
      of: "browsers",
      system: "linux-x86_64",
      night: "2027-03-07",
      image: "ubuntu24-20270301.1",
      passed: false,
      failures: ["linux-x86_64: firefox: just ui-ends firefox ended with code 1", "linux-x86_64: webkit: just ui-ends webkit ended with a signal"],
      flaky: [],
      reports: [],
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("the lane passes where the flows pass in every engine", () => {
  const result = resultOf({ system: "linux-x86_64", night: "2027-03-07" }, ENGINES.map((engine) => ({ engine, code: 0 })));
  assert.equal(result.passed, true);
  assert.deepEqual(result.failures, []);
  assert.equal(result.image, null);
  assert.throws(() => runLane({ system: "linux", night: "2027-03-07", root: "." }, () => 0), /a system is named as the matrix names it/);
});
