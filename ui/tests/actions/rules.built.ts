// The words of the standing rules, held to the build in `ui/dist` after `vite build` (`just ui`): they are a
// chunk that the Cockpit loads when it runs, so the first load of the page (`../shell/budget.ts`) holds none
// of them. One plain import of them, from any part of the Cockpit, brings them back into it, and the manifest
// then names a chunk of theirs all the same, which is empty. So the files are read for one of the words.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { UNSENT } from "../../src/tabs/cockpit/actions/rules/says.ts";
import { COCKPIT } from "../shell/budget.ts";

/** The module of the words, as the manifest names it. */
const SAYS = "src/tabs/cockpit/actions/rules/says.ts";
const DIST = new URL("../../dist/", import.meta.url);

test("the Cockpit loads the words of the standing rules when it runs, and not before it shows", () => {
  const manifest = JSON.parse(readFileSync(new URL(".vite/manifest.json", DIST), "utf8")) as Record<string, { file: string; imports?: string[] }>;
  const holds = (key: string): boolean => readFileSync(new URL(manifest[key]!.file, DIST), "utf8").includes(UNSENT.hash);
  assert.ok(manifest[SAYS] !== undefined && holds(SAYS), "the words are in a chunk of their own");
  const first = new Set([COCKPIT]);
  for (const key of first) for (const next of manifest[key]!.imports ?? []) first.add(next);
  assert.ok(first.size > 1, "the Cockpit imports the shell");
  assert.deepEqual([...first].filter(holds), [], "a chunk of the first load holds them");
});
