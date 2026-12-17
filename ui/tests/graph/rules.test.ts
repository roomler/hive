// What no source of the graph does, held by a search of its sources: it imports nothing of another
// tab, and it names no card of another kind by its path, which it finds by a glob of their folders
// alone (`src/tabs/graph/kinds.ts`). The rules of every source of the page, the clock and the
// network among them, are the shell's (`tests/shell/rules.test.ts`).

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { test } from "node:test";

import { UI } from "../kit/render.ts";

const GRAPH = join(UI, "src", "tabs", "graph");
const TABS = join(UI, "src", "tabs");

function sources(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    // The cards of other kinds are their blocks' own, with rules of their own.
    if (entry.isDirectory()) return path === join(GRAPH, "cards") ? [] : sources(path);
    return /\.(ts|vue)$/.test(entry.name) ? [path] : [];
  });
}

const files = sources(GRAPH).map((path) => ({ path, name: relative(GRAPH, path).replaceAll("\\", "/"), text: readFileSync(path, "utf8") }));

/** Each module that a file imports, by the path that it names. */
function imports(text: string): string[] {
  return [...text.matchAll(/(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)"([^"]+)"/g)].map((match) => match[1]!);
}

test("the graph has sources to hold", () => {
  assert.ok(files.some((file) => file.name === "Graph.vue"));
});

test("no source of the graph imports from another tab", () => {
  const found = files.flatMap((file) =>
    imports(file.text)
      .filter((path) => path.startsWith("."))
      .map((path) => resolve(dirname(file.path), path))
      .filter((target) => {
        const within = relative(TABS, target).replaceAll("\\", "/");
        return !within.startsWith("..") && !within.startsWith("graph/") && within !== "graph";
      })
      .map((target) => `${file.name} imports ${relative(UI, target).replaceAll("\\", "/")}`),
  );
  assert.deepEqual(found, []);
});

test("no source of the graph imports a card of another kind by its path", () => {
  const found = files.flatMap((file) => imports(file.text).filter((path) => /(^|\/)cards\//.test(path)).map((path) => `${file.name} imports ${path}`));
  assert.deepEqual(found, []);
  const globs = files.filter((file) => file.text.includes("import.meta.glob")).map((file) => file.name);
  assert.deepEqual(globs, ["Graph.vue"], "the one glob of the kinds stands in Graph.vue");
});
