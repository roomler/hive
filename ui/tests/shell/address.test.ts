// The address of the page and the router that follows it, over a window of the test's own: a
// history that keeps its entries, and a move that the test makes as the browser's back would.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { type Address, isId, read, toProjects, toTab, toWithin, write } from "../../src/shell/address.ts";
import { type Place, router } from "../../src/shell/router.ts";

test("an address reads back from what it writes", () => {
  const address = { tab: "cockpit", projects: ["p1", "p2"] };
  assert.equal(write(address), "/ui/cockpit?project=p1,p2");
  assert.deepEqual(read("/ui/cockpit", "?project=p1,p2"), address);
  assert.equal(write({ tab: "cockpit", projects: null }), "/ui/cockpit");
  assert.equal(write({ tab: null, projects: null }), "/ui/");
});

test("no project in the address is every project, and an id given twice counts once", () => {
  assert.deepEqual(read("/ui/cockpit", ""), { tab: "cockpit", projects: null });
  assert.deepEqual(read("/ui/cockpit", "?project="), { tab: "cockpit", projects: null });
  assert.deepEqual(read("/ui/cockpit", "?project=,,"), { tab: "cockpit", projects: null });
  assert.deepEqual(read("/ui/cockpit", "?project=p1,p1,"), { tab: "cockpit", projects: ["p1"] });
  assert.equal(write({ tab: "cockpit", projects: [] }), "/ui/cockpit");
});

test("a path outside the tabs, or one that does not read, names no tab", () => {
  assert.deepEqual(read("/", ""), { tab: null, projects: null });
  assert.deepEqual(read("/ui", ""), { tab: null, projects: null });
  assert.deepEqual(read("/ui/", "?project=p1"), { tab: null, projects: ["p1"] });
  assert.deepEqual(read("/ui/%E0%A4%A", ""), { tab: null, projects: null });
  assert.deepEqual(read("/ui/%E0%A4%A/r1", ""), { tab: null, projects: null });
});

test("the names after the tab are where within it, each escaped and read back as it was", () => {
  assert.deepEqual(read("/ui/cockpit/more", ""), { tab: "cockpit", projects: null, within: ["more"] });
  const address = { tab: "graph", projects: ["p1"], within: ["r 1", "a/1"] };
  const url = write(address);
  assert.equal(url, "/ui/graph/r%201/a%2F1?project=p1");
  const at = url.indexOf("?");
  assert.deepEqual(read(url.slice(0, at), url.slice(at)), address);
  assert.equal(write({ tab: "graph", projects: null, within: [] }), "/ui/graph");
  assert.equal(write({ tab: null, projects: null, within: ["r1"] }), "/ui/");
});

test("an empty name after the tab is passed over, and one that does not read names nothing within it", () => {
  assert.deepEqual(read("/ui/graph/r1/", ""), { tab: "graph", projects: null, within: ["r1"] });
  assert.deepEqual(read("/ui/graph//r1", ""), { tab: "graph", projects: null, within: ["r1"] });
  assert.deepEqual(read("/ui/graph/r1/%E0%A4%A", ""), { tab: "graph", projects: null });
});

/** What an address reads as once the parser of URLs, the browser's, took what it writes, as the
 * location of the window then holds it. */
function throughParser(address: Address): Address {
  const url = new URL(write(address), "http://page.test");
  return read(url.pathname, url.search);
}

test("a name within a tab that would not read back is refused: an empty one, . and ..", () => {
  const address = { tab: "graph", projects: ["p1"], within: ["r1"] };
  for (const name of ["", ".", ".."]) {
    const within = ["r1", name, "a1"];
    assert.notDeepEqual(throughParser({ ...address, within }), { ...address, within }, `${JSON.stringify(name)} does not read back`);
    assert.throws(() => toWithin(address, within), /never empty, \. or \.\./, `${JSON.stringify(name)} is refused`);
  }
  // A name with dots that is no segment of dots reads back, and so does one that spells an escaped
  // dot, which the page escapes again.
  const dotted = toWithin(address, ["...", ".a1", "a1.", "%2E%2E"]);
  assert.deepEqual(throughParser(dotted), dotted);
});

test("a change of tab goes to the start of the tab, and a change of projects or of where within the tab keeps the rest", () => {
  const address = { tab: "graph", projects: ["p1"], within: ["r1", "a1"] };
  assert.deepEqual(toTab(address, "cockpit"), { tab: "cockpit", projects: ["p1"] });
  assert.equal(write(toTab(address, "graph")), "/ui/graph?project=p1", "the link of the tab that is shown goes to its start too");
  assert.deepEqual(toProjects(address, ["p2"]), { tab: "graph", projects: ["p2"], within: ["r1", "a1"] });
  assert.equal(write(toProjects(address, null)), "/ui/graph/r1/a1");
  assert.deepEqual(toWithin(address, ["r2"]), { tab: "graph", projects: ["p1"], within: ["r2"] });
  assert.equal(write(toWithin(address, [])), "/ui/graph?project=p1");
  assert.deepEqual(address, { tab: "graph", projects: ["p1"], within: ["r1", "a1"] }, "no move changes the address that it starts from");
});

test("an id is escaped in the address and read back as it was", () => {
  const address = { tab: "cockpit", projects: ["a b", "c&d", "é"] };
  const url = write(address);
  const at = url.indexOf("?");
  assert.deepEqual(read(url.slice(0, at), url.slice(at)), address);
});

