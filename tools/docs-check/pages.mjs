// What a Markdown page holds that the docs check reads: its headings with the anchors that GitHub
// gives them, its links, and its Mermaid diagrams. And whether a link resolves.
//
// Pure functions, with no file system and no network. `check.mjs` reads the files and calls these.
// The reading is by line and by pattern, and it knows the Markdown that these docs use: fenced code,
// code spans, comments, headings of both kinds, inline and reference links, images, and `href` and
// `src` in HTML. It is no full parser of Markdown.

// The anchor that GitHub gives a heading. The text is put in small letters, every character that is
// no letter, digit, hyphen, underscore or space is dropped, and each space becomes a hyphen. So
// "B02 · CI on three systems" is `b02--ci-on-three-systems`, with two hyphens where the dot stood.
export function slugOf(text) {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, "")
    .replace(/ /g, "-");
}

// The text of a heading as a reader sees it: without the marks of emphasis and code, with a link
// shown by its text, and without tags.
function shown(text) {
  return text
    .replace(/!?\[((?:[^\]\\]|\\.)*)\]\((?:[^()]|\([^()]*\))*\)/g, "$1")
    .replace(/!?\[((?:[^\]\\]|\\.)*)\]\[[^\]]*\]/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/`+/g, "")
    .replace(/(\*\*|__)(.*?)\1/g, "$2")
    .replace(/(^|[^\\*\w])[*_]([^*_]+)[*_](?=[^\w*]|$)/g, "$1$2")
    .replace(/\\([\\`*_{}[\]()#+\-.!|<>~])/g, "$1");
}

// A line with its code spans blanked out, so that nothing inside them is read as a link.
function withoutCode(line) {
  return line.replace(/(`+)(?!`)([\s\S]*?[^`])\1(?!`)/g, (m) => " ".repeat(m.length));
}

const INLINE = /!?\[(?:[^\]\\]|\\.)*\]\(\s*(<[^>\n]*>|(?:[^()\s]|\((?:[^()\s]|\([^()\s]*\))*\))*)(?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?\s*\)/g;
const FULL_REF = /!?\[((?:[^\]\\]|\\.)+)\]\[((?:[^\]\\]|\\.)*)\]/g;
const DEFINITION = /^ {0,3}\[((?:[^\]\\]|\\.)+)\]:\s*(<[^>\n]*>|\S+)/;
const ATTRIBUTE = /<(?:a|img|source|video|link)\b[^>]*?\b(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)')/gi;
const ANCHOR = /<a\b[^>]*?\b(?:id|name)\s*=\s*(?:"([^"]*)"|'([^']*)')/gi;
const labelOf = (s) => s.trim().replace(/\s+/g, " ").toLowerCase();

