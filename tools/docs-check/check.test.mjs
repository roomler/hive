// Tests of the docs check. Run: node --test tools/docs-check/*.test.mjs
// No network and no model. Two tests build a throwaway git repository in the system's temporary
// folder. The tests of the diagrams need the packages of this folder: `just docs-tools`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { slugOf, scan, resolve, check } from "./pages.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const cli = path.join(here, "check.mjs");
const run = (...argv) => spawnSync(process.execPath, [cli, ...argv], { encoding: "utf8" });
const installed = fs.existsSync(path.join(here, "node_modules", "mermaid", "package.json")) && fs.existsSync(path.join(here, "node_modules", "jsdom", "package.json"));
const NOT_INSTALLED = "the packages of the docs check are not installed: run `just docs-tools`";

// A throwaway repository with the given files, which git sees as new.
function scratch(t, files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-docs-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  execFileSync("git", ["init", "--quiet", dir]);
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    fs.writeFileSync(path.join(dir, name), text);
  }
  return dir;
}
const problemsOf = (pages, files = Object.keys(pages)) => check(new Map(Object.entries(pages)), files).problems.map((p) => `${p.page}:${p.line}: ${p.text}`);

test("a heading gets the anchor that GitHub gives it", () => {
  assert.equal(slugOf("Lanes and ownership"), "lanes-and-ownership");
  assert.equal(slugOf("9. Keeping the plan"), "9-keeping-the-plan");
  // What is dropped leaves its spaces behind, each of which becomes a hyphen.
  assert.equal(slugOf("B02 · CI on three systems"), "b02--ci-on-three-systems");
  assert.equal(slugOf("Cost & limits"), "cost--limits");
  assert.equal(slugOf("What is new? (2026)"), "what-is-new-2026");
  assert.equal(slugOf("snake_case and kebab-case"), "snake_case-and-kebab-case");
  assert.equal(slugOf("Überblick: Größe"), "überblick-größe");
  const s = scan(["# The `just ui` recipe", "## A [link](other.md) in a heading", "## **Bold** and _slanted_ words", "### Closed with marks ###", "Under a line", "============", "Under dashes", "------", "", "---", "####", "#NoSpace is no heading"].join("\n"));
  assert.deepEqual(s.headings.map((h) => [h.line, h.slug]), [
    [1, "the-just-ui-recipe"],
    [2, "a-link-in-a-heading"],
    [3, "bold-and-slanted-words"],
    [4, "closed-with-marks"],
    [5, "under-a-line"],
    [7, "under-dashes"],
    [11, ""],
  ]);
  assert.equal(s.headings[1].text, "A link in a heading");
});

test("a second heading of the same text gets a number, and the count skips an anchor that is taken", () => {
  const s = scan(["# Notes", "## Notes", "## Notes 1", "## Notes", "## Notes"].join("\n"));
  assert.deepEqual(s.headings.map((h) => h.slug), ["notes", "notes-1", "notes-1-1", "notes-2", "notes-3"]);
  assert.deepEqual(scan("# A\n# A 1\n# A\n").headings.map((h) => h.slug), ["a", "a-1", "a-2"]);
});

test("what stands in code or in a comment is no link, no heading and no diagram", () => {
  const page = [
    "# Page",
    "A link in `code [x](nowhere.md)` is not read, [this one](real.md) is.",
    "``A span with a ` in it [y](nowhere.md)`` and [another](real.md#top).",
    "```sh",
    "# no heading",
    "echo [z](nowhere.md)",
    "```",
    "<!-- [c](nowhere.md)",
    "# no heading either",
    "--> [after the comment](real.md)",
    "<!-- one line [d](nowhere.md) --> [beside it](real.md)",
    "~~~~text",
    "```",
    "[e](nowhere.md)",
    "~~~~",
    "    ```mermaid",
    "    flowchart LR",
    "    ```",
  ].join("\n");
  const s = scan(page);
  assert.deepEqual(s.headings.map((h) => h.slug), ["page"]);
  assert.deepEqual(s.links.map((l) => [l.line, l.target]), [[2, "real.md"], [3, "real.md#top"], [10, "real.md"], [11, "real.md"]]);
  assert.deepEqual(s.diagrams, [{ line: 16, text: "    flowchart LR\n" }]);
  assert.equal(s.unclosed, null);
  // A fence or a comment that never closes hides the rest of the page, and the check says so.
  assert.equal(scan("# A\n\n```mermaid\nflowchart LR\n").unclosed, 3);
  assert.equal(scan("# A\n<!-- open\n[x](y.md)\n").unclosed, 2);
  assert.deepEqual(problemsOf({ "a.md": "# A\n\n```sh\necho\n" }), ["a.md:3: a code block or a comment opens here and is never closed, so the rest of the page is not read"]);
});