test("an id of the contract has the form of an id, and no other word has", () => {
  const document = JSON.parse(readFileSync(new URL("../../../crates/hive-api/openapi.json", import.meta.url), "utf8")) as { components: { schemas: Record<string, { pattern?: string; maxLength?: number }> } };
  const ids = ["0190b0a0-0000-7000-8000-00000000000a", "ffffffff-ffff-8fff-bfff-ffffffffffff"];
  for (const name of ["ProjectId", "RunId", "AgentId"]) {
    const { pattern, maxLength } = document.components.schemas[name] ?? {};
    assert.ok(pattern !== undefined && maxLength === 36, `${name} is text of 36 letters with a pattern`);
    for (const id of ids) assert.ok(new RegExp(pattern).test(id) && isId(id), `${name}: ${id}`);
  }
  for (const word of ["", "p-shop", "a run", "deadbeef", `${ids[0]}0`, ` ${ids[0]}`, `${ids[0]}\n`, ids[1]!.toUpperCase()]) assert.equal(isId(word), false, JSON.stringify(word));
});

test("the other parameters of a query are passed over", () => {
  assert.deepEqual(read("/ui/cockpit", "?other=1&project=p1"), { tab: "cockpit", projects: ["p1"] });
});

/** A window of the test's own: the entries of its history, and where it stands among them. */
class Window implements Place {
  entries: string[];
  /** The data of each entry, as the history of a browser keeps it. */
  data: unknown[] = [null];
  at = 0;
  #moves = new Set<() => void>();

  constructor(url: string) {
    this.entries = [url];
  }

  get location(): { pathname: string; search: string } {
    const url = this.entries[this.at]!;
    const at = url.indexOf("?");
    return at === -1 ? { pathname: url, search: "" } : { pathname: url.slice(0, at), search: url.slice(at) };
  }

  history = ((window: Window) => ({
    get state(): unknown {
      return structuredClone(window.data[window.at]);
    },
    pushState(data: unknown, _unused: string, url: string): void {
      window.entries = [...window.entries.slice(0, window.at + 1), url];
      window.data = [...window.data.slice(0, window.at + 1), structuredClone(data)];
      window.at += 1;
    },
    replaceState(data: unknown, _unused: string, url: string): void {
      window.entries[window.at] = url;
      window.data[window.at] = structuredClone(data);
    },
  }))(this);

  onMove(run: () => void): () => void {
    this.#moves.add(run);
    return () => this.#moves.delete(run);
  }

  back(): void {
    this.at -= 1;
    for (const run of this.#moves) run();
  }
}

test("a change of the choice is an entry of the history, and going back restores the choice before", () => {
  const window = new Window("/ui/cockpit");
  const page = router(window);
  assert.deepEqual(page.address.value, { tab: "cockpit", projects: null });
  page.go({ tab: "cockpit", projects: ["p1"] });
  page.go({ tab: "graph", projects: ["p1"] });
  assert.deepEqual(window.entries, ["/ui/cockpit", "/ui/cockpit?project=p1", "/ui/graph?project=p1"]);
  window.back();
  assert.deepEqual(page.address.value, { tab: "cockpit", projects: ["p1"] });
  window.back();
  assert.deepEqual(page.address.value, { tab: "cockpit", projects: null });
  page.stop();
  window.at = 2;
  window.back();
  assert.deepEqual(page.address.value, { tab: "cockpit", projects: null }, "a stopped router follows no move");
});

test("a move within the tab is an entry of the history, a change of projects keeps where within it, and going back restores each", () => {
  const window = new Window("/ui/graph/r1?project=p1");
  const page = router(window);
  assert.deepEqual(page.address.value, { tab: "graph", projects: ["p1"], within: ["r1"] });
  page.go(toWithin(page.address.value, ["r1", "a 1"]));
  page.go(toProjects(page.address.value, null));
  page.go(toTab(page.address.value, "cockpit"));
  assert.deepEqual(window.entries, ["/ui/graph/r1?project=p1", "/ui/graph/r1/a%201?project=p1", "/ui/graph/r1/a%201", "/ui/cockpit"]);
  window.back();
  assert.deepEqual(page.address.value, { tab: "graph", projects: null, within: ["r1", "a 1"] });
  window.back();
  assert.deepEqual(page.address.value, { tab: "graph", projects: ["p1"], within: ["r1", "a 1"] });
  window.back();
  assert.deepEqual(page.address.value, { tab: "graph", projects: ["p1"], within: ["r1"] });
  page.go(toWithin(page.address.value, ["r1"]));
  page.go(toWithin(page.address.value, ["r2"]), true);
  assert.deepEqual(window.entries, ["/ui/graph/r2?project=p1", "/ui/graph/r1/a%201?project=p1", "/ui/graph/r1/a%201", "/ui/cockpit"]);
});

test("a replace leaves no entry, and the address that the page shows already adds none", () => {
  const window = new Window("/ui/");
  const page = router(window);
  page.go({ tab: "cockpit", projects: null }, true);
  assert.deepEqual(window.entries, ["/ui/cockpit"]);
  page.go({ tab: "cockpit", projects: null });
  page.go({ tab: "cockpit", projects: [] });
  assert.deepEqual(window.entries, ["/ui/cockpit"]);
  assert.deepEqual(page.address.value, { tab: "cockpit", projects: null });
});
