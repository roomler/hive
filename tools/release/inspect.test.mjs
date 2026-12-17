import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { RELEASE, TARGETS, systemOf } from "./build.mjs";
import { GLIBC_FLOOR, MACOS_FLOOR, features, glibcCeiling, imports, minos, signature } from "./inspect.mjs";

// Invented outputs of the tools, in the form that each prints, for a binary that is a release.
const fixture = (name) => fs.readFileSync(new URL(`./fixtures/${name}`, import.meta.url), "utf8");
const TREE = fixture("tree.txt");
const VERSIONS = fixture("version-info.txt");
const IMPORTS = fixture("coff-imports.txt");
const MINOS = fixture("macho-version-min.txt");
const CODESIGN = fixture("codesign.txt");

const refused = (finding, pattern) => {
  assert.equal(finding.ok, false, finding.says);
  assert.match(finding.says, pattern);
};

test("the recorded clean outputs pass", () => {
  assert.deepEqual(features(TREE), { check: "features", ok: true, says: "17 packages, and no feature of the tests among them" });
  assert.deepEqual(glibcCeiling(VERSIONS), { check: "glibc", ok: true, says: "the binary asks for glibc 2.34 at most, and the floor is 2.35" });
  assert.deepEqual(imports(IMPORTS), { check: "imports", ok: true, says: "the binary imports 7 libraries of the system, and no C runtime" });
  assert.deepEqual(minos(MINOS), { check: "minos", ok: true, says: "the binary runs on macOS 14.0 and later" });
  assert.deepEqual(signature({ code: 0, output: CODESIGN }), { check: "signature", ok: true, says: "the signature of the binary is valid: hive: valid on disk; hive: satisfies its Designated Requirement" });
  // The same outputs with the line ends of Windows.
  for (const [check, text] of [[features, TREE], [glibcCeiling, VERSIONS], [imports, IMPORTS], [minos, MINOS]]) assert.equal(check(text.replace(/\n/g, "\r\n")).ok, true, check.name);
});

test("a tree with hive-core testing is refused", () => {
  refused(features(TREE.replace('hive-core feature "default" (*)', 'hive-core feature "testing"')), /the feature "testing" of hive-core\. Build it with `cargo build -p hive`/);
  // Every feature of the tests of every crate of Hive.
  refused(features(`${TREE}hive-adapter feature "suite"\n`), /the feature "suite" of hive-adapter/);
  refused(features(`${TREE}hive-store feature "suite"\nhive-rules feature "suite"\n`), /the feature "suite" of hive-store, the feature "suite" of hive-rules/);
  // A feature of that name of a crate from outside is none of the tests of Hive.
  assert.equal(features(`${TREE}proptest feature "testing"\n`).ok, true);
});

test("a tree with hive-testkit is refused", () => {
  refused(features(`${TREE}hive-testkit v0.1.0 (/src/hive/crates/hive-testkit)\n`), /the test kit, hive-testkit/);
  refused(features(`${TREE}hive-testkit feature "default"\n`), /the test kit, hive-testkit/);
});

test("a tree that is not the one of the binary is refused", () => {
  refused(features(""), /not that of the package hive/);
  refused(features(TREE.replace(/^hive v0\.1\.0/, "hive-core v0.1.0")), /not that of the package hive/);
  refused(features("error: package ID specification `hive` did not match any packages\n"), /not that of the package hive/);
});

test("GLIBC_2.36 is refused", () => {
  refused(glibcCeiling(VERSIONS.replace("Name: GLIBC_2.34", "Name: GLIBC_2.36")), /asks for glibc 2\.36, above the floor 2\.35: build it on Ubuntu 22\.04/);
  refused(glibcCeiling(`${VERSIONS}    Name: memfd_create@GLIBC_3.0\n`), /glibc 3\.0, above the floor/);
  // The floor itself passes, and numbers compare as numbers.
  assert.equal(glibcCeiling(VERSIONS.replace("Name: GLIBC_2.34", "Name: GLIBC_2.35")).ok, true);
  assert.match(glibcCeiling("Name: GLIBC_2.9\nName: GLIBC_2.17\n").says, /glibc 2\.17 at most/);
  refused(glibcCeiling("File: hive\nFormat: elf64-x86-64\n"), /asks for no version of glibc/);
  assert.deepEqual(GLIBC_FLOOR, [2, 35]);
});

test("VCRUNTIME140 is refused", () => {
  const dynamic = (dll) => `${IMPORTS}Import {\n  Name: ${dll}\n  ImportLookupTableRVA: 0x7A8F00\n  ImportAddressTableRVA: 0x644900\n  Symbol: memcpy (0)\n}\n`;
  refused(imports(dynamic("VCRUNTIME140.dll")), /imports the C runtime, VCRUNTIME140\.dll, which a Windows without Visual C\+\+ lacks: build it with -C target-feature=\+crt-static/);
  refused(imports(dynamic("vcruntime140_1.dll")), /vcruntime140_1\.dll/);
  refused(imports(dynamic("MSVCP140.dll")), /MSVCP140\.dll/);
  refused(imports(dynamic("api-ms-win-crt-runtime-l1-1-0.dll")), /api-ms-win-crt-runtime-l1-1-0\.dll/);
  // A part of the system that is no C runtime passes.
  assert.equal(imports(dynamic("api-ms-win-core-file-l1-1-0.dll")).ok, true);
  refused(imports("File: hive.exe\nFormat: COFF-x86-64\n"), /imports no library/);
});

