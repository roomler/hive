// Usage: node tools/release/notes.mjs <file> [<tag>]
//
// Writes the notes of a release into a file. They hold the way to the page that says how to install
// it, docs/install.md as the tag holds it, what an unsigned build meets on each
// system, packaging/archive/unsigned.md, for every release of phase 1, and then the changes that
// landed since the tag before, grouped by the block that each was made in the name of.
//
// A change lands on the main branch as one commit, whose title ends with the number of its pull
// request, `(#302)`, and whose message holds the line `Block: B22`. The notes list the titles of
// the commits from the tag before to the one that is released, in the order in which they landed,
// under the block of each, headed by the title of the block and the number of its ticket, which
// the plan gives. A commit without such a line stands under "Other". Merges are passed over.
//
// The tag and the tag before come as tools/release/version.mjs says them: from the command line,
// or from the run of the workflow. `just release-notes` calls the script, and the release workflow
// calls that.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { load } from "../../plan/lib.mjs";
import { UNSIGNED, repositoryOf } from "./archive.mjs";
import { rootOf } from "./build.mjs";
import { DEV, of, tagOfRun, tagsOf } from "./version.mjs";

// The commits of `git log -z --format=%s%n%b`, each its title and the block of its message, in the
// order of the log. A message names its block in a line `Block: B<nn>`, and the last such line
// counts.
export function commits(logText) {
  return logText
    .split("\0")
    .map((entry) => entry.replace(/\r\n/g, "\n").replace(/^\n+/, ""))
    .filter((entry) => entry.trim())
    .map((entry) => {
      const [subject, ...body] = entry.split("\n");
      const blocks = [...body.join("\n").matchAll(/^Block: (B\d{2})\s*$/gm)];
      return { subject: subject.trim(), block: blocks.at(-1)?.[1] ?? null };
    });
}

// The page that says how to install a release, from the root of the repository.
export const PAGE = "docs/install.md";

// How a person installs the version: the first command, and the page as the tag of the version holds
// it, or as the main branch does for a build that is no release and has no tag.
export const install = (repository, version) =>
  `## Install\n\nDownload the archive of your system below, check it against \`SHA256SUMS\`, unpack it into a folder of its own and run \`./hive setup\` there, or \`.\\hive.exe setup\` on Windows. An upgrade is the same. [The page of the install](https://github.com/${repository}/blob/${version === DEV ? "main" : `v${version}`}/${PAGE}) holds the commands of each system, the first look and the way out.`;

// The notes of a release: its version, how to install it where the repository is named, the text of the unsigned builds where there is one, with
// the repository and the version filled in, and the titles of the commits grouped by block in the order of the
// blocks, "Other" last. `tickets` gives the number of the ticket of a block, and `titles` its title.
export function notes({ log, tickets, titles, unsigned, version, before = "", repository = "" }) {
  const out = [version === DEV ? `Hive ${version}, a build of a branch that is no release.` : `Hive ${version}${/-rc\.\d+$/.test(version) ? `, a candidate for ${version.replace(/-rc\.\d+$/, "")}` : ""}.`];
  if (repository) out.push(install(repository, version));
  if (unsigned) out.push(unsigned.replace(/\r\n/g, "\n").trim().replace(/\{repository\}/g, repository).replace(/\{version\}/g, version));
  const groups = new Map();
  for (const c of commits(log)) {
    const key = c.block ?? "Other";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(c.subject);
  }
  const order = [...groups.keys()].filter((k) => k !== "Other").sort();
  if (groups.has("Other")) order.push("Other");
  out.push(before ? `## What changed since ${before}` : "## What changed");
  if (!order.length) out.push("Nothing.");
  for (const key of order) {
    const head = key === "Other" ? "Other" : `${key}${titles[key] ? ` · ${titles[key]}` : ""}${tickets[key] ? ` (#${tickets[key]})` : ""}`;
    out.push(`### ${head}`, groups.get(key).map((s) => `- ${s}`).join("\n"));
  }
  return `${out.join("\n\n")}\n`;
}

// The titles and the numbers of the tickets of the blocks, as the plan holds them.
export function blocksOf(root) {
  const titles = Object.fromEntries(load().blocks.map((b) => [b.id, b.title]));
  const numbers = JSON.parse(fs.readFileSync(path.join(root, "plan", "tickets.json"), "utf8")).tickets;
  const tickets = Object.fromEntries(Object.entries(numbers).map(([id, t]) => [id, t.number]));
  return { titles, tickets };
}

// The text of the unsigned builds, which every release of phase 1 holds. Block B60 takes it out
// when the builds are signed.
export const unsignedText = (root) => fs.readFileSync(path.join(root, UNSIGNED), "utf8");

if (isMain(import.meta.url)) {
  const [file, tag, ...rest] = process.argv.slice(2);
  try {
    if (!file || rest.length) throw new Error("the command takes a file and a tag");
    const root = rootOf();
    const found = of(tag ?? tagOfRun(process.env), tagsOf(root));
    const range = found.before ? [`${found.before}..HEAD`] : ["HEAD"];
    const log = execFileSync("git", ["log", "-z", "--reverse", "--no-merges", "--format=%s%n%b", ...range], { cwd: root, encoding: "utf8", maxBuffer: 256 << 20 });
    const text = notes({ log, ...blocksOf(root), unsigned: unsignedText(root), version: found.version, before: found.before, repository: repositoryOf(fs.readFileSync(path.join(root, "Cargo.toml"), "utf8")) });
    fs.mkdirSync(path.dirname(path.resolve(file)), { recursive: true });
    fs.writeFileSync(file, text);
    console.log(`The notes of ${found.version} are in ${file}: ${commits(log).length} changes since ${found.before || "the first commit"}.`);
  } catch (e) {
    console.error(`notes: ${e.message}`);
    process.exit(1);
  }
}