test("every kind of link of a page is read", () => {
  const s = scan(
    [
      '[plain](a.md) and [with a title](b.md "The title") and [in brackets](<c d.md>) and ![an image](img/e.png)',
      "[brackets in the address](f_(g).md) and [two](h.md) [on a line](i.md#part)",
      "[a \\] bracket in the text](j.md), and a [reference][there] and a [collapsed one][]",
      "[there]: k.md",
      "[collapsed one]: <l m.md>",
      '<a href="n.md">HTML</a> and <img src="img/o.png" alt=""> and <a id="marked"></a><a name=\'named\'></a>',
      "| a table | [with a link](p.md) |",
      "[nothing]() and [outside](https://example.invalid/q.md) and <https://example.invalid>",
      "A [missing reference][nowhere] and a shortcut [like this] and a box - [x] done",
    ].join("\n"),
  );
  assert.deepEqual(s.links.map((l) => l.target), ["a.md", "b.md", "<c d.md>", "img/e.png", "f_(g).md", "h.md", "i.md#part", "j.md", "k.md", "<l m.md>", "n.md", "img/o.png", "p.md", "", "https://example.invalid/q.md"]);
  assert.deepEqual([...s.anchors], ["marked", "named"]);
  assert.deepEqual(s.dangling, [{ line: 9, label: "nowhere" }]);
});

test("a link is resolved from the page that holds it", () => {
  assert.deepEqual(resolve("docs/plan.md", "testing.md"), { path: "docs/testing.md", fragment: null });
  assert.deepEqual(resolve("docs/plan.md", "../CONTRIBUTING.md#new-ground"), { path: "CONTRIBUTING.md", fragment: "new-ground" });
  assert.deepEqual(resolve("docs/concepts/event.md", "../later.md#several-people"), { path: "docs/later.md", fragment: "several-people" });
  assert.deepEqual(resolve("docs/plan.md", "#9-keeping-the-plan"), { path: "docs/plan.md", fragment: "9-keeping-the-plan" });
  assert.deepEqual(resolve("docs/plan.md", "/plan/owners.toml"), { path: "plan/owners.toml", fragment: null }, "a / at the start is the root of the repository");
  assert.deepEqual(resolve("docs/plan.md", "./concepts/"), { path: "docs/concepts", fragment: null });
  assert.deepEqual(resolve("README.md", "docs/plan.md?plain=1#L10"), { path: "docs/plan.md", fragment: "L10" });
  assert.deepEqual(resolve("README.md", "<docs/a%20page.md>"), { path: "docs/a page.md", fragment: null });
  assert.deepEqual(resolve("README.md", ".."), { problem: "leads out of the repository" });
  assert.deepEqual(resolve("docs/plan.md", "../../elsewhere.md"), { problem: "leads out of the repository" });
  assert.match(resolve("README.md", "docs\\plan.md").problem, /written with a backslash/);
  assert.match(resolve("README.md", "docs/100%.md").problem, /not written as an address/);
  for (const outside of ["https://example.invalid/a.md", "mailto:someone@example.invalid", "//example.invalid/a", "vscode://file/a"]) assert.deepEqual(resolve("README.md", outside), { outside: true }, outside);
});