test("minos 15.0 is refused", () => {
  refused(minos(MINOS.replace("Version: 14.0", "Version: 15.0")), /names macOS 15\.0 as the oldest that it runs on, where the release names 14\.0: build it with MACOSX_DEPLOYMENT_TARGET=14\.0/);
  refused(minos(MINOS.replace("Version: 14.0", "Version: 13.0")), /macOS 13\.0/);
  // The older load command names the version as well, and one of another platform is none.
  assert.equal(minos("MinVersion {\n  Cmd: LC_VERSION_MIN_MACOSX\n  Size: 16\n  Version: 14.0\n  SDK: 15.5\n}\n").ok, true);
  refused(minos(MINOS.replace("Platform: macos", "Platform: ios")), /names no oldest version of macOS/);
  refused(minos("File: hive\nFormat: Mach-O arm64\n"), /names no oldest version of macOS/);
  assert.equal(MACOS_FLOOR, "14.0");
});

test("a codesign failure is refused", () => {
  refused(signature({ code: 1, output: "hive: invalid signature (code or signature have been modified)\nIn architecture: arm64\n" }), /codesign holds the signature of the binary invalid \(code 1: hive: invalid signature \(code or signature have been modified\); In architecture: arm64\): a step after the build changed the binary/);
  refused(signature({ code: 1, output: "hive: code object is not signed at all\n" }), /not signed at all/);
  // An end by a signal gives no code, and refuses as well.
  refused(signature({ code: null, output: "" }), /invalid \(code null\)/);
  // A valid signature that codesign says nothing more of passes.
  assert.deepEqual(signature({ code: 0, output: "" }), { check: "signature", ok: true, says: "the signature of the binary is valid" });
});

// The jobs of a workflow, each its name and the lines of its matrix `- { target: ..., runner: ... }`.
const matrixOf = (workflow) => {
  const jobs = new Map();
  let job = null;
  for (const line of workflow.replace(/\r\n/g, "\n").split("\n")) {
    const named = /^ {2}([\w-]+):$/.exec(line);
    if (named) jobs.set((job = named[1]), []);
    const row = /^ {10}- \{ target: ([\w-]+), runner: ([\w.-]+) \}$/.exec(line);
    if (job && row) jobs.get(job).push([row[1], row[2]]);
  }
  return jobs;
};

// The glibc of each hosted image of Ubuntu that the release may build on.
const GLIBC_OF_IMAGE = { "ubuntu-22.04": [2, 35], "ubuntu-22.04-arm": [2, 35], "ubuntu-24.04": [2, 39], "ubuntu-24.04-arm": [2, 39] };

test("the floor of each system is one in the build, the inspection, the runners and the docs", () => {
  const root = new URL("../../", import.meta.url);
  const jobs = matrixOf(fs.readFileSync(new URL(".github/workflows/release.yml", root), "utf8"));
  // Each target of a release is built once, on the oldest hosted image of its system.
  const build = jobs.get("build");
  assert.deepEqual(build.map(([target]) => target), Object.keys(TARGETS));
  for (const [target, runner] of build) {
    const system = systemOf(target);
    if (system === "linux") assert.deepEqual(GLIBC_OF_IMAGE[runner], GLIBC_FLOOR, `${target} is built on ${runner}, whose glibc is the floor`);
    if (system === "windows") assert.equal(runner, "windows-2022", target);
    if (system === "macos") assert.equal(runner, "macos-15", target);
  }
  // The build names the floor of macOS that the inspection holds.
  assert.equal(RELEASE.MACOSX_DEPLOYMENT_TARGET, MACOS_FLOOR);
  // The page of the tests states the same floors.
  const row = /^\| \*\*Oldest version\*\* \(phase 1\) \|(.*)\|$/m.exec(fs.readFileSync(new URL("docs/testing.md", root), "utf8").replace(/\r\n/g, "\n"));
  assert.ok(row, "docs/testing.md states the oldest version of each system in the table of the three systems");
  const [linux, windows, macos] = row[1].split("|").map((cell) => cell.trim());
  assert.match(linux, new RegExp(`glibc ${GLIBC_FLOOR.join("\\.")}\\b`));
  assert.match(windows, /Windows 10 22H2 and Windows 11, with the C runtime linked in/);
  assert.match(macos, new RegExp(`^macOS 15 and later\\b.*built for macOS ${MACOS_FLOOR.replace(/\.0$/, "")}\\b`));
});
