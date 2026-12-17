// Usage: node tools/release/inspect.mjs <target>
//
// Holds the binary of a release, as `just release-build` left it, to what a release is, before it
// is packed. `just release-inspect` calls the script, and the release workflow calls that.
//
// - No feature of the tests: the tree of the features of the package `hive` for the target, as
//   cargo resolves it for the build of the release, holds no crate of the test kit and no feature
//   `testing` or `suite` of a crate of Hive. Those carry the simulated clock, the seeded source and
//   the suites of the contracts.
// - Linux: the binary asks for no version of glibc above 2.35, the floor of the release, which
//   Ubuntu 22.04 has.
// - Windows: the binary imports no runtime of Visual C++ (`VCRUNTIME*`, `MSVCP*`) and no part of
//   the universal C runtime (`api-ms-win-crt-*`): the C runtime is linked in, and the binary runs
//   on a Windows that has none installed.
// - macOS: the binary names 14.0 as the oldest version of macOS that it runs on, and its signature
//   is valid. The builds of phase 1 carry no signature of a publisher, but Apple silicon runs no
//   program without a signature at all, and the linker signs each build ad hoc. A step after the
//   link that changes the binary breaks that signature, and the system then kills the program.
//   Block B60 signs the binary between the build and this inspection, and the check holds its
//   signature as well.
//
// The tools are `cargo tree`, `llvm-readobj` of the component `llvm-tools` of the toolchain, which
// the release workflow installs, and `codesign` of macOS. Each check reads the text that its tool
// prints, so a test
// holds it to invented outputs of the tools. The script prints what each check found, and ends with
// 1 where any refuses the binary.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { MACOS_FLOOR, RELEASE, binaryOf, rootOf, systemOf, targetFolder } from "./build.mjs";

// The newest version of glibc that the binary may ask for.
export const GLIBC_FLOOR = [2, 35];
// The oldest version of macOS that the binary must name is the one that the build gives.
export { MACOS_FLOOR };

const pass = (check, says) => ({ check, ok: true, says });
const refuse = (check, says) => ({ check, ok: false, says });

// The features of the tests, by crate of Hive, and the crate of the test kit.
const TEST_FEATURES = ["testing", "suite"];
const TEST_KIT = "hive-testkit";

// The tree of `cargo tree -p hive --target <t> -e normal,build,features --prefix none`: a line for
// each package, `<name> v<version> ...`, and for each feature, `<name> feature "<feature>"`.
export function features(treeText) {
  const lines = treeText.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  if (!/^hive v\S+/.test(lines[0] ?? "")) return refuse("features", "the tree is not that of the package hive: its first line names another package, or none");
  const packages = new Set();
  const found = new Set();
  for (const line of lines) {
    const feature = /^(\S+) feature "([^"]+)"/.exec(line);
    const pkg = feature ? null : /^(\S+) v\S+/.exec(line);
    const name = feature?.[1] ?? pkg?.[1];
    if (!name) continue;
    packages.add(name);
    if (name === TEST_KIT) found.add(`the test kit, ${TEST_KIT}`);
    else if (feature && (name === "hive" || name.startsWith("hive-")) && TEST_FEATURES.includes(feature[2])) found.add(`the feature "${feature[2]}" of ${name}`);
  }
  if (found.size) return refuse("features", `the release holds what only the tests may have: ${[...found].join(", ")}. Build it with \`cargo build -p hive\`, and name such a feature under [dev-dependencies] alone`);
  return pass("features", `${packages.size} packages, and no feature of the tests among them`);
}

// The versions of the symbols that a binary of Linux asks for, as `llvm-readobj --version-info`
// prints them: the highest `GLIBC_<x>.<y>` may not stand above the floor.
export function glibcCeiling(symbolText) {
  let top = null;
  for (const m of symbolText.matchAll(/\bGLIBC_(\d+)\.(\d+)(?:\.(\d+))?\b/g)) {
    const v = [Number(m[1]), Number(m[2]), Number(m[3] ?? 0)];
    if (!top || v[0] > top[0] || (v[0] === top[0] && (v[1] > top[1] || (v[1] === top[1] && v[2] > top[2])))) top = v;
  }
  if (!top) return refuse("glibc", "the binary asks for no version of glibc: the text is not that of a binary built against glibc");
  const named = top[2] ? top.join(".") : `${top[0]}.${top[1]}`;
  const floor = GLIBC_FLOOR.join(".");
  if (top[0] > GLIBC_FLOOR[0] || (top[0] === GLIBC_FLOOR[0] && top[1] > GLIBC_FLOOR[1])) return refuse("glibc", `the binary asks for glibc ${named}, above the floor ${floor}: build it on Ubuntu 22.04, whose glibc is ${floor}`);
  return pass("glibc", `the binary asks for glibc ${named} at most, and the floor is ${floor}`);
}

