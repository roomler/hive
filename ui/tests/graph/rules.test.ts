// What no source of the graph does, held by a search of its sources: it imports nothing of another
// tab, it names no card of another kind by its path, which it finds by a glob of their folders
// alone (`src/tabs/graph/kinds.ts`), and it gives no element a class of the theme of the shell. The
// rules of every source of the page, the clock and the network among them, are the shell's
// (`tests/shell/rules.test.ts`).

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { test } from "node:test";

import type { RunTone, StateInk } from "../../src/shell/words.ts";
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

/** The classes that a template binds by the words of a card, every value of each. */
const BOUND: Record<string, readonly string[]> = {
  "words.ink": Object.keys({ text: true, alarm: true, dim: true } satisfies Record<StateInk, true>),
  "words.tone": Object.keys({ running: true, needs: true, quiet: true, ended: true } satisfies Record<RunTone, true>),
};

/** Every class that the template of a component gives an element: those of each `class`, and those
 * of each `:class`, which is an object of classes or one of `BOUND`. */
function classes(file: { name: string; text: string }): string[] {
  const template = file.text.slice(file.text.indexOf("\n<template>"), file.text.lastIndexOf("</template>"));
  return [...template.matchAll(/(\s|:|v-bind:)class="([^"]*)"/g)].flatMap(([, kind, value]) => {
    if (kind!.trim() === "") return value!.split(/\s+/).filter((one) => one !== "");
    if (/^\{.*\}$/.test(value!)) return [...value!.matchAll(/(?:[{,]\s*)(?:'([^']+)'|([\w-]+))\s*:/g)].map((match) => match[1] ?? match[2]!);
    const bound = BOUND[value!];
    assert.ok(bound !== undefined, `${file.name} binds the class ${value}, whose values this test does not know`);
    return [...bound];
  });
}

// The theme stands on every page and its rules reach any element of a class that they name, so an
// element of the graph with such a class takes a padding, a border or a height of the shell's.
test("no class in the templates of the graph is one of the shell's", () => {
  const theme = readFileSync(join(UI, "src", "shell", "theme.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/\{[^{}]*\}/g, " ");
  const shell = new Set([...theme.matchAll(/\.([a-zA-Z][\w-]*)/g)].map((match) => match[1]!));
  for (const known of ["head", "live", "title"]) assert.ok(shell.has(known), `the theme has the class ${known}`);
  const given = files.filter((file) => file.name.endsWith(".vue")).flatMap((file) => classes(file).map((one) => ({ file: file.name, one })));
  for (const known of ["opening", "segment-live", "bar-live", "alarm", "quiet"]) assert.ok(given.some(({ one }) => one === known), `a template gives the class ${known}`);
  assert.deepEqual(given.filter(({ one }) => shell.has(one)).map(({ file, one }) => `${file} gives the class ${one}`), []);
});
