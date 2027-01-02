// Every place of the sources at which the page loads something later, and which of them go past the one way for a part
// (`src/shell/part.ts`), whose words stand where a part does not come. A block holds its own folder to it.

import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";

import { UI } from "../kit/render.ts";

const SRC = join(UI, "src");

/** The ways in which `text`, the source at `path`, loads something later past the one way. */
export function past(path: string, text: string): string[] {
  const code = text.replace(/^\s*\/\*[\s\S]*?\*\/|^\s*\/\/.*$|<!--[\s\S]*?-->/gm, "");
  // A tab and a view give the shell what loads them, which takes it the one way.
  const entry = /(^|\/)(tab|view)\.ts$/.test(path);
  const own = entry ? /\bload: \(\) => import\("[^"]+"\)/g : /\blater\(\(\) => import\("[^"]+"\)\)/g;
  const rest = code.replace(/\btypeof import\(/g, "").replace(own, "");
  return [...rest.matchAll(/\bimport\s*\(|\bdefineAsyncComponent\b|import\.meta\.glob(?:<[^>]*>)?\((?![^;]*\beager: true)/g)].map(([found]) => `${path}: ${found}`);
}

/** The ways past it in every source for which `holds` is so, by its path from `src/`. */
export function pastIn(holds: (path: string) => boolean): string[] {
  return readdirSync(SRC, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && /\.(ts|vue)$/.test(entry.name))
    .map((entry) => relative(SRC, join(entry.parentPath, entry.name)).replaceAll("\\", "/"))
    .filter((path) => !path.startsWith("api/generate") && holds(path))
    .flatMap((path) => past(path, readFileSync(join(SRC, path), "utf8")));
}