// What a binary of Windows imports, as `llvm-readobj --coff-imports` prints it: a library of the C
// runtime is refused.
export function imports(peText) {
  const names = [...peText.matchAll(/^\s*Name: (\S+\.dll)\s*$/gim)].map((m) => m[1]);
  if (!names.length) return refuse("imports", "the binary imports no library: the text is not that of a program of Windows");
  const runtime = [...new Set(names.filter((n) => /^(vcruntime|msvcp|api-ms-win-crt-)/i.test(n)))];
  if (runtime.length) return refuse("imports", `the binary imports the C runtime, ${runtime.join(", ")}, which a Windows without Visual C++ lacks: build it with ${RELEASE.CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS}`);
  return pass("imports", `the binary imports ${new Set(names.map((n) => n.toLowerCase())).size} libraries of the system, and no C runtime`);
}

// The oldest version of macOS that a binary names, as `llvm-readobj --macho-version-min` prints it:
// a group `MinVersion` for each load command, with the command, its platform and its version.
export function minos(machoText) {
  const versions = [];
  for (const group of machoText.split(/^\s*MinVersion \{\s*$/m).slice(1)) {
    const cmd = /^\s*Cmd: (\S+)/m.exec(group)?.[1];
    const platform = /^\s*Platform: (\S+)/m.exec(group)?.[1];
    const version = /^\s*Version: (\S+)/m.exec(group)?.[1];
    if (version && ((cmd === "LC_BUILD_VERSION" && platform === "macos") || cmd === "LC_VERSION_MIN_MACOSX")) versions.push(version);
  }
  if (!versions.length) return refuse("minos", "the binary names no oldest version of macOS: the text is not that of a program of macOS");
  const other = versions.filter((v) => v !== MACOS_FLOOR);
  if (other.length) return refuse("minos", `the binary names macOS ${other.join(", ")} as the oldest that it runs on, where the release names ${MACOS_FLOOR}: build it with MACOSX_DEPLOYMENT_TARGET=${MACOS_FLOOR}`);
  return pass("minos", `the binary runs on macOS ${MACOS_FLOOR} and later`);
}

// The answer of `codesign --verify --strict --verbose=2` for a binary of macOS: the code that it
// ended with, and what it printed. Any code but 0 refuses the binary, with the words of codesign.
export function signature({ code, output }) {
  const said = output.trim().split(/\r?\n/).map((l) => l.trim()).filter(Boolean).join("; ");
  if (code === 0) return pass("signature", `the signature of the binary is valid${said ? `: ${said}` : ""}`);
  return refuse("signature", `codesign holds the signature of the binary invalid (code ${code}${said ? `: ${said}` : ""}): a step after the build changed the binary, and macOS would not run it`);
}

// The tool `llvm-readobj` of the toolchain, from the component `llvm-tools`.
function readobj(root) {
  const sysroot = execFileSync("rustc", ["--print", "sysroot"], { cwd: root, encoding: "utf8" }).trim();
  const host = /^host: (\S+)$/m.exec(execFileSync("rustc", ["-vV"], { cwd: root, encoding: "utf8" }))?.[1];
  const tool = path.join(sysroot, "lib", "rustlib", host ?? "", "bin", process.platform === "win32" ? "llvm-readobj.exe" : "llvm-readobj");
  if (!host || !fs.existsSync(tool)) throw new Error(`the toolchain has no llvm-readobj at ${tool}: rustup component add llvm-tools`);
  return tool;
}

// The text that a program prints, where it ends with 0. Another end is an error with its words.
function output(program, words, options) {
  const run = spawnSync(program, words, { encoding: "utf8", maxBuffer: 256 << 20, ...options });
  if (run.error) throw run.error;
  if (run.status !== 0) throw new Error(`${path.basename(program)} ${words.join(" ")} ended with ${run.status}: ${run.stderr.trim()}`);
  return run.stdout;
}

// The checks of one target, each with its finding.
export function inspect(root, target) {
  const system = systemOf(target);
  const env = { ...process.env, ...RELEASE };
  const found = [features(output("cargo", ["tree", "-p", "hive", "--locked", "--target", target, "-e", "normal,build,features", "--prefix", "none"], { cwd: root, env }))];
  const binary = binaryOf(targetFolder(root), target);
  if (!fs.existsSync(binary)) throw new Error(`there is no binary at ${binary}: build it first, with \`just release-build ${target}\``);
  const tool = readobj(root);
  if (system === "linux") found.push(glibcCeiling(output(tool, ["--version-info", binary])));
  if (system === "windows") found.push(imports(output(tool, ["--coff-imports", binary])));
  if (system === "macos") {
    found.push(minos(output(tool, ["--macho-version-min", binary])));
    const verified = spawnSync("codesign", ["--verify", "--strict", "--verbose=2", binary], { encoding: "utf8" });
    if (verified.error) throw verified.error;
    found.push(signature({ code: verified.status, output: `${verified.stdout}${verified.stderr}` }));
  }
  return found;
}

if (isMain(import.meta.url)) {
  const [target, ...rest] = process.argv.slice(2);
  try {
    if (!target || rest.length) throw new Error("the command takes one target");
    const found = inspect(rootOf(), target);
    for (const f of found) console.log(`${f.ok ? "pass" : "REFUSED"} ${f.check}: ${f.says}`);
    process.exit(found.every((f) => f.ok) ? 0 : 1);
  } catch (e) {
    console.error(`inspect: ${e.message}`);
    process.exit(1);
  }
}
