// What no source of the page does, held by a search of the sources:
//
// - only `src/shell/clock.ts` reads the time or sets a timer;
// - only the control of `src/shell/send/` makes a press of the person, without which the client sends
//   no command, and only its guard listens to every key, which it takes from no element. The list of a
//   conversation listens as well, and takes the keys that go to the start and the end of the page;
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

/** The list of a conversation, and the file beside it that names the keys that it takes. */
const JUMPS = "transcript/list/List.vue";
const JUMP_KEYS = "transcript/list/keys.ts";

/** The field of a prompt in a conversation, and the file beside it that names the keys that it takes. */
const PROMPT = "tabs/cockpit/actions/talk/Field.vue";
const PROMPT_KEYS = "tabs/cockpit/actions/talk/keys.ts";
/** The one handler of a key that names none: it stands on the field itself, so it hears a key only while the
 * person writes there. */
const PROMPT_HEARS = /(^|\s)@keydown="pressed"/;

test("the page has no shortcut of a single key: Esc acts anywhere, and the keys that move act on a tree alone", () => {
  const ofPrompt = (tag: { path: string; tag: string; attributes: string }): boolean => tag.path === PROMPT && tag.tag === "textarea" && PROMPT_HEARS.test(tag.attributes);
  const keyed = tags().filter((tag) => /(^|\s)(@key|v-on:key)/.test(tag.attributes) && !ofPrompt(tag));
  const shortcuts = keyed.filter((tag) => [...tag.attributes.matchAll(/(?:@|v-on:)(key\w+)((?:\.[\w-]+)*)/g)].some((m) => !allowed(m[2]!, tag.attributes)));
  assert.deepEqual(shortcuts.map((tag) => `${tag.path}: <${tag.tag}>`), []);
  // The guard of the control that sends a command reads when a key went down, and takes none: its
  // listeners are passive, and it knows Tab, which leads the focus, and the two that press a button.
  const listens = /addEventListener\(\s*["']key(down|up|press)["']|\bonkey(down|up|press)\b/;
  assert.deepEqual(holds(listens, (path) => path === "shell/send/guard.ts" || path === JUMPS), []);
  const guard = files.find((file) => file.path === "shell/send/guard.ts")?.text ?? "";
  assert.ok(listens.test(guard), "the guard listens to the keys");
  assert.doesNotMatch(guard.replace(/event\.key [!=]== "(Tab|Enter| )"/g, ""), /\bevent\.(key|code|which|keyCode)\b|preventDefault|stopPropagation/);
});

test("the list of a conversation takes the keys that go to the start and the end of the page, and no other", () => {
  const list = files.find((file) => file.path === JUMPS)?.text ?? "";
  const keys = files.find((file) => file.path === JUMP_KEYS)?.text;
  const listens = list.match(/["']key(down|up|press)["']|\bonkey(down|up|press)\b/g) ?? [];
  // Once to begin and once to end, and the list reads no key itself.
  assert.deepEqual(listens, keys === undefined ? [] : ['"keydown"', '"keydown"']);
  assert.doesNotMatch(list, /\bevent\.(key|code|which|keyCode)\b/);
  if (keys === undefined) return;
  // The whole table, and the one place that reads a key looks it up there.
  assert.deepEqual(keys.match(/\["[^"]*", "[^"]*"\]/g), ['["Home", "start"]', '["End", "end"]', '["Meta+ArrowUp", "start"]', '["Meta+ArrowDown", "end"]']);
  assert.deepEqual(keys.match(/.*\.(key|code|which|keyCode)\b.*/g)?.map((line) => line.trim()), ['return PLACES.get(press.metaKey ? `Meta+${press.key}` : press.key) ?? null;']);
  assert.match(keys, /if \(taken \|\| press\.defaultPrevented \|\| press\.altKey \|\| press\.ctrlKey \|\| press\.shiftKey\) return null;/);
});

// When a key of the table is not the field's is held with the field: the cases of a word that is composed, of another key
// that is held and of a turn that does not run in `../steer/talk.test.ts`, and where an arrow moves the caret in
// `../converse/earlier.test.ts`. The field opens no list yet: the one that does gives Escape to its list.
test("the field of a prompt takes the keys of its table, and no other", () => {
  const field = files.find((file) => file.path === PROMPT)?.text;
  const keys = files.find((file) => file.path === PROMPT_KEYS)?.text;
  assert.equal(field === undefined, keys === undefined, "the field and its table come together");
  if (field === undefined || keys === undefined) return;
  // One handler, on the field alone, which reads no key itself.
  assert.deepEqual(field.match(/@key\w+|v-on:key\w+|["']key(down|up|press)["']|\bonkey(down|up|press)\b/g), ["@keydown"]);
  assert.doesNotMatch(field, /\bevent\.(key|code|which|keyCode)\b/);
  // The whole table, and the one place that reads a key looks it up there.
  const [enter, ...others] = keys.match(/\["[^"]*", "[^"]*"\]/g) ?? [];
  assert.equal(enter, '["Enter", "send"]');
  if (others.length > 0) assert.deepEqual(others, ['["Escape", "interrupt"]', '["ArrowUp", "before"]', '["ArrowDown", "after"]']);
  assert.deepEqual(keys.match(/.*\.(key|code|which)\b.*/g)?.map((line) => line.trim().replace(/^(return|const does =) /, "")), ["DOES.get(press.key) ?? null;"]);
  // A key of a word that is still being composed, as in Japanese, is the word's, and one with another key held the browser's.
  assert.match(keys, /if \(press\.isComposing \|\| press\.keyCode === COMPOSING \|\| press\.shiftKey \|\| press\.altKey \|\| press\.ctrlKey \|\| press\.metaKey\) return null;/);
});

test("only the control that sends a command makes a press, and every command takes one", () => {
  // Whoever imports the class, under any name, can make a press, and an import of the type cannot.
  const imports = (module: string): string[] => holds(new RegExp(`^(?!import type ).*["'][^"']*\\b${module}["']`, "m"), () => false);
  assert.deepEqual(imports("press\\.ts"), ["shell/send/guard.ts"]);
  assert.deepEqual(imports("guard\\.ts"), ["shell/send/Send.vue"]);
  // Nothing goes round the type check, which asks for a press at each command.
  const commands = files.filter((file) => file.path !== "api/client.ts" && /\.command\(/.test(file.text));
  assert.deepEqual(commands.filter((file) => /\bas (any|never|unknown)\b|@ts-(ignore|expect-error|nocheck)/.test(file.text)).map((file) => file.path), []);
  assert.match(files.find((file) => file.path === "api/client.ts")?.text ?? "", /async command<K extends Command>\(press: Press, [^{]*\{\s*press\.use\(\);/);
});

test("the types of the API are imported as types alone, so the build needs no generated file", () => {
  assert.deepEqual(holds(/^import (?!type )[^;]*from "[./]*(api\/)?generated\.ts"/m, () => false), []);
});
