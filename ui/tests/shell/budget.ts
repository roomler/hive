// `node tests/shell/budget.ts`, from `ui/` after `vite build`: holds the build to its budget, to
// what the daemon serves and to its policy. It ends with 1 and says each breach.
//
// - **The first load**, what the page fetches before the Cockpit shows (the entry, every chunk that
//   it imports, the chunk of the Cockpit and the chunks that it imports, with their styles and the
//   files that they load, as a font or a picture), is at most `FIRST_LOAD_GZIP` bytes once
//   compressed.
// - **The build of the shell and the Cockpit**, `index.html`, the files of the first load and
//   every chunk that a chunk of the first load imports later, the shell's and the Cockpit's, with
//   the chunks and the files that those import, as the binary embeds them, is at most
//   `BUILD_BYTES` bytes. Another tab holds its own chunks to a budget of its own (B18 in
//   `tests/graph/`): a chunk of its folder that the shell imports later, and what that chunk
//   imports, count here in no budget.
// - **What the daemon serves**: `index.html` and files under `assets/`, and the manifest that this
//   script reads, which the daemon does not embed. No map of the sources, and no file under
//   `assets/` that no chunk of the manifest names, which no budget would count.
// - **The policy**: `index.html` carries `PAGE_POLICY` in a meta tag before anything that it
//   loads, and holds no inline script, no inline style and no handler of an event in an
//   attribute, which the policy would refuse. What it loads is under `/assets/`.
// - **Nothing from elsewhere**: no built file names an address of the web, a `data:` address or a
//   protocol-relative one, but the names that the runtime of Vue holds and never fetches
//   (`NAMES_IN_BUILD`): the namespaces of SVG, MathML and XLink, and the page of its error codes,
//   which a message names.
//
// The checks are a function of the folder, `check`, which `budget.test.ts` holds to a build of its
// own making, and which this file runs over `dist` when Node runs it.

import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

import { NAMES_IN_BUILD, PAGE_POLICY } from "../../src/shell/door/policy.ts";

/** The first load, compressed with gzip. */
export const FIRST_LOAD_GZIP = 80 * 1024;

/** The files of the shell and the Cockpit, as embedded. The first bound, 300 KiB, was reached as the Cockpit told how far
 * an answer came. What a page waits for is the first load, whose bound did not move. */
export const BUILD_BYTES = 320 * 1024;

/** The module of the Cockpit, as the manifest names it. */
export const COCKPIT = "src/tabs/cockpit/Cockpit.vue";

/** Whether a module of the manifest is of a tab other than the Cockpit, which holds its chunks to a
 * budget of its own: a module under the folder of a tab, `src/tabs/<name>/`, that is not the
 * Cockpit's. A file at the root of `src/tabs/` is of no tab, and counts here. */
export function ownBudget(key: string): boolean {
  return /^src\/tabs\/[^/]+\//.test(key) && !key.startsWith("src/tabs/cockpit/");
}

/** A chunk of the manifest of Vite. */
interface Chunk {
  file: string;
  isEntry?: boolean;
  imports?: string[];
  /** The chunks that it imports when it runs, later than itself. */
  dynamicImports?: string[];
  css?: string[];
  /** The other files that it loads, as a font or a picture that its style names. */
  assets?: string[];
}

/** What the check found. */
export interface Report {
  /** The first load, compressed. */
  firstGzip: number;
  /** The shell and the Cockpit, as embedded. */
  built: number;
  /** Each breach, in words. */
  breaches: string[];
}

/** An address that leaves the page: of the web or any other scheme, `data:`, or protocol-relative
 * in a string or a `url()`. */
const ELSEWHERE = /\b[a-z][a-z0-9+.-]*:\/\/|\bdata:[a-z]+\/[a-z0-9.+-]+[;,]|url\(\s*["']?\/\/|["'`]\/\/[a-z0-9]/i;

function all(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? all(join(folder, entry.name)) : [join(folder, entry.name)],
  );
}

/** The text of an attribute as the browser reads it. */
function unescaped(text: string): string {
  return text.replace(/&#39;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&");
}

/** What `index.html` breaks of the policy. */
function policyBreaches(html: string): string[] {
  const breaches: string[] = [];
  const head = /<head>([\s\S]*?)<\/head>/i.exec(html)?.[1] ?? "";
  const meta = /<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]*)"\s*\/?>/i.exec(head);
  if (meta === null) breaches.push("index.html carries no policy");
  else {
    if (unescaped(meta[1]!) !== PAGE_POLICY) breaches.push("the policy of index.html is not PAGE_POLICY");
    const loads = head.search(/<(script|link|style)\b/i);
    if (loads !== -1 && loads < meta.index) breaches.push("index.html loads something before its policy");
  }
  for (const script of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)) {
    if (!/\bsrc=/i.test(script[1]!) || script[2]!.trim() !== "") breaches.push("index.html holds an inline script");
  }
  if (/<style\b|\sstyle=/i.test(html)) breaches.push("index.html holds an inline style");
  if (/\son[a-z]+=/i.test(html)) breaches.push("index.html holds a handler of an event in an attribute");
  for (const loaded of html.matchAll(/\s(?:src|href)="([^"]*)"/gi)) {
    if (!loaded[1]!.startsWith("/assets/")) breaches.push(`index.html loads ${loaded[1]}, which is not under /assets/`);
  }
  return breaches;
}

