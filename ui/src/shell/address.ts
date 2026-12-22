// The address of the page: which tab, where within it, and which projects.
//
// A tab is the path `/ui/<tab>`. Where within the tab is the names of the path after it,
// `/ui/<tab>/<name>/<name>`, which the tab alone reads and writes. It stands here for the graph of
// B18, which is to name a run and an open card so, and no tab reads or writes it yet. The projects
// are the query `project=<id>,<id>`, in the form that the API takes the same parameter in, and
// their absence is every project. The address holds nothing else, so a narrowed view kept as a
// bookmark opens as it was. The code of an opening is never part of it: it comes in the fragment
// and is taken out before anything else runs ([`./door/open.ts`]). An address that a person typed
// wrong reads as the root, or as the start of its tab, never as a fault.
//
// Any page may link to an address of the web UI, so its words are the words of whoever wrote the
// link. The page repeats none of them, or a link could put a sentence of its writer into a page of
// Hive: what an address names and Hive does not hold is said to be unknown, and named only where it
// has the form of an id (`isId`).
//
// A change of tab leaves where within the tab before it was, so a tab opens at its start. A change
// of projects, and the door, keep where within the tab the address is.

import type { ProjectId } from "../api/generated.ts";

/** The path under which every tab stands. The daemon serves the page for each path under it. */
export const BASE = "/ui/";

/** What the address says. */
export interface Address {
  /** The tab, or `null` at the root of the page and under a path that names none. */
  tab: string | null;
  /** The chosen projects, each once, or `null` for every project. */
  projects: ProjectId[] | null;
  /** Where within the tab: the names of the path after the tab, `/ui/<tab>/<name>/<name>`,
   * each decoded, which the tab reads and writes and the shell keeps on a change of projects and
   * drops on a change of tab. Absent, or empty, where the path names none. A name is never
   * empty, `.` or `..`, which would not read back (`toWithin`). */
  within?: string[];
}

/** Whether a word of an address has the form of an id, in which no word of a language is written:
 * groups of 8, 4, 4, 4 and 12 small hexadecimal digits, as in every id of the contract. */
export function isId(word: string): boolean {
  return /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(word);
}

/** A part of a path as it reads, or `null` where its escapes do not. */
function decoded(part: string): string | null {
  try {
    return decodeURIComponent(part);
  } catch {
    return null;
  }
}

/** What the path and the query of a location say. */
export function read(pathname: string, search: string): Address {
  const parts = pathname.startsWith(BASE) ? pathname.slice(BASE.length).split("/") : [];
  const part = parts[0] ?? "";
  const tab = part === "" ? null : decoded(part);
  const project = new URLSearchParams(search).get("project");
  const projects = project === null ? [] : [...new Set(project.split(",").filter((id) => id !== ""))];
  const names = parts.slice(1).filter((name) => name !== "").map(decoded);
  // A path within the tab of which a name does not read names nothing within it: the tab shows its start.
  const within = tab === null || names.some((name) => name === null) ? [] : (names as string[]);
  const address: Address = { tab, projects: projects.length === 0 ? null : projects };
  return within.length === 0 ? address : { ...address, within };
}

/** The path and the query of an address. */
export function write(address: Address): string {
  const within = address.tab === null ? [] : (address.within ?? []);
  const path = `${BASE}${encodeURIComponent(address.tab ?? "")}${within.map((name) => `/${encodeURIComponent(name)}`).join("")}`;
  return address.projects === null || address.projects.length === 0
    ? path
    : `${path}?project=${address.projects.map(encodeURIComponent).join(",")}`;
}

/** Whether two addresses say the same. */
export function same(a: Address, b: Address): boolean {
  return write(a) === write(b);
}

/** The address of the start of `tab`, with the projects of `address`: a change of tab, by the link
 * of a tab or because the tab of the address is not shown, leaves where within a tab it was. */
export function toTab(address: Address, tab: string): Address {
  return { tab, projects: address.projects };
}

/** `address` with other projects chosen: the tab, and where within it, stay. */
export function toProjects(address: Address, projects: ProjectId[] | null): Address {
  return { ...address, projects };
}

/** `address` at another place within its tab: the tab and the projects stay. A name that is empty,
 * `.` or `..` is refused: the path passes over an empty name, and the browser takes out or resolves
 * a `.` or a `..`, escaped or not, so the address would not read back. A name that holds a lone
 * surrogate is not refused here, and `write` throws on it before `Router.go` pushes anything. */
export function toWithin(address: Address, within: readonly string[]): Address {
  const refused = within.find((name) => name === "" || name === "." || name === "..");
  if (refused !== undefined) throw new Error(`a name within a tab is never empty, . or .., and ${JSON.stringify(refused)} is`);
  return { ...address, within: [...within] };
}
