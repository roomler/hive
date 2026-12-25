import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import zlib from "node:zlib";
import { TARGETS } from "./build.mjs";
import { README, UNSIGNED, entries, fill, nameOf, pack, readme, repositoryOf, unsignedOf } from "./archive.mjs";

const root = new URL("../../", import.meta.url);
const text = (name) => fs.readFileSync(new URL(name, root), "utf8");
const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-release-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};

// The time of an invented commit, 2029-12-31 23:59:58 UTC.
const AT = 1893455998;

// The files of a tar archive, as its headers give them.
function untar(bytes) {
  const files = [];
  for (let at = 0; at + 512 <= bytes.length; ) {
    const h = bytes.subarray(at, at + 512);
    if (h.every((b) => b === 0)) break;
    const field = (from, length) => h.subarray(from, from + length).toString("ascii").replace(/\0.*$/s, "");
    const sum = [...h].reduce((a, b, i) => a + (i >= 148 && i < 156 ? 32 : b), 0);
    assert.equal(parseInt(field(148, 8), 8), sum, "the checksum of the header");
    assert.equal(field(257, 6), "ustar");
    const size = parseInt(field(124, 12), 8);
    files.push({ name: field(0, 100), mode: parseInt(field(100, 8), 8), uid: parseInt(field(108, 8), 8), gid: parseInt(field(116, 8), 8), mtime: parseInt(field(136, 12), 8), type: field(156, 1), bytes: bytes.subarray(at + 512, at + 512 + size) });
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return files;
}

// The files of a zip archive, as its central directory gives them.
function unzip(bytes) {
  const end = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  const count = bytes.readUInt16LE(end + 10);
  let at = bytes.readUInt32LE(end + 16);
  const files = [];
  for (let i = 0; i < count; i++) {
    assert.equal(bytes.readUInt32LE(at), 0x02014b50);
    const nameLength = bytes.readUInt16LE(at + 28);
    const name = bytes.subarray(at + 46, at + 46 + nameLength).toString("utf8");
    const local = bytes.readUInt32LE(at + 42);
    assert.equal(bytes.readUInt32LE(local), 0x04034b50);
    const start = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    const data = zlib.inflateRawSync(bytes.subarray(start, start + bytes.readUInt32LE(at + 20)));
    assert.equal(zlib.crc32(data), bytes.readUInt32LE(at + 16), name);
    files.push({ name, time: bytes.readUInt16LE(at + 12), date: bytes.readUInt16LE(at + 14), made: bytes.readUInt16LE(at + 4), bytes: data });
    at += 46 + nameLength + bytes.readUInt16LE(at + 30) + bytes.readUInt16LE(at + 32);
  }
  return files;
}

const filesOf = (target) => {
  const binary = Buffer.from(`an invented binary for ${target}\n`.repeat(100));
  return entries(target, "0.1.0-rc.1").map(({ to, mode }) => ({ name: to, mode, bytes: to === "README.txt" ? Buffer.from("an invented README\n") : binary }));
};

test("the binary and README are at the top", () => {
  assert.deepEqual(entries("x86_64-pc-windows-msvc", "0.1.0", path.join("t")), [
    { from: path.join("t", "x86_64-pc-windows-msvc", "release", "hive.exe"), to: "hive.exe", mode: 0o755 },
    { from: README, to: "README.txt", mode: 0o644 },
  ]);
  assert.throws(() => entries("x86_64-pc-windows-msvc", "v0.1.0"), /is no tag of a release/);
  for (const target of ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin"]) {
    const files = filesOf(target);
    const packed = pack(target, files, AT);
    assert.equal(nameOf(target, "0.1.0-rc.1"), `hive-0.1.0-rc.1-${target}.tar.gz`);
    const read = untar(zlib.gunzipSync(packed));
    assert.deepEqual(read.map((f) => [f.name, f.mode, f.uid, f.gid, f.mtime, f.type]), [["hive", 0o755, 0, 0, AT, "0"], ["README.txt", 0o644, 0, 0, AT, "0"]]);
    assert.deepEqual(read.map((f) => f.bytes), files.map((f) => f.bytes));
  }
  const target = "x86_64-pc-windows-msvc";
  const files = filesOf(target);
  assert.equal(nameOf(target, "0.1.0-rc.1"), "hive-0.1.0-rc.1-x86_64-pc-windows-msvc.zip");
  const read = unzip(pack(target, files, AT));
  // 2029-12-31 23:59:58 in the time and the date of MS-DOS.
  assert.deepEqual(read.map((f) => [f.name, f.time, f.date, f.made]), [["hive.exe", (23 << 11) | (59 << 5) | 29, (49 << 9) | (12 << 5) | 31, 20], ["README.txt", (23 << 11) | (59 << 5) | 29, (49 << 9) | (12 << 5) | 31, 20]]);
  assert.deepEqual(read.map((f) => f.bytes), files.map((f) => f.bytes));
});

test("the archive is the same bytes wherever and whenever it is packed", () => {
  for (const target of Object.keys(TARGETS)) assert.deepEqual(pack(target, filesOf(target), AT), pack(target, filesOf(target), AT), target);
  const gz = pack("x86_64-unknown-linux-gnu", filesOf("x86_64-unknown-linux-gnu"), AT);
  assert.deepEqual([...gz.subarray(4, 8)], [0, 0, 0, 0], "the gzip header names no time");
  assert.equal(gz[9], 3, "and Unix as its system");
  assert.notDeepEqual(pack("aarch64-apple-darwin", filesOf("aarch64-apple-darwin"), AT + 2), pack("aarch64-apple-darwin", filesOf("aarch64-apple-darwin"), AT));
});

test("a tar of the system reads the archive", (t) => {
  const version = spawnSync("tar", ["--version"], { encoding: "utf8" });
  if (version.error || version.status !== 0) return t.skip("no tar on this machine");
  const dir = scratch(t);
  const list = (name, bytes) => {
    fs.writeFileSync(path.join(dir, name), bytes);
    const run = spawnSync("tar", ["-tvf", name], { cwd: dir, encoding: "utf8" });
    assert.equal(run.status, 0, run.stderr);
    return run.stdout.trim().split(/\r?\n/).map((l) => l.split(/\s+/).at(-1));
  };
  assert.deepEqual(list("a.tar.gz", pack("x86_64-unknown-linux-gnu", filesOf("x86_64-unknown-linux-gnu"), AT)), ["hive", "README.txt"]);
  // bsdtar reads a zip as well, GNU tar does not.
  if (/bsdtar/.test(version.stdout)) assert.deepEqual(list("a.zip", pack("x86_64-pc-windows-msvc", filesOf("x86_64-pc-windows-msvc"), AT)), ["hive.exe", "README.txt"]);
});

test("README placeholders are all filled", () => {
  const template = text(README);
  const unsigned = unsignedOf(text(UNSIGNED));
  const repository = repositoryOf(text("Cargo.toml"));
  assert.equal(repository, "roomler/hive");
  const want = {
    "x86_64-unknown-linux-gnu": ["Hive 0.1.0-rc.1 for Linux on x86_64", "    ./hive setup", "~/.local/bin, or $XDG_BIN_HOME where it names a full path, and", "keeps your home, ~/.hive", "This build is not signed. The system says nothing of that. Check the archive"],
    "aarch64-unknown-linux-gnu": ["Hive 0.1.0-rc.1 for Linux on aarch64", "    ./hive setup"],
    "x86_64-pc-windows-msvc": ["Hive 0.1.0-rc.1 for Windows on x86_64", "one program, hive.exe,", "    .\\hive.exe setup", "%LOCALAPPDATA%\\Programs\\Hive\\bin", "keeps your home, %USERPROFILE%\\.hive", "This build is not signed. A browser may warn"],
    "aarch64-apple-darwin": ["Hive 0.1.0-rc.1 for macOS on Apple silicon", "    ./hive setup", "copies the program to ~/.local/bin and", "This build is not signed. Gatekeeper refuses"],
  };
  for (const [target, lines] of Object.entries(want)) {
    const said = readme(template, { target, version: "0.1.0-rc.1", unsigned, repository });
    assert.doesNotMatch(said, /\{\w+\}/, target);
    assert.ok(said.includes(`    gh attestation verify ${nameOf(target, "0.1.0-rc.1")} --repo roomler/hive --signer-workflow roomler/hive/.github/workflows/release.yml --source-ref refs/tags/v0.1.0-rc.1\n`), target);
    // The words of each line, wherever the filling breaks them.
    const flat = said.replace(/\s+/g, " ");
    for (const line of lines) assert.ok(flat.includes(line.replace(/\s+/g, " ")), `${target}: ${line}\n${said}`);
    // A paragraph is filled to 72 columns, and a command stands as it is.
    for (const line of said.split("\n")) if (!line.startsWith(" ")) assert.ok(line.length <= 72 || !line.includes(" "), `${target}: ${line}`);
    assert.ok(said.endsWith(".\n") || said.endsWith("--source-ref refs/tags/v0.1.0-rc.1\n"), target);
    assert.doesNotMatch(said, /\*\*|\r/, target);
  }
  // A placeholder that the script does not know is refused, and so is a system without a text.
  assert.throws(() => readme(`${template}{signed}\n`, { target: "aarch64-apple-darwin", version: "0.1.0", unsigned, repository }), /names the placeholder \{signed\}/);
  assert.throws(() => readme(template, { target: "aarch64-apple-darwin", version: "0.1.0", unsigned: { linux: "x" }, repository }), /says nothing of macOS/);
});

test("a paragraph is filled and a command stands as it is", () => {
  assert.equal(fill("one two three four five six", 9), "one two\nthree\nfour five\nsix");
  assert.equal(fill("a\nb\n\n    keep   this line as it is\n\nc", 72), "a b\n\n    keep   this line as it is\n\nc");
  assert.equal(fill("averyveryverylongword x", 5), "averyveryverylongword\nx");
});

test("the repository is read from the root manifest", () => {
  assert.equal(repositoryOf('[workspace.package]\nrepository = "https://github.com/someone/thing"\n'), "someone/thing");
  assert.equal(repositoryOf('repository = "https://github.com/someone/thing.git"\r\n'), "someone/thing");
  assert.throws(() => repositoryOf('repository = "https://example.invalid/thing"\n'), /names no repository on the forge/);
});
