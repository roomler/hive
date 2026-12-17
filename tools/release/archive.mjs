// Usage: node tools/release/archive.mjs <target> <version>
//
// Packs the archive of a release for one target into dist/: `hive-<version>-<target>.zip` for
// Windows and `.tar.gz` for the others. It holds two files at its top and nothing else: the binary
// that `just release-build` left, `hive.exe` or `hive`, and `README.txt`, which is
// packaging/archive/README.txt with its placeholders filled for the target. `just release-archive`
// calls the script, and the release workflow calls that after the binary passed its inspection.
//
// The script writes the archive itself, so that one commit packs into the same bytes on any
// machine: each file bears the time of the commit and no owner but 0, the binary may be run and
// the README may only be read, and the files stand in one order. The gzip header names no time and
// Unix as its system; a zip names MS-DOS, whose attributes it leaves empty.
//
// The README says what an unsigned build meets on the system of the archive, in the words of
// packaging/archive/unsigned.md, which the notes of the release hold for every system.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { isMain } from "../ci/main.mjs";
import { binaryOf, committedAt, programOf, rootOf, systemOf, targetFolder } from "./build.mjs";
import { checked } from "./version.mjs";

// The two texts of packaging/archive, from the root of the repository.
export const README = "packaging/archive/README.txt";
export const UNSIGNED = "packaging/archive/unsigned.md";

// The name of the archive of a target.
export const nameOf = (target, version) => `hive-${version}-${target}.${systemOf(target) === "windows" ? "zip" : "tar.gz"}`;

// The files of the archive of a target, each where it comes from, from the root of the repository
// and the folder that cargo builds into, and its name at the top of the archive.
export function entries(target, version, folder = "target") {
  checked(version);
  return [
    { from: binaryOf(folder, target), to: programOf(target), mode: 0o755 },
    { from: README, to: "README.txt", mode: 0o644 },
  ];
}

// What the README names for each system.
const SYSTEMS = {
  linux: { bin: "~/.local/bin, or $XDG_BIN_HOME where it names a full path,", home: "~/.hive", run: "./hive" },
  windows: { bin: "%LOCALAPPDATA%\\Programs\\Hive\\bin", home: "%USERPROFILE%\\.hive", run: ".\\hive.exe" },
  macos: { bin: "~/.local/bin", home: "~/.hive", run: "./hive" },
};
const NAMES = { linux: "Linux", windows: "Windows", macos: "macOS" };
const MACHINES = {
  "x86_64-unknown-linux-gnu": "Linux on x86_64",
  "aarch64-unknown-linux-gnu": "Linux on aarch64",
  "x86_64-pc-windows-msvc": "Windows on x86_64",
  "aarch64-apple-darwin": "macOS on Apple silicon",
};

// What packaging/archive/unsigned.md says of each system: the text of its item, `- **<system>.**`,
// without the marks of Markdown for strong words, on one line.
export function unsignedOf(markdown) {
  const said = {};
  for (const [system, name] of Object.entries(NAMES)) {
    const m = new RegExp(`^- \\*\\*${name}\\.\\*\\* (.*(?:\\r?\\n {2}\\S.*)*)`, "m").exec(markdown);
    if (m) said[system] = m[1].split(/\r?\n/).map((l) => l.trim()).join(" ").replace(/\*\*/g, "");
  }
  return said;
}

// A text with its paragraphs filled to `width` columns. A line that starts with a space stands as
// it is, as a command does.
export function fill(text, width = 72) {
  const out = [];
  for (const block of text.split(/\n{2,}/)) {
    const lines = block.split("\n");
    if (lines.some((l) => l.startsWith(" "))) {
      out.push(block);
      continue;
    }
    const wrapped = [];
    let line = "";
    for (const word of lines.join(" ").split(/ +/).filter(Boolean)) {
      if (line && line.length + 1 + word.length > width) {
        wrapped.push(line);
        line = word;
      } else line = line ? `${line} ${word}` : word;
    }
    wrapped.push(line);
    out.push(wrapped.join("\n"));
  }
  return out.join("\n\n");
}

// The README of a target: the template with every placeholder filled, and its paragraphs filled.
// A placeholder that the template names and this does not know is refused, and so is a system of
// which the text of the unsigned builds says nothing.
export function readme(template, { target, version, unsigned, repository }) {
  const system = systemOf(target);
  if (!unsigned[system]) throw new Error(`${UNSIGNED} says nothing of ${NAMES[system]}`);
  const values = {
    ...SYSTEMS[system],
    version,
    system: MACHINES[target],
    program: programOf(target),
    archive: nameOf(target, version),
    repository,
    unsigned: `This build is not signed. ${unsigned[system]}`,
  };
  const text = template.replace(/\r\n/g, "\n").replace(/\{(\w+)\}/g, (all, name) => {
    if (!(name in values)) throw new Error(`${README} names the placeholder ${all}, which the script does not fill`);
    return values[name];
  });
  return `${fill(text.trimEnd())}\n`;
}

