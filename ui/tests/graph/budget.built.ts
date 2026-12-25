// The budget of the graph, held to the build in `ui/dist` after `vite build` (`just ui`). The
// budget of the shell (`../shell/budget.ts`) counts no chunk of another tab, which holds its own:
// the graph's is here.
//
// The graph's chunks are the chunk of its component, `Graph.vue`, and every chunk that it imports,
// at once or later, that the first load of the page, the shell and the Cockpit, does not hold
// already: so a library that the graph alone brings counts here, and the shell's code that the
// graph shares counts in the shell's budget alone, and so does what a chunk of the first load imports
// when it runs, such as a part of the Cockpit that comes later. Together, once compressed, they are at most
// `GRAPH_GZIP` bytes, the bar of the design for the canvas of the graph's own (D1). The first
// load holds none of them: the graph loads when the person opens its tab.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

import { COCKPIT } from "../shell/budget.ts";

/** The graph's chunks, with their styles and the files that they load, once compressed. */
export const GRAPH_GZIP = 40 * 1024;

/** The module of the graph, as the manifest names it. */
export const GRAPH = "src/tabs/graph/Graph.vue";

/** A chunk of the manifest of Vite. */
interface Chunk {
  file: string;
  isEntry?: boolean;
  imports?: string[];
  dynamicImports?: string[];
  css?: string[];
  assets?: string[];
}

/** The folder of the build. */
const DIST = fileURLToPath(new URL("../../dist", import.meta.url));

/** The chunks that `key` reaches, itself among them: by its imports, and with `later` by the
 * chunks that it imports when it runs. */
function reached(manifest: Record<string, Chunk>, key: string, later: boolean, seen = new Set<string>()): Set<string> {
  if (seen.has(key)) return seen;
  const chunk = manifest[key];
  assert.ok(chunk !== undefined, `the manifest names no ${key}`);
  seen.add(key);
  for (const next of [...(chunk.imports ?? []), ...(later ? (chunk.dynamicImports ?? []) : [])]) reached(manifest, next, later, seen);
  return seen;
}

/** The files of the chunks of `keys`: each chunk's own, its styles and the files that it loads. */
function filesOf(manifest: Record<string, Chunk>, keys: Iterable<string>): Set<string> {
  return new Set([...keys].flatMap((key) => [manifest[key]!.file, ...(manifest[key]!.css ?? []), ...(manifest[key]!.assets ?? [])]));
}

test("the graph's own chunks are within their budget, and the first load holds none of them", () => {
  const manifest = JSON.parse(readFileSync(join(DIST, ".vite", "manifest.json"), "utf8")) as Record<string, Chunk>;
  const entries = Object.keys(manifest).filter((key) => manifest[key]!.isEntry === true);
  assert.equal(entries.length, 1, "the build has one entry");
  const first = reached(manifest, COCKPIT, false, reached(manifest, entries[0]!, false));
  assert.ok(manifest[GRAPH] !== undefined, `the build holds the graph as ${GRAPH}`);
  assert.ok(!first.has(GRAPH), "the first load holds the graph, which loads when its tab opens");
  // The way ends at a chunk of the first load: what that one imports later is not the graph's.
  const own = [...reached(manifest, GRAPH, true, new Set(first))].filter((key) => !first.has(key));
  const firstFiles = filesOf(manifest, first);
  const files = [...filesOf(manifest, own)].filter((file) => !firstFiles.has(file));
  const gzip = files.reduce((sum, file) => sum + gzipSync(readFileSync(join(DIST, file))).length, 0);
  assert.ok(files.length > 0, "the graph has chunks of its own");
  assert.ok(gzip <= GRAPH_GZIP, `the graph's chunks are ${gzip} bytes compressed, above their budget of ${GRAPH_GZIP}: ${files.join(", ")}`);
});