test("a link that does not resolve is named with its page and its line", () => {
  const pages = {
    "README.md": ["# Hive", "", "[the plan](docs/plan.md), [its lanes](docs/plan.md#lanes), [the docs](docs/), [a script](plan/run.mjs#L3)", "[gone](docs/gone.md)", "[wrong anchor](docs/plan.md#nowhere)", "[wrong case](docs/Plan.md) and [of an anchor](docs/plan.md#Lanes)", "[same page](#hive) and [not there](#missing)"].join("\n"),
    "docs/plan.md": ["# The plan", "## Lanes", "[up](../README.md#hive) and [a folder that is not there](concepts/)"].join("\n"),
  };
  assert.deepEqual(problemsOf(pages, [...Object.keys(pages), "plan/run.mjs"]), [
    "README.md:4: the link to docs/gone.md does not resolve: the repository has no docs/gone.md",
    "README.md:5: the link to docs/plan.md#nowhere does not resolve: docs/plan.md has no heading with the anchor #nowhere",
    "README.md:6: the link to docs/Plan.md differs from docs/plan.md in the case of its letters, and so it does not resolve where letters count",
    "README.md:6: the link to docs/plan.md#Lanes names the anchor #Lanes, and the page has #lanes",
    "README.md:7: the link to #missing does not resolve: README.md has no heading with the anchor #missing",
    "docs/plan.md:3: the link to concepts/ does not resolve: the repository has no docs/concepts",
  ]);
  const counted = check(new Map(Object.entries(pages)), [...Object.keys(pages), "plan/run.mjs"]);
  assert.deepEqual([counted.pages, counted.links, counted.diagrams], [2, 12, 0]);
  // A reference link whose label the page never defines is shown as plain text, so it is a broken link too.
  assert.deepEqual(problemsOf({ "a.md": "# A\n\nSee [the plan][plan].\n" }), ["a.md:3: the link names [plan], and the page has no line that says where that leads"]);
});

test("every relative link of this repository resolves", () => {
  const r = run("links");
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /^\d+ pages and \d+ links inside the repository\. Every link resolves\.\n$/);
  const [, pages, links] = r.stdout.match(/^(\d+) pages and (\d+) links/);
  assert.ok(Number(pages) >= 45 && Number(links) >= 800, `${pages} pages and ${links} links were read`);
});

test("the check fails on a broken link, and says where it is", (t) => {
  const dir = scratch(t, {
    "README.md": "# Hive\n\nRead [the plan](docs/plan.md) and [the tests](docs/testing.md#the-layers).\n",
    "docs/plan.md": "# The plan\n\nBack to [the start](../README.md#hive).\n",
  });
  const r = run("links", "--root", dir);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.equal(r.stdout, "README.md:3: the link to docs/testing.md#the-layers does not resolve: the repository has no docs/testing.md\n\n2 pages and 3 links inside the repository. 1 place does not hold.\n");
  // With the page there and the heading under another name, it fails on the anchor.
  fs.writeFileSync(path.join(dir, "docs", "testing.md"), "# Testing\n\n## Layers\n");
  assert.match(run("links", "--root", dir).stdout, /^README\.md:3: the link to docs\/testing\.md#the-layers does not resolve: docs\/testing\.md has no heading with the anchor #the-layers\n/);
  fs.writeFileSync(path.join(dir, "docs", "testing.md"), "# Testing\n\n## The layers\n");
  const good = run("links", "--root", dir);
  assert.equal(good.status, 0, good.stdout + good.stderr);
  assert.equal(good.stdout, "3 pages and 3 links inside the repository. Every link resolves.\n");
  // A page that git ignores is no page of the repository, and a link to it does not resolve.
  fs.writeFileSync(path.join(dir, ".gitignore"), "docs/testing.md\n");
  assert.equal(run("links", "--root", dir).status, 1);
});

test("the check refuses a check it does not know, and a folder that is no repository", (t) => {
  const r = run("spelling");
  assert.equal(r.status, 2);
  assert.equal(r.stderr, "spelling is no check of the docs. There are: links, diagrams.\n");
  assert.equal(run("--root").status, 2);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-docs-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const none = spawnSync(process.execPath, [cli, "links", "--root", dir], { encoding: "utf8", env: { ...process.env, GIT_CEILING_DIRECTORIES: path.dirname(dir) } });
  assert.equal(none.status, 2, none.stdout + none.stderr);
  assert.match(none.stderr, /^The files of the repository could not be listed: /);
});

test("every Mermaid diagram of this repository parses", { skip: installed ? false : NOT_INSTALLED }, () => {
  const r = run("diagrams");
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /^\d+ pages and \d+ diagrams\. Every diagram parses\.\n$/);
  assert.ok(Number(r.stdout.match(/ and (\d+) diagrams/)[1]) >= 50, r.stdout);
});