// The repository of the Cargo workspace, `<owner>/<name>`, from the line `repository` of its
// root manifest.
export function repositoryOf(manifest) {
  const m = /^repository\s*=\s*"https:\/\/github\.com\/([^/"]+\/[^/"]+?)(?:\.git)?\/?"\s*$/m.exec(manifest.replace(/\r\n/g, "\n"));
  if (!m) throw new Error("the root manifest names no repository on the forge");
  return m[1];
}

// ---- the two forms of an archive

const octal = (n, width) => `${n.toString(8).padStart(width, "0")}\0`;

// A tar archive in the form ustar of files, each its name, its bytes and its mode, all at `mtime`
// in seconds since 1970, with the owner 0.
export function tar(files, mtime) {
  const parts = [];
  for (const { name, bytes, mode } of files) {
    if (Buffer.byteLength(name) > 100) throw new Error(`the name ${name} is too long for a tar archive`);
    const h = Buffer.alloc(512);
    h.write(name, 0, "utf8");
    h.write(octal(mode, 7), 100, "ascii");
    h.write(octal(0, 7), 108, "ascii");
    h.write(octal(0, 7), 116, "ascii");
    h.write(octal(bytes.length, 11), 124, "ascii");
    h.write(octal(mtime, 11), 136, "ascii");
    h.fill(" ", 148, 156);
    h.write("0", 156, "ascii");
    h.write("ustar\0", 257, "ascii");
    h.write("00", 263, "ascii");
    h.write(`${octal(h.reduce((a, b) => a + b, 0), 6)} `, 148, "ascii");
    parts.push(h, bytes, Buffer.alloc((512 - (bytes.length % 512)) % 512));
  }
  parts.push(Buffer.alloc(1024));
  return Buffer.concat(parts);
}

// A tar archive packed with gzip. The header names no time, and Unix as the system that packed it,
// on every system.
export function tarGz(files, mtime) {
  const gz = zlib.gzipSync(tar(files, mtime), { level: 9 });
  gz[9] = 3;
  return gz;
}

// The time and the date of MS-DOS, as a zip archive holds them, for `mtime` in UTC.
const dosOf = (mtime) => {
  const d = new Date(mtime * 1000);
  if (d.getUTCFullYear() < 1980) throw new Error("a zip archive holds no time before 1980");
  return {
    time: (d.getUTCHours() << 11) | (d.getUTCMinutes() << 5) | (d.getUTCSeconds() >> 1),
    date: ((d.getUTCFullYear() - 1980) << 9) | ((d.getUTCMonth() + 1) << 5) | d.getUTCDate(),
  };
};

// A zip archive of files, each deflated, all at `mtime`.
export function zip(files, mtime) {
  const { time, date } = dosOf(mtime);
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const { name, bytes } of files) {
    const data = zlib.deflateRawSync(bytes, { level: 9 });
    const crc = zlib.crc32(bytes);
    const named = Buffer.from(name, "utf8");
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0, 6);
    local.writeUInt16LE(8, 8);
    local.writeUInt16LE(time, 10);
    local.writeUInt16LE(date, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(bytes.length, 22);
    local.writeUInt16LE(named.length, 26);
    local.writeUInt16LE(0, 28);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(time, 12);
    central.writeUInt16LE(date, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(bytes.length, 24);
    central.writeUInt16LE(named.length, 28);
    central.writeUInt32LE(offset, 42);
    locals.push(local, named, data);
    centrals.push(central, named);
    offset += local.length + named.length + data.length;
  }
  const directory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directory, end]);
}

// The archive of a target, of files and their time.
export const pack = (target, files, mtime) => (systemOf(target) === "windows" ? zip(files, mtime) : tarGz(files, mtime));

if (isMain(import.meta.url)) {
  const [target, version, ...rest] = process.argv.slice(2);
  try {
    if (!target || !version || rest.length) throw new Error("the command takes a target and a version");
    const root = rootOf();
    const read = (name) => fs.readFileSync(path.resolve(root, name));
    const files = entries(target, version, targetFolder(root)).map(({ from, to, mode }) => ({
      name: to,
      mode,
      bytes:
        from === README
          ? Buffer.from(readme(read(README).toString("utf8"), { target, version, unsigned: unsignedOf(read(UNSIGNED).toString("utf8")), repository: repositoryOf(read("Cargo.toml").toString("utf8")) }))
          : read(from),
    }));
    const out = path.join(root, "dist", nameOf(target, version));
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, pack(target, files, committedAt(root)));
    console.log(`${out}: ${files.map((f) => `${f.name} (${f.bytes.length} bytes)`).join(", ")}`);
  } catch (e) {
    console.error(`archive: ${e.message}`);
    process.exit(1);
  }
}
