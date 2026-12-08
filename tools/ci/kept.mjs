// Usage: node tools/ci/kept.mjs
//
// Says the first part of the name of a build that is kept between runs, and writes it where the
// later jobs of the workflow read it ($GITHUB_OUTPUT):
//   prefix   v0-rust-profiles-5fdde119
//
// The action that keeps a build names it by the first part and the shared part of the name, the
// system, the toolchain, the variables of the environment that cargo and the compiler read,
// `.cargo/config.toml`, `rust-toolchain.toml`, the lock file and the manifests of the crates of the
// Cargo workspace. The root manifest is left out, because it is no crate. The action sees a setting
// of a build profile of cargo that is given as a variable, as ci.yml gives one, but not cargo's
// build profiles in the root manifest, which say how every dependency is built. A change of those
// alone therefore restored the old build as a whole one, built every dependency anew in every run
// and kept nothing, until the lock file next moved. So the first part of the name carries them:
// a hash of the tables `[profile.*]` of the root manifest, each line as it is written, without the
// comment lines and the empty ones. A change of a build profile of cargo then starts the kept
// builds anew by itself, in every job that keeps one.
//
// Whatever else changes how the dependencies are built and is not in the name leaves an old build
// under the name: the features of a dependency and the line `resolver` in the root manifest, the
// words that tools/ci/cover.mjs gives cargo, the flags of the recipes that build, and a new version
// of cargo-llvm-cov. The change that brings it raises `KEPT` below. A change of B02 does so in the
// same change, and a change of another block cannot touch this script, so a change of B02 follows
// it. docs/testing.md says it in full, under "What names a kept build".
//
// The script fails where it cannot read the manifest. A step that keeps a build under a name that
// is empty would fall back on the name that the action gives by itself, and no run would say so.
import crypto from "node:crypto";
import fs from "node:fs";
import { isMain } from "./main.mjs";

// The number at the start of the name. Raising it starts every kept build anew, for a change that
// the name does not see. The header above names those changes.
export const KEPT = "v0";

// A line that is a whole header of a table, `[name]` or `[[name]]`, with nothing after it but a
// comment. A line of a value that opens with `[` is none.
const HEADER = /^(\[[^[\]]*\]|\[\[[^[\]]*\]\])\s*(#.*)?$/;

// Cargo's build profiles in a manifest: the lines of its tables `[profile.*]`, trimmed, without
// comment lines and empty ones. The table `[profile]` itself and a key that begins with `profile.`
// are read as well. Where every value stands on one line, the reading errs to the side of a line
// too many, such as a comment after a value or a key `profile.x` under another table. That only
// starts the kept builds anew once more than needed, where a line too few would leave an old build
// under the name. A value over several lines can be read short. So a test refuses two kinds of line
// in this repository's root manifest: a line that the script reads and that opens a value without
// closing it, and a line that names a build profile of cargo and is not read.
export function profilesOf(manifest) {
  const lines = [];
  let inside = false;
  for (const raw of manifest.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trim();
    if (HEADER.test(line)) inside = /^\[\[?\s*profile\s*[.\]]/.test(line);
    if ((inside || /^profile\s*\./.test(line)) && line !== "" && !line.startsWith("#")) lines.push(line);
  }
  return lines;
}

// The first part of the name of a kept build, for the text of the root manifest.
export const prefixOf = (manifest) => `${KEPT}-rust-profiles-${crypto.createHash("sha256").update(profilesOf(manifest).join("\n")).digest("hex").slice(0, 8)}`;

if (isMain(import.meta.url)) {
  const manifest = fs.readFileSync(new URL("../../Cargo.toml", import.meta.url), "utf8");
  const prefix = prefixOf(manifest);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `prefix=${prefix}\n`);
  const profiles = profilesOf(manifest);
  console.log(`The builds that are kept between runs are named ${prefix}, by cargo's build profiles in the root manifest${profiles.length ? ":" : ", which holds none."}`);
  // Each line as a JSON string, so that no text of the manifest starts a line of the log, where the
  // runner would read it as a command.
  for (const line of profiles) console.log(`  ${JSON.stringify(line)}`);
}
