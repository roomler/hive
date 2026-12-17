// Usage: node tools/release/sums.mjs <folder>
//
// Writes SHA256SUMS into a folder: the SHA-256 of every archive of a release at the top of the
// folder, `hive-<version>-<target>.tar.gz` or `.zip`, one line each in the order of their names, in
// the form that `sha256sum --check` and `shasum -a 256 --check` read: the digest in small hex
// letters, two spaces and the name. Nothing else in the folder is summed. `just release-sums` calls
// the script, and the release workflow calls that, before it attests the provenance of the same
// archives from this file. A folder that holds no archive is refused, so that a release never
// ships an empty list.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";

// The name of the file, and the names of the archives that it lists.
export const SUMS = "SHA256SUMS";
export const ARCHIVE = /^hive-[0-9A-Za-z._-]+\.(tar\.gz|zip)$/;

// The text of the file for archives, each a name and its bytes.
export function sums(archives) {
  if (!archives.length) throw new Error("there is no archive to sum");
  return archives
    .map(({ name, bytes }) => {
      if (!ARCHIVE.test(name)) throw new Error(`${JSON.stringify(name)} is no archive of a release`);
      return [name, crypto.createHash("sha256").update(bytes).digest("hex")];
    })
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([name, hex]) => `${hex}  ${name}\n`)
    .join("");
}

// The archives at the top of a folder.
export const archivesIn = (folder) =>
  fs
    .readdirSync(folder, { withFileTypes: true })
    .filter((e) => e.isFile() && ARCHIVE.test(e.name))
    .map((e) => ({ name: e.name, bytes: fs.readFileSync(path.join(folder, e.name)) }));

if (isMain(import.meta.url)) {
  const [folder, ...rest] = process.argv.slice(2);
  try {
    if (!folder || rest.length) throw new Error("the command takes one folder");
    const text = sums(archivesIn(folder));
    fs.writeFileSync(path.join(folder, SUMS), text);
    process.stdout.write(`${path.join(folder, SUMS)}:\n${text}`);
  } catch (e) {
    console.error(`sums: ${e.message}`);
    process.exit(1);
  }
}