// Reads one page. Returns
//   headings   { line, text, slug } in the order of the page. A second heading of the same text gets `-1`
//   anchors    every anchor of the page: the slugs, and the `id` and `name` of its <a> tags
//   links      { line, target } for every link, image and reference definition, as written
//   dangling   { line, label } for a reference link whose label the page does not define
//   diagrams   { line, text } for every fenced block of Mermaid. `line` is the line of the fence
//   unclosed   the line of a fence or a comment that the page never closes, or null
export function scan(text) {
  const lines = text.split(/\r?\n/);
  const out = { headings: [], anchors: new Set(), links: [], dangling: [], diagrams: [], unclosed: null };
  const taken = new Map();
  const defined = new Set();
  const used = [];
  // A second heading of the same text gets `-1`, the third `-2`. Where that anchor is taken as
  // well, by a heading "A 1" before it, the count goes on until an anchor is free.
  const heading = (line, raw) => {
    const base = slugOf(shown(raw));
    let slug = base;
    while (taken.has(slug)) {
      taken.set(base, taken.get(base) + 1);
      slug = `${base}-${taken.get(base)}`;
    }
    taken.set(slug, 0);
    out.headings.push({ line, text: shown(raw).trim(), slug });
    out.anchors.add(slug);
  };
  let fence = null; // { mark, size, line, mermaid, body }
  let comment = null; // the line where a comment opened
  let before = null; // the line before this one, where it can be the text of a heading
  for (let i = 0; i < lines.length; i++) {
    const n = i + 1;
    let line = lines[i];
    if (fence) {
      const close = line.match(/^[ \t>]*(`{3,}|~{3,})[ \t]*$/);
      if (close && close[1][0] === fence.mark && close[1].length >= fence.size) {
        if (fence.mermaid) out.diagrams.push({ line: fence.line, text: fence.body.join("\n") + "\n" });
        fence = null;
      } else if (fence.mermaid) fence.body.push(line);
      before = null;
      continue;
    }
    // A comment, on one line or over several. What it holds is not read.
    if (comment !== null) {
      const end = line.indexOf("-->");
      if (end < 0) continue;
      line = " ".repeat(end + 3) + line.slice(end + 3);
      comment = null;
    }
    line = line.replace(/<!--[\s\S]*?-->/g, (m) => " ".repeat(m.length));
    const open = line.indexOf("<!--");
    if (open >= 0) {
      comment = n;
      line = line.slice(0, open);
    }
    const opens = line.match(/^[ \t>]*(`{3,}|~{3,})[ \t]*([^`\s]*)[^`]*$/);
    if (opens) {
      fence = { mark: opens[1][0], size: opens[1].length, line: n, mermaid: opens[2].toLowerCase() === "mermaid", body: [] };
      before = null;
      continue;
    }
    const atx = line.match(/^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/);
    if (atx) heading(n, atx[2] || "");
    else if (before !== null && /^ {0,3}(=+|-+)[ \t]*$/.test(line)) heading(n - 1, before);
    before = !atx && line.trim() && !/^ {0,3}(=+|-+)[ \t]*$/.test(line) && !/^[ \t]*[|>]/.test(line) && !/^ {0,3}([-*+]|\d+[.)])[ \t]/.test(line) ? line.trim() : null;

    const def = line.match(DEFINITION);
    if (def) {
      defined.add(labelOf(def[1]));
      out.links.push({ line: n, target: def[2] });
      continue;
    }
    const plain = withoutCode(line);
    for (const m of plain.matchAll(INLINE)) out.links.push({ line: n, target: m[1] });
    for (const m of plain.replace(INLINE, (s) => " ".repeat(s.length)).matchAll(FULL_REF)) used.push({ line: n, label: labelOf(m[2] || m[1]) });
    for (const m of plain.matchAll(ATTRIBUTE)) out.links.push({ line: n, target: m[1] ?? m[2] });
    for (const m of plain.matchAll(ANCHOR)) out.anchors.add(m[1] ?? m[2]);
  }
  if (fence) out.unclosed = fence.line;
  else if (comment !== null) out.unclosed = comment;
  out.dangling = used.filter((u) => !defined.has(u.label));
  return out;
}

const SCHEME = /^[A-Za-z][A-Za-z0-9+.-]*:/;

// Where a link leads, seen from the page that holds it. Returns
//   { outside: true }            an address with a scheme, which this check does not follow
//   { path, fragment }           a path from the root of the repository, "" for the root itself
//   { problem }                  an address that cannot be read, or one that leaves the repository
export function resolve(page, target) {
  let t = target.trim();
  if (t.startsWith("<") && t.endsWith(">")) t = t.slice(1, -1).trim();
  if (SCHEME.test(t) || t.startsWith("//")) return { outside: true };
  const hash = t.indexOf("#");
  let file = hash < 0 ? t : t.slice(0, hash);
  let fragment = hash < 0 ? null : t.slice(hash + 1);
  const query = file.indexOf("?");
  if (query >= 0) file = file.slice(0, query);
  try {
    file = decodeURIComponent(file);
    if (fragment !== null) fragment = decodeURIComponent(fragment);
  } catch {
    return { problem: "is not written as an address: a % is not followed by two hex digits" };
  }
  if (file.includes("\\")) return { problem: "is written with a backslash. An address is written with /" };
  if (file === "") return { path: page, fragment };
  const names = file.startsWith("/") ? [] : page.split("/").slice(0, -1);
  for (const name of file.split("/")) {
    if (name === "" || name === ".") continue;
    if (name === "..") {
      if (!names.length) return { problem: "leads out of the repository" };
      names.pop();
    } else names.push(name);
  }
  return { path: names.join("/"), fragment };
}

// Holds every page against the tree. `pages` maps the path of a Markdown file to its text, and
// `files` lists every path of the repository, as git knows it. Returns the problems, each as
// { page, line, kind, text }, in the order of the pages, with the counts of what was read. The kind
// is "links" for a link, and "page" for a page that cannot be read to its end.
//
// A path is compared letter for letter. A link that differs from a file only in the case of its
// letters opens on Windows and on macOS, and not on Linux and not on GitHub.
export function check(pages, files) {
  const all = new Set(files);
  const folders = new Set([""]);
  for (const f of files) for (let i = f.indexOf("/"); i >= 0; i = f.indexOf("/", i + 1)) folders.add(f.slice(0, i));
  const folded = new Map([...all, ...folders].map((p) => [p.toLowerCase(), p]));
  const read = new Map([...pages].map(([page, text]) => [page, scan(text)]));
  const problems = [];
  let links = 0;
  let diagrams = 0;
  for (const [page, s] of read) {
    diagrams += s.diagrams.length;
    if (s.unclosed !== null) problems.push({ page, line: s.unclosed, kind: "page", text: "a code block or a comment opens here and is never closed, so the rest of the page is not read" });
    for (const d of s.dangling) problems.push({ page, line: d.line, kind: "links", text: `the link names [${d.label}], and the page has no line that says where that leads` });
    for (const l of s.links) {
      const to = resolve(page, l.target);
      if (to.outside) continue;
      links++;
      const say = (text) => problems.push({ page, line: l.line, kind: "links", text: `the link to ${l.target} ${text}` });
      if (to.problem) {
        say(to.problem);
        continue;
      }
      if (!all.has(to.path) && !folders.has(to.path)) {
        const near = folded.get(to.path.toLowerCase());
        say(near ? `differs from ${near} in the case of its letters, and so it does not resolve where letters count` : `does not resolve: the repository has no ${to.path}`);
        continue;
      }
      if (to.fragment === null || to.fragment === "") continue;
      const there = read.get(to.path);
      // A line of a file, as #L10 or #L10-L20, is an anchor of any file. Other anchors are those of a page.
      if (!there) {
        if (!/^L\d+(-L\d+)?$/.test(to.fragment) && to.path.toLowerCase().endsWith(".md")) say("leads to a page that this check did not read");
        continue;
      }
      if (/^L\d+(-L\d+)?$/.test(to.fragment)) continue;
      if (!there.anchors.has(to.fragment)) {
        const near = [...there.anchors].find((a) => a.toLowerCase() === to.fragment.toLowerCase());
        say(near ? `names the anchor #${to.fragment}, and the page has #${near}` : `does not resolve: ${to.path} has no heading with the anchor #${to.fragment}`);
      }
    }
  }
  return { problems, pages: read.size, links, diagrams, read };
}
