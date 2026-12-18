// What no source of the page does, held by a search of the sources:
//
// - only `src/shell/clock.ts` reads the time or sets a timer;
// - only `src/api/` asks the network, and only `src/shell/door/` and `src/shell/boot.ts` touch web
//   storage;
// - no template writes HTML from a value (`v-html`), and no source names an address of the web;
// - every import of `src/api/generated.ts` is `import type`, which the build erases, so the build
//   runs where the file was never made.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { test } from "node:test";

import { UI } from "../kit/render.ts";

function sources(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return entry.name === "generate" ? [] : sources(path);
    return /\.(ts|vue)$/.test(entry.name) && entry.name !== "generated.ts" ? [path] : [];
  });
}

const SRC = join(UI, "src");
const files = sources(SRC).map((path) => ({ path: relative(SRC, path).replaceAll("\\", "/"), text: readFileSync(path, "utf8") }));

function holds(pattern: RegExp, allowed: (path: string) => boolean): string[] {
  return files.filter((file) => pattern.test(file.text) && !allowed(file.path)).map((file) => file.path);
}

test("only the clock of the page reads the time or sets a timer", () => {
  const time = /\b(Date\.now|performance\.now|setTimeout|setInterval|requestAnimationFrame)\b|new Date\(\)/;
  assert.deepEqual(holds(time, (path) => path === "shell/clock.ts"), []);
});

test("only the client asks the network, and only the door keeps anything in web storage", () => {
  assert.deepEqual(holds(/\b(fetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon)\b/, (path) => path.startsWith("api/") || path === "shell/boot.ts"), []);
  assert.deepEqual(holds(/\b(localStorage|sessionStorage|indexedDB|document\.cookie)\b/, (path) => path.startsWith("shell/door/") || path === "shell/boot.ts"), []);
});

test("no template writes HTML from a value, and no source names an address of the web", () => {
  assert.deepEqual(holds(/v-html|innerHTML/, () => false), []);
  assert.deepEqual(holds(/\b(https?|wss?):\/\//, (path) => path === "shell/door/policy.ts"), []);
});

/** The tags of the templates of the `.vue` files, each with its file and its attributes. */
function tags(): { path: string; tag: string; attributes: string }[] {
  return files
    .filter((file) => file.path.endsWith(".vue"))
    .flatMap((file) => {
      const template = /<template>([\s\S]*)<\/template>/.exec(file.text)?.[1] ?? "";
      return [...template.matchAll(/<([A-Za-z][\w-]*)((?:[^>"']|"[^"]*"|'[^']*')*)>/g)].map((match) => ({
        path: file.path,
        tag: match[1]!,
        attributes: match[2]!,
      }));
    });
}

test("an element that acts on a click is a link or a button", () => {
  const acting = tags().filter((tag) => /(^|\s)(@click|v-on:click)\b/.test(tag.attributes));
  assert.ok(acting.length > 0, "the search finds the links of the tabs");
  assert.deepEqual(acting.filter((tag) => tag.tag !== "a" && tag.tag !== "button").map((tag) => `${tag.path}: <${tag.tag}>`), []);
});

/** The keys that a handler may name on any element: Esc, which closes what is open. */
const CLOSE_KEYS = new Set(["esc", "escape"]);
/** The keys that a handler may name on a tree of WAI-ARIA and its items alone, which move within the
 * tree while it has the focus: Esc, Enter, the four arrows, Home and End. None types a character,
 * and on no other element are they taken from an input, a link or the scroll of the page. */
const TREE_KEYS = new Set([...CLOSE_KEYS, "enter", "up", "down", "left", "right", "home", "end"]);
/** The modifiers of an event that name no key. */
const EVENT_MODIFIERS = new Set(["prevent", "stop", "self", "exact"]);

/** Whether the modifiers of a handler of a key on a tag with `attributes` name at least one key, and
 * only keys that the tag may take. */
function allowed(modifiers: string, attributes: string): boolean {
  const keys = modifiers.split(".").filter((name) => name !== "" && !EVENT_MODIFIERS.has(name));
  const may = /(^|\s)role="(tree|treeitem)"/.test(attributes) ? TREE_KEYS : CLOSE_KEYS;
  return keys.length > 0 && keys.every((name) => may.has(name));
}

test("the page has no shortcut of a single key: Esc acts anywhere, and the keys that move act on a tree alone", () => {
  const keyed = tags().filter((tag) => /(^|\s)(@key|v-on:key)/.test(tag.attributes));
  const shortcuts = keyed.filter((tag) => [...tag.attributes.matchAll(/(?:@|v-on:)(key\w+)((?:\.[\w-]+)*)/g)].some((m) => !allowed(m[2]!, tag.attributes)));
  assert.deepEqual(shortcuts.map((tag) => `${tag.path}: <${tag.tag}>`), []);
  assert.deepEqual(holds(/addEventListener\(\s*["']key(down|up|press)["']|\bonkey(down|up|press)\b/, () => false), []);
});

test("the types of the API are imported as types alone, so the build needs no generated file", () => {
  assert.deepEqual(holds(/^import (?!type )[^;]*from "[./]*(api\/)?generated\.ts"/m, () => false), []);
});
