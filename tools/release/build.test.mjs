import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { DROPPED, MACOS_FLOOR, RELEASE, TARGETS, binaryOf, command, committedAt, environment, programOf, systemOf, uiOf } from "./build.mjs";

const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-release-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};

test("the release is built from the package of the binary alone", () => {
  for (const target of Object.keys(TARGETS)) {
    const words = command(target);
    assert.deepEqual(words, ["build", "-p", "hive", "--release", "--locked", "--target", target]);
    assert.ok(!words.includes("--workspace") && !words.includes("--all-targets") && !words.some((w) => w.startsWith("--features")), words.join(" "));
  }
});

test("the targets of a release and their systems", () => {
  assert.deepEqual(Object.keys(TARGETS).map((t) => [t, systemOf(t), programOf(t)]), [
    ["x86_64-unknown-linux-gnu", "linux", "hive"],
    ["aarch64-unknown-linux-gnu", "linux", "hive"],
    ["x86_64-pc-windows-msvc", "windows", "hive.exe"],
    ["aarch64-apple-darwin", "macos", "hive"],
  ]);
  for (const target of ["x86_64-unknown-linux-musl", "x86_64-apple-darwin", "aarch64-pc-windows-msvc", "", "x86_64-pc-windows-msvc; echo"]) {
    assert.throws(() => systemOf(target), /is no target of a release/, target);
    assert.throws(() => command(target), /is no target of a release/, target);
  }
  assert.equal(binaryOf(path.join("t"), "x86_64-pc-windows-msvc"), path.join("t", "x86_64-pc-windows-msvc", "release", "hive.exe"));
});

test("the settings of the release come through the environment, and flags of the person do not reach the build", () => {
  const env = environment({ PATH: "p", RUSTFLAGS: "-C opt-level=0", CARGO_ENCODED_RUSTFLAGS: "x", rustflags: "y", CARGO_PROFILE_RELEASE_LTO: "off", HIVE_UI_DIST: "elsewhere", HIVE_BUILT_AT: "1" }, { ui: path.join("r", "ui", "dist"), builtAt: 1893456000 });
  assert.deepEqual(env, {
    PATH: "p",
    CARGO_PROFILE_RELEASE_LTO: "thin",
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "1",
    CARGO_PROFILE_RELEASE_STRIP: "symbols",
    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS: "-C target-feature=+crt-static",
    MACOSX_DEPLOYMENT_TARGET: "14.0",
    HIVE_UI_DIST: path.join("r", "ui", "dist"),
    HIVE_BUILT_AT: "1893456000",
  });
  assert.deepEqual(DROPPED, ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"]);
  assert.equal(RELEASE.MACOSX_DEPLOYMENT_TARGET, MACOS_FLOOR);
});

test("a build without the web UI is refused", (t) => {
  const root = scratch(t);
  assert.throws(() => uiOf(root), /holds no index\.html: build the web UI first/);
  fs.mkdirSync(path.join(root, "ui", "dist", "assets"), { recursive: true });
  assert.throws(() => uiOf(root), /holds no index\.html/);
  fs.writeFileSync(path.join(root, "ui", "dist", "index.html"), "<!doctype html>\n");
  assert.equal(uiOf(root), path.join(root, "ui", "dist"));
});

test("the time of the build is the time of the commit, not of the clock", (t) => {
  const root = scratch(t);
  const env = { ...process.env, GIT_AUTHOR_DATE: "2029-12-31T23:59:58Z", GIT_COMMITTER_DATE: "2029-12-31T23:59:58Z" };
  const git = (...words) => execFileSync("git", ["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=", ...words], { cwd: root, env, stdio: ["ignore", "pipe", "pipe"] });
  git("init", "-q");
  git("commit", "-q", "--allow-empty", "-m", "one");
  assert.equal(committedAt(root), 1893455998);
});
