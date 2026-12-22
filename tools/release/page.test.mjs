// The page that says how to install a release, docs/install.md, held to the release that the scripts
// beside this file make: the names of its archives, the list of its checksums and the README inside
// each archive. The commands that check and unpack an archive run here as the page holds them, on
// the system of the test, over a small archive in a folder of the test. The check of a release on a
// fresh runner runs the rest of the page (crates/hive/tests/release/page.rs).
//
// A block of commands says in the info string of its fence what it is, after the language:
// `sh linux unpack`, or `sh every` for a block of every system. A reader of the page sees none of it.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { README, UNSIGNED, nameOf, pack, readme, repositoryOf, unsignedOf } from "./archive.mjs";
import { TARGETS, programOf, rootOf } from "./build.mjs";
import { PAGE } from "./notes.mjs";
import { SUMS, sums } from "./sums.mjs";

const text = (name) => fs.readFileSync(path.join(rootOf(), name), "utf8").replace(/\r\n/g, "\n");
const page = text(PAGE);

// The blocks of commands of the page, each the words of its fence after the language and its lines.
const blocks = [...page.matchAll(/^```(?:sh|powershell) ([a-z ]+)\n([\s\S]*?)^```$/gm)].map(([, words, body]) => ({ words, body }));
const block = (words) => {
  const found = blocks.filter((b) => b.words === words);
  assert.equal(found.length, 1, `the page holds one block "${words}"`);
  return found[0].body;
};
// The lines of a block that give a variable its value, which the later blocks of the system read.
const variables = (body) => body.split("\n").filter((l) => /^(\$\w+ = |\w+=)/.test(l)).join("\n");
const VERSION = "0.1.0-rc.1";

test("every fence of the page says what its commands are", () => {
  const fences = page.match(/^```\S.*$/gm);
  assert.equal(fences.length, blocks.length, fences.join("\n"));
  for (const system of ["windows", "macos", "linux"]) for (const step of ["get", "check", "unpack", "setup"]) block(`${system} ${step}`);
});

test("the page names the archive of each target, as the release names it, and its repository", () => {
  for (const target of Object.keys(TARGETS)) assert.ok(page.includes(`\`${nameOf(target, VERSION).replace(VERSION, "<version>")}\``), target);
  const from = `https://github.com/${repositoryOf(text("Cargo.toml"))}/releases/download/v`;
  const got = {
    windows: [nameOf("x86_64-pc-windows-msvc", VERSION).replace(VERSION, "$version"), `${from}$version`],
    macos: [nameOf("aarch64-apple-darwin", VERSION).replace(VERSION, "$version"), `${from}$version`],
    linux: [nameOf("x86_64-unknown-linux-gnu", VERSION).replace(VERSION, "$version").replace("x86_64", "$(uname -m)"), `${from}$version`],
  };
  for (const [system, parts] of Object.entries(got)) for (const part of [...parts, SUMS]) assert.ok(block(`${system} get`).includes(part), `${system}: ${part}`);
  assert.ok(block("attest").includes(`--repo ${repositoryOf(text("Cargo.toml"))} `));
});

test("each command of the README in an archive is on the page", () => {
  const unsigned = unsignedOf(text(UNSIGNED));
  const on = blocks.flatMap((b) => b.body.split("\n"));
  for (const target of Object.keys(TARGETS)) {
    const said = readme(text(README), { target, version: VERSION, unsigned, repository: "roomler/hive" });
    const commands = [...said.matchAll(/^ {4}((?:\.[\\/])?hive(?:\.exe)? \S.*?)(?: {2,}.*)?$/gm)].map((m) => m[1]);
    assert.ok(commands.length >= 5, said);
    for (const command of commands) assert.ok(on.includes(command), `${target}: ${command}`);
    assert.ok(said.includes(`/blob/v${VERSION}/${PAGE}`), target);
  }
});

// The archive of this machine in the folder `dir`, with the list of the checksums of two archives, of
// which the person has the one alone.
const release = (dir, target) => {
  const name = nameOf(target, VERSION);
  const files = [
    { name: programOf(target), bytes: Buffer.from("a program"), mode: 0o755 },
    { name: "README.txt", bytes: Buffer.from("a text"), mode: 0o644 },
  ];
  const bytes = pack(target, files, 1_800_000_000);
  fs.writeFileSync(path.join(dir, name), bytes);
  fs.writeFileSync(path.join(dir, SUMS), sums([{ name, bytes }, { name: `hive-${VERSION}-another.zip`, bytes: Buffer.from("x") }]));
  return name;
};

test("the commands of the page check and unpack the archive on this system", (t) => {
  const system = { win32: "windows", darwin: "macos", linux: "linux" }[process.platform];
  const target = { windows: "x86_64-pc-windows-msvc", macos: "aarch64-apple-darwin", linux: `${process.arch === "arm64" ? "aarch64" : "x86_64"}-unknown-linux-gnu` }[system];
  if (!target) return t.skip("no system of a release");
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-page-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const name = release(dir, target);
  const run = (...steps) => {
    const script = [variables(block(`${system} get`)), ...steps.map((s) => block(`${system} ${s}`))].join("\n");
    const [shell, words] = system === "windows" ? ["powershell", ["-NoProfile", "-NonInteractive", "-Command", script]] : ["sh", ["-ec", script]];
    // The modules of another PowerShell, which a parent of that kind names, do not load in this one.
    const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => k.toUpperCase() !== "PSMODULEPATH"));
    const ran = spawnSync(shell, words, { cwd: dir, encoding: "utf8", env });
    assert.ifError(ran.error);
    return ran;
  };
  const whole = run("check", "unpack");
  assert.equal(whole.status, 0, whole.stderr);
  assert.match(whole.stdout, system === "windows" ? /^True\s*$/ : /: OK\s*$/);
  assert.deepEqual(fs.readdirSync(path.join(dir, `hive-${VERSION}`)).sort(), ["README.txt", programOf(target)].sort());
  // An archive that is not the one of the release does not pass.
  fs.appendFileSync(path.join(dir, name), "x");
  const changed = run("check");
  if (system === "windows") assert.match(changed.stdout, /^False\s*$/);
  else assert.notEqual(changed.status, 0, changed.stdout);
});
