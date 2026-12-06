// Parses a Mermaid diagram with Mermaid's own parser, and says what it refuses.
//
// Mermaid is written for a browser. Its parser needs none, but the package asks for `window` and
// `document` when it is loaded, so a page from jsdom stands in for them. Nothing is drawn.
//
// The two packages are named in package.json beside this file, with their exact versions, and are
// installed from the lock file: `just docs-tools`. They are loaded here and nowhere else, so the
// check of the links runs without them.

let mermaid = null;

// Loads the parser once. Throws with a plain message where the packages are not installed.
export async function load() {
  if (mermaid) return mermaid;
  let JSDOM;
  try {
    ({ JSDOM } = await import("jsdom"));
  } catch (e) {
    if (e.code !== "ERR_MODULE_NOT_FOUND") throw e;
    throw new Error("the packages of the docs check are not installed. Run `just docs-tools`, which installs them from the lock file in tools/docs-check");
  }
  const page = new JSDOM("<!doctype html><html><body></body></html>");
  for (const name of ["window", "document", "navigator", "Element", "HTMLElement", "SVGElement", "Node", "DOMParser", "XMLSerializer"]) {
    Object.defineProperty(globalThis, name, { value: name === "window" ? page.window : page.window[name], configurable: true, writable: true });
  }
  ({ default: mermaid } = await import("mermaid"));
  mermaid.initialize({ startOnLoad: false, securityLevel: "strict" });
  return mermaid;
}

// Parses one diagram. Returns { kind } where it parses, and { problem } with the first lines of
// what the parser said where it does not.
export async function parse(text) {
  const m = await load();
  try {
    const r = await m.parse(text);
    return { kind: r.diagramType };
  } catch (e) {
    const said = String(e?.message ?? e).split(/\r?\n/).map((l) => l.trimEnd()).filter((l) => l.trim());
    return { problem: said.slice(0, 4).join("\n") || "the parser refused it and did not say why" };
  }
}
