import assert from "node:assert/strict";
import { test } from "node:test";
import { blocksOf, commits, install, notes, unsignedText } from "./notes.mjs";
import { unsignedOf } from "./archive.mjs";
import { rootOf } from "./build.mjs";
import { DEV } from "./version.mjs";

// An invented log, as `git log -z --reverse --no-merges --format=%s%n%b` prints it: each commit its
// title, its message and a NUL.
const LOG = [
  "The store keeps its events (#201)\nThe body of the change.\n\nBlock: B08\n\nCo-authored-by: Someone <someone@example.invalid>\n",
  "The map gives a block its folder (#202)\nContract change #200.\n\nBlock: B01\n",
  "The store reads its events back (#203)\nBlock: B08\n",
  "A first commit without a block\n\n",
  "The release has its workflow (#204)\nA line that names Block: B99 in the middle counts for nothing.\n\nBlock: B22\n",
].join("\0");

const TITLES = { B01: "Plan, ownership map and scaffold", B08: "Event store on SQLite (hive-store)", B22: "Release v0: builds, per-user install, `hive doctor`" };
const TICKETS = { B01: 1, B08: 8, B22: 22 };
const UNSIGNED = "## This release is not signed\n\nCheck it with `gh attestation verify <archive> --repo {repository} --source-ref refs/tags/v{version}`.\n";

test("the commits of the log, each with the block of its message", () => {
  assert.deepEqual(commits(LOG), [
    { subject: "The store keeps its events (#201)", block: "B08" },
    { subject: "The map gives a block its folder (#202)", block: "B01" },
    { subject: "The store reads its events back (#203)", block: "B08" },
    { subject: "A first commit without a block", block: null },
    { subject: "The release has its workflow (#204)", block: "B22" },
  ]);
  assert.deepEqual(commits(LOG.replace(/\n/g, "\r\n")), commits(LOG));
  assert.deepEqual(commits(""), []);
});

test("groups the subjects by block with the ticket's title", () => {
  const said = notes({ log: LOG, tickets: TICKETS, titles: TITLES, unsigned: null, version: "0.1.0", before: "v0.1.0-rc.2" });
  assert.equal(
    said,
    [
      "Hive 0.1.0.",
      "## What changed since v0.1.0-rc.2",
      "### B01 · Plan, ownership map and scaffold (#1)",
      "- The map gives a block its folder (#202)",
      "### B08 · Event store on SQLite (hive-store) (#8)",
      "- The store keeps its events (#201)\n- The store reads its events back (#203)",
      "### B22 · Release v0: builds, per-user install, `hive doctor` (#22)",
      "- The release has its workflow (#204)",
      "### Other",
      "- A first commit without a block",
    ].join("\n\n") + "\n",
  );
  // A candidate says what it is a candidate for, and a first release has no tag before it.
  const first = notes({ log: "", tickets: TICKETS, titles: TITLES, unsigned: null, version: "0.1.0-rc.1" });
  assert.equal(first, "Hive 0.1.0-rc.1, a candidate for 0.1.0.\n\n## What changed\n\nNothing.\n");
  // A block that the plan does not name stands under its id alone.
  assert.match(notes({ log: "A change (#9)\nBlock: B42\n", tickets: {}, titles: {}, unsigned: null, version: "0.1.0" }), /^### B42\n\n- A change \(#9\)$/m);
});

test('a change without a Block line goes under "Other"', () => {
  const said = notes({ log: "Only this (#7)\nNo line of a block.\n\0And this\n", tickets: TICKETS, titles: TITLES, unsigned: null, version: "0.2.0" });
  assert.match(said, /## What changed\n\n### Other\n\n- Only this \(#7\)\n- And this\n$/);
  assert.doesNotMatch(said, /### B/);
});

test("the unsigned section is present in phase 1", () => {
  const root = rootOf();
  const said = notes({ log: LOG, ...blocksOf(root), unsigned: unsignedText(root), version: "0.1.0-rc.1", repository: "someone/thing" });
  assert.match(said, /^Hive 0\.1\.0-rc\.1, a candidate for 0\.1\.0\.\n\n## Install\n\nDownload the archive/);
  assert.ok(said.indexOf("## Install") < said.indexOf("## This release is not signed"), "the way to install comes first");
  assert.ok(said.includes("(https://github.com/someone/thing/blob/v0.1.0-rc.1/docs/install.md)"), said);
  assert.ok(said.indexOf("## This release is not signed") < said.indexOf("## What changed"), "the unsigned section comes before the changes");
  assert.match(said, /--repo someone\/thing/);
  assert.doesNotMatch(said, /\{repository\}|\{version\}/);
  // The plan gives the title and the ticket of a block.
  assert.match(said, /^### B22 · Release v0: builds, per-user install, `hive doctor` \(#22\)$/m);
  assert.equal(notes({ log: "", tickets: {}, titles: {}, unsigned: UNSIGNED, version: "0.1.0", repository: "a/b" }), `Hive 0.1.0.\n\n${install("a/b", "0.1.0")}\n\n## This release is not signed\n\nCheck it with \`gh attestation verify <archive> --repo a/b --source-ref refs/tags/v0.1.0\`.\n\n## What changed\n\nNothing.\n`);
  // A build that is no release has no tag, and the page is the one of the main branch.
  assert.match(install("a/b", DEV), /\/a\/b\/blob\/main\/docs\/install\.md\)/);
});

test("the unsigned section names each system", () => {
  const root = rootOf();
  const said = notes({ log: "", tickets: {}, titles: {}, unsigned: unsignedText(root), version: "0.1.0", repository: "someone/thing" });
  const section = said.slice(said.indexOf("## This release is not signed"), said.indexOf("## What changed"));
  assert.match(section, /`gh attestation verify\s+<archive> --repo someone\/thing\s+--signer-workflow someone\/thing\/\.github\/workflows\/release\.yml\s+--source-ref refs\/tags\/v0\.1\.0`/);
  // What the person meets on each system, in the item of that system, which the README of the
  // archive of that system holds as well.
  const items = unsignedOf(unsignedText(root));
  assert.deepEqual(Object.keys(items).sort(), ["linux", "macos", "windows"]);
  const want = {
    windows: [/SmartScreen/, /"More info", then "Run anyway"/, /Smart App Control/, /Endpoint protection/],
    macos: [/Gatekeeper/, /notarised/, /xattr -d com\.apple\.quarantine/, /"Open Anyway"/, /ad hoc signature/],
    linux: [/SHA256SUMS/, /attestation/],
  };
  for (const [system, patterns] of Object.entries(want)) for (const pattern of patterns) assert.match(items[system], pattern, system);
  for (const name of ["Windows", "macOS", "Linux"]) assert.match(section, new RegExp(`^- \\*\\*${name}\\.\\*\\* `, "m"), name);
});
