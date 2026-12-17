// Usage: node tools/release/build.mjs <target>
//
// Builds the binary of a release for one target: `cargo build -p hive --release --locked --target
// <target>`, the package of the binary alone and never the whole Cargo workspace. Cargo turns a
// feature on for every crate of one build, and the test kit turns on the features of the tests of
// the crates that it uses, so a build of the workspace would carry them into the release.
// `just release-build` calls the script after the web UI is built, and the release workflow calls
// that.
//
// The settings of the release come through the environment of the build, so the root manifest
// stays as it is: thin LTO, one unit of code generation and no symbols; on Windows the C runtime
// linked in, so that the binary needs no runtime of Visual C++; on macOS the oldest version that
// the binary runs on. A setting of the person's environment for the flags of the compiler would
// take the place of those of the target, so the build drops it.
//
// The binary embeds the web UI from the `ui/dist` of the checkout, which the step before builds,
// and the build is refused where that folder holds no `index.html`: the build script of the binary
// passes over a missing folder, and the release would serve no web UI. The time of the build is
// the time of the commit that is built, never the time of the clock, so a build of one commit
// says one time wherever it runs: `hive doctor` holds the clock of the machine to it.
//
// The script ends with the code of cargo.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isMain } from "../ci/main.mjs";

// The targets of a release, each with its system.
export const TARGETS = {
  "x86_64-unknown-linux-gnu": "linux",
  "aarch64-unknown-linux-gnu": "linux",
  "x86_64-pc-windows-msvc": "windows",
  "aarch64-apple-darwin": "macos",
};

// The system of a target of a release. Another target is refused.
export function systemOf(target) {
  const system = TARGETS[target];
  if (!system) throw new Error(`${JSON.stringify(target)} is no target of a release: ${Object.keys(TARGETS).join(", ")}`);
  return system;
}

// The name of the file of the program on the system of a target.
export const programOf = (target) => (systemOf(target) === "windows" ? "hive.exe" : "hive");

// The oldest version of macOS that the binary runs on, as the compiler and the linker take it.
export const MACOS_FLOOR = "14.0";

// The settings of the release, as variables of the environment of cargo.
export const RELEASE = {
  CARGO_PROFILE_RELEASE_LTO: "thin",
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "1",
  CARGO_PROFILE_RELEASE_STRIP: "symbols",
  CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS: "-C target-feature=+crt-static",
  MACOSX_DEPLOYMENT_TARGET: MACOS_FLOOR,
};

// Variables that take the place of the flags of a target, where they are set.
export const DROPPED = ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"];

// The environment of the build: that of the process, without what takes the place of the flags of
// the target, with the settings of the release, the folder of the web UI and the time of the build.
export function environment(env, { ui, builtAt }) {
  const out = { ...env };
  for (const name of Object.keys(out)) if (DROPPED.includes(name.toUpperCase())) delete out[name];
  return { ...out, ...RELEASE, HIVE_UI_DIST: ui, HIVE_BUILT_AT: String(builtAt) };
}

// The words of cargo, for a target of a release.
export function command(target) {
  systemOf(target);
  return ["build", "-p", "hive", "--release", "--locked", "--target", target];
}

// The folder of the web UI that the build embeds, where it holds an `index.html`. A folder without
// one is refused.
export function uiOf(root) {
  const dist = path.join(root, "ui", "dist");
  if (!fs.existsSync(path.join(dist, "index.html"))) throw new Error(`${dist} holds no index.html: build the web UI first, with \`just ui\``);
  return dist;
}

// The time of the commit of the checkout, in seconds since 1970.
export function committedAt(root) {
  const text = execFileSync("git", ["log", "-1", "--format=%ct", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
  if (!/^\d+$/.test(text)) throw new Error(`git gives no time of the commit: ${JSON.stringify(text)}`);
  return Number(text);
}

// The folder that cargo builds into, as cargo itself says it.
export function targetFolder(root) {
  const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps", "--offline"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }));
  return meta.target_directory;
}

// The binary that the build of a target writes.
export const binaryOf = (folder, target) => path.join(folder, target, "release", programOf(target));

export const rootOf = () => fileURLToPath(new URL("../../", import.meta.url));

if (isMain(import.meta.url)) {
  const [target, ...rest] = process.argv.slice(2);
  try {
    if (!target || rest.length) throw new Error("the command takes one target");
    systemOf(target);
    const root = rootOf();
    const ui = uiOf(root);
    const builtAt = committedAt(root);
    const env = environment(process.env, { ui, builtAt });
    // What is printed is read from the checkout, never from the environment of the process.
    console.log(`Building the binary for ${target}, at the time of its commit ${builtAt}, with the web UI of ${ui}:`);
    for (const name of Object.keys(RELEASE)) console.log(`  ${name}=${RELEASE[name]}`);
    console.log(`  cargo ${command(target).join(" ")}`);
    const run = spawnSync("cargo", command(target), { cwd: root, env, stdio: "inherit" });
    if (run.error) throw run.error;
    process.exit(run.status ?? 1);
  } catch (e) {
    console.error(`build: ${e.message}`);
    process.exit(1);
  }
}