test("the check fails on a diagram that does not parse, and says where it is", { skip: installed ? false : NOT_INSTALLED }, (t) => {
  const good = ["# A page", "", "```mermaid", "flowchart LR", '    A["one"] --> B["two"]', "```", "", "```mermaid", "sequenceDiagram", "    A->>B: asks", "    B-->>A: answers", "```", ""].join("\n");
  const dir = scratch(t, { "docs/a.md": good });
  const fine = run("diagrams", "--root", dir);
  assert.equal(fine.status, 0, fine.stdout + fine.stderr);
  assert.equal(fine.stdout, "1 pages and 2 diagrams. Every diagram parses.\n");
  // An arrow that leads nowhere, in the second diagram of the page.
  fs.writeFileSync(path.join(dir, "docs", "a.md"), good.replace("    B-->>A: answers", "    B-->>: answers"));
  const bad = run("diagrams", "--root", dir);
  assert.equal(bad.status, 1, bad.stdout + bad.stderr);
  assert.match(bad.stdout, /^docs\/a\.md:8: the Mermaid diagram does not parse:\n {6}Parse error on line 3:\n/);
  assert.match(bad.stdout, /\n1 pages and 2 diagrams\. 1 place does not hold\.\n$/);
  // A kind of diagram that Mermaid does not know.
  fs.writeFileSync(path.join(dir, "docs", "a.md"), "```mermaid\nnonsense\n    A --> B\n```\n");
  assert.match(run("diagrams", "--root", dir).stdout, /^docs\/a\.md:1: the Mermaid diagram does not parse:\n {6}No diagram type detected/);
  // A diagram that the page never closes is not parsed, and the page is refused for that.
  fs.writeFileSync(path.join(dir, "docs", "a.md"), "# A\n\n```mermaid\nflowchart LR\n    A --> B\n");
  const open = run("diagrams", "--root", dir);
  assert.equal(open.status, 1);
  assert.match(open.stdout, /^docs\/a\.md:3: a code block or a comment opens here and is never closed/);
});

test("the packages of the docs check are named with their exact versions, and no script is set to run", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(here, "package.json"), "utf8"));
  assert.equal(manifest.private, true);
  assert.equal(manifest.scripts, undefined, "the install runs no script, and the manifest names none");
  assert.equal(manifest.bin, undefined);
  for (const [name, version] of Object.entries(manifest.dependencies)) assert.match(version, /^\d+\.\d+\.\d+$/, `${name} is named with one exact version`);
  assert.equal(manifest.devDependencies, undefined);
  const lock = JSON.parse(fs.readFileSync(path.join(here, "package-lock.json"), "utf8"));
  assert.deepEqual(lock.packages[""].dependencies, manifest.dependencies, "the lock file was written from this manifest");
  for (const [name, p] of Object.entries(lock.packages)) {
    if (!name) continue;
    assert.match(p.resolved || "", /^https:\/\/registry\.npmjs\.org\//, `${name} comes from the npm registry`);
    assert.match(p.integrity || "", /^sha512-/, `${name} has its sum in the lock file`);
    assert.notEqual(p.hasInstallScript, true, `${name} has a script that an install would run`);
  }
});