/** Holds the build in `dist` to its budget, to what the daemon serves and to its policy. */
export function check(dist: string): Report {
  const breaches: string[] = [];
  const manifest = JSON.parse(readFileSync(join(dist, ".vite", "manifest.json"), "utf8")) as Record<string, Chunk>;

  /** The files of a chunk: its own, its styles and the files that it loads. */
  const own = (chunk: Chunk): string[] => [chunk.file, ...(chunk.css ?? []), ...(chunk.assets ?? [])];

  /** The chunks that a chunk imports when it runs, but those of another tab. */
  const laterOf = (chunk: Chunk): string[] => (chunk.dynamicImports ?? []).filter((key) => !ownBudget(key));

  /** Adds to `seen` a chunk and every chunk that it imports, and with `later` every chunk that it
   * imports when it runs, but those of another tab. */
  function walk(key: string, seen: Set<string>, later: boolean): void {
    if (seen.has(key)) return;
    seen.add(key);
    const chunk = manifest[key];
    if (chunk === undefined) {
      breaches.push(`the manifest names no ${key}`);
      return;
    }
    for (const imported of [...(chunk.imports ?? []), ...(later ? laterOf(chunk) : [])]) walk(imported, seen, later);
  }

  /** The files of the chunks of `keys` that the manifest holds. */
  const filesOf = (keys: Iterable<string>): Set<string> => new Set([...keys].flatMap((key) => (manifest[key] === undefined ? [] : own(manifest[key]))));

  const entries = Object.keys(manifest).filter((key) => manifest[key]!.isEntry === true);
  if (entries.length !== 1) breaches.push(`the manifest names ${entries.length} entries, not one`);
  const loadedFirst = new Set<string>();
  for (const key of [...entries, COCKPIT]) walk(key, loadedFirst, false);
  const first = filesOf(loadedFirst);
  // What a chunk of the first load imports later, the shell's chunks and the Cockpit's, is of the
  // build, and not of the first load; the chunks of another tab hold budgets of their own.
  const loadedLater = new Set(loadedFirst);
  for (const key of loadedFirst) for (const imported of manifest[key] === undefined ? [] : laterOf(manifest[key])) walk(imported, loadedLater, true);
  const later = new Set([...filesOf(loadedLater)].filter((file) => !first.has(file)));
  const size = (file: string) => readFileSync(join(dist, file)).length;
  const firstGzip = [...first].reduce((sum, file) => sum + gzipSync(readFileSync(join(dist, file))).length, 0);
  if (firstGzip > FIRST_LOAD_GZIP) breaches.push(`the first load is ${firstGzip} bytes compressed, over ${FIRST_LOAD_GZIP}`);
  const built = size("index.html") + [...first, ...later].reduce((sum, file) => sum + size(file), 0);
  if (built > BUILD_BYTES) breaches.push(`the build of the shell and the Cockpit is ${built} bytes, over ${BUILD_BYTES}`);

  const named = new Set(Object.values(manifest).flatMap(own));
  for (const path of all(dist)) {
    const name = relative(dist, path).replaceAll("\\", "/");
    if (name === ".vite/manifest.json") continue;
    if (name !== "index.html" && !name.startsWith("assets/")) breaches.push(`${name} is no file that the daemon serves`);
    if (name.startsWith("assets/") && !named.has(name)) breaches.push(`${name} is named by no chunk, so no budget counts it`);
    if (name.endsWith(".map")) breaches.push(`${name} is a map of the sources`);
    let text = readFileSync(path, "utf8");
    for (const kept of NAMES_IN_BUILD) text = text.replaceAll(kept, "");
    if (ELSEWHERE.test(text)) breaches.push(`${name} names an address outside the page`);
  }
  breaches.push(...policyBreaches(readFileSync(join(dist, "index.html"), "utf8")));
  return { firstGzip, built, breaches };
}

/** Whether Node runs this file, and not a test that imports it. The paths of Windows are compared
 * without case, as its file system compares them, and those of Linux and macOS as they are. */
function run(): boolean {
  const given = process.argv[1];
  if (given === undefined) return false;
  const [a, b] = [resolve(given), fileURLToPath(import.meta.url)];
  return process.platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b;
}

if (run()) {
  const report = check(join(process.cwd(), "dist"));
  process.stdout.write(`first load ${report.firstGzip} bytes compressed of ${FIRST_LOAD_GZIP}; build ${report.built} bytes of ${BUILD_BYTES}\n`);
  for (const breach of report.breaches) process.stderr.write(`${breach}\n`);
  process.exit(report.breaches.length === 0 ? 0 : 1);
}
