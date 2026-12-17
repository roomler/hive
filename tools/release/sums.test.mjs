import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { archivesIn, sums } from "./sums.mjs";

const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-release-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};

test("each line is the digest, two spaces and the name, as sha256sum reads it", () => {
  // The digests of the empty text and of "abc", as the standard gives them.
  assert.equal(
    sums([
      { name: "hive-0.1.0-x86_64-unknown-linux-gnu.tar.gz", bytes: Buffer.from("abc") },
      { name: "hive-0.1.0-x86_64-pc-windows-msvc.zip", bytes: Buffer.alloc(0) },
    ]),
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  hive-0.1.0-x86_64-pc-windows-msvc.zip\n" +
      "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  hive-0.1.0-x86_64-unknown-linux-gnu.tar.gz\n",
  );
});

test("only the archives at the top of the folder are summed, in the order of their names", (t) => {
  const dir = scratch(t);
  for (const name of ["hive-0.1.0-rc.1-aarch64-apple-darwin.tar.gz", "hive-0.1.0-rc.1-x86_64-pc-windows-msvc.zip", "hive-0.1.0-rc.1-aarch64-unknown-linux-gnu.tar.gz", "notes.md", "SHA256SUMS", "hive.exe", "release-check.json"]) fs.writeFileSync(path.join(dir, name), name);
  fs.mkdirSync(path.join(dir, "checks", "hive-0.1.0-rc.1-x86_64-unknown-linux-gnu.tar.gz"), { recursive: true });
  fs.writeFileSync(path.join(dir, "checks", "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz"), "older");
  const text = sums(archivesIn(dir));
  assert.deepEqual(
    text.split("\n").filter(Boolean).map((l) => l.replace(/^[0-9a-f]{64} {2}/, "")),
    ["hive-0.1.0-rc.1-aarch64-apple-darwin.tar.gz", "hive-0.1.0-rc.1-aarch64-unknown-linux-gnu.tar.gz", "hive-0.1.0-rc.1-x86_64-pc-windows-msvc.zip"],
  );
});

test("a folder without an archive is refused", (t) => {
  const dir = scratch(t);
  assert.throws(() => sums(archivesIn(dir)), /there is no archive to sum/);
  fs.writeFileSync(path.join(dir, "notes.md"), "");
  assert.throws(() => sums(archivesIn(dir)), /there is no archive to sum/);
  assert.throws(() => sums([{ name: "hive 0.1.0.zip", bytes: Buffer.alloc(0) }]), /is no archive of a release/);
});
