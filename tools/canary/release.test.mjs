// Tests of the release that the canary takes. Run: node --test tools/canary/*.test.mjs
// No network and no model: the answer of the registry is a file of fixtures/.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { newest, compareVersions, standing, platformPackage, testedOf, raised, binaryIn } from "./release.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const registry = () => JSON.parse(fs.readFileSync(path.join(here, "fixtures", "registry.json"), "utf8"));

test("the newest release is the one under the tag latest, found in a recorded answer of the registry", () => {
  assert.deepEqual(newest(registry()), { version: "2.1.348", published: "2020-01-03T00:00:00.000Z" });
  assert.throws(() => newest({ "dist-tags": { latest: "2.1" } }), /three numbers/);
  assert.throws(() => newest({}), /three numbers/);
});

test("versions compare by their numbers, not as text", () => {
  assert.equal(compareVersions("2.1.99", "2.1.100"), -1);
  assert.equal(compareVersions("2.1.347", "2.1.347"), 0);
  assert.equal(compareVersions("3.0.0", "2.9.999"), 1);
});

test("a release is tested, new, or older than the newest tested one", () => {
  const tested = [
    { version: "2.1.346", by: /** @type {const} */ ("fixtures"), like: null },
    { version: "2.1.347", by: /** @type {const} */ ("fixtures"), like: null },
  ];
  assert.equal(standing({ version: "2.1.347", published: null }, tested), "tested");
  assert.equal(standing({ version: "2.1.348", published: null }, tested), "new");
  assert.equal(standing({ version: "2.1.340", published: null }, tested), "older");
});

test("the platform package is named for each system and processor of a runner, and for no other", () => {
  assert.equal(platformPackage("linux", "x64"), "@anthropic-ai/claude-code-linux-x64");
  assert.equal(platformPackage("win32", "x64"), "@anthropic-ai/claude-code-win32-x64");
  assert.equal(platformPackage("darwin", "arm64"), "@anthropic-ai/claude-code-darwin-arm64");
  assert.throws(() => platformPackage("aix", "ppc64"), /no aix/);
});

// A tested file of invented releases, with a comment and a blank line.
const TESTED = "# The releases that the adapter was tested against.\n2.1.332 fixtures\n\n2.1.346 fixtures\n2.1.347 canary 2.1.346\n";

test("the tested file reads lines of fixtures and of the canary, and refuses one of another form, a version named twice and a file out of order", () => {
  assert.deepEqual(testedOf(TESTED), [
    { version: "2.1.332", by: "fixtures", like: null },
    { version: "2.1.346", by: "fixtures", like: null },
    { version: "2.1.347", by: "canary", like: "2.1.346" },
  ]);
  assert.deepEqual(testedOf(TESTED.replace(/\n/g, "\r\n")), testedOf(TESTED), "a file with line ends of Windows reads alike");
  assert.deepEqual(testedOf(""), []);
  for (const [text, refused] of [
    ["2.1.346 fixture\n", /line 1 .* is no/],
    ["2.1.346  fixtures\n", /line 1 .* is no/],
    ["2.1 fixtures\n", /line 1 .* is no/],
    ["2.1.346 fixtures # a comment after a line\n", /line 1 .* is no/],
    [" # a comment that does not start the line\n", /line 1 .* is no/],
    ["2.1.346 canary\n", /line 1 .* is no/],
    ["2.1.346 fixtures\n2.1.346 fixtures\n", /line 2 .* names 2\.1\.346 a second time/],
    ["2.1.346 fixtures\n2.1.346 canary 2.1.346\n", /line 2 .* a second time/],
    ["2.1.99 fixtures\n2.1.100 fixtures\n2.1.98 fixtures\n", /line 3 .* names 2\.1\.98 after 2\.1\.100/],
    ["2.1.346 fixtures\n2.1.347 canary 2.1.345\n", /line 2 .* no earlier line names 2\.1\.345 fixtures/],
    ["2.1.346 fixtures\n2.1.347 canary 2.1.346\n2.1.348 canary 2.1.347\n", /line 3 .* no earlier line names 2\.1\.347 fixtures/],
    ["2.1.346 canary 2.1.347\n2.1.347 fixtures\n", /line 1 .* no earlier line/],
  ]) assert.throws(() => testedOf(/** @type {string} */ (text)), /** @type {RegExp} */ (refused), JSON.stringify(text));
});

test("a raise adds the line of the release at the end, and leaves the rest of the file byte for byte", () => {
  const after = raised(TESTED, "2.1.348", "2.1.346");
  assert.equal(after, `${TESTED}2.1.348 canary 2.1.346\n`);
  assert.equal(after.slice(0, TESTED.length), TESTED);
  assert.deepEqual(testedOf(after).at(-1), { version: "2.1.348", by: "canary", like: "2.1.346" });
  assert.equal(raised(TESTED.trimEnd(), "2.1.348", "2.1.332"), `${TESTED}2.1.348 canary 2.1.332\n`, "a file without a line end after its last line gets one");
  const windows = TESTED.replace(/\n/g, "\r\n");
  assert.equal(raised(windows, "2.1.348", "2.1.346"), `${windows}2.1.348 canary 2.1.346\r\n`, "a file of the line ends of Windows keeps them");
  assert.throws(() => raised(TESTED, "2.1.347", "2.1.346"), /a second time/);
  assert.throws(() => raised(TESTED, "2.1.340", "2.1.332"), /after 2\.1\.347/);
  assert.throws(() => raised(TESTED, "2.1.348", "2.1.347"), /no earlier line names 2\.1\.347 fixtures/);
});

test("the program of a platform package is the one file named claude, or claude.exe on Windows", () => {
  assert.equal(binaryIn(["package.json", "README.md", "claude"], "linux"), "claude");
  assert.equal(binaryIn(["package.json", "bin/claude", "bin/claude.d.ts", "lib/claude.js"], "darwin"), "bin/claude");
  assert.equal(binaryIn(["package.json", "claude.exe", "claude"], "win32"), "claude.exe");
  assert.equal(binaryIn(["package.json", "bin\\Claude.EXE"], "win32"), "bin\\Claude.EXE");
  assert.throws(() => binaryIn(["package.json", "claude.exe"], "linux"), /0 files named claude,/);
  assert.throws(() => binaryIn(["package.json"], "win32"), /0 files named claude\.exe/);
  assert.throws(() => binaryIn(["claude", "vendor/claude"], "linux"), /2 files named claude, where it holds one: claude, vendor\/claude/);
  assert.throws(() => binaryIn(["Claude"], "darwin"), /0 files/, "off Windows a name is read as it is written");
});
