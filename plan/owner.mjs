// The rules of the ownership map, plan/owners.toml: reading it, finding who owns a path, judging a change,
// saying what a block may add to the map itself, and checking the map against the plan, the tree and
// the manifests of the crates.
// Pure functions: nothing here reads a file or calls git. plan/owners.mjs does that.

// Reads the part of TOML the map uses: tables, lists of tables, strings and lists of strings.
// Anything else is refused, so that a slip in the map is an error and not a silent gap.
// With `spans`, a list, every entry is noted there with the table it stands in and where it starts
// and ends in the text: { table, key, start, end }.
export function parseToml(text, spans = null) {
  const root = {};
  let table = root;
  let tableName = null;
  let i = 0;
  const fail = (what) => {
    throw new Error(`line ${text.slice(0, i).split("\n").length}: ${what}`);
  };
  // spaces and comments, and with `lines` the ends of lines too
  const gap = (lines) => {
    for (;;) {
      const c = text[i];
      if (c === " " || c === "\t" || c === "\r" || (lines && c === "\n")) i++;
      else if (c === "#") while (i < text.length && text[i] !== "\n") i++;
      else return;
    }
  };
  const string = () => {
    const escapes = { '"': '"', "\\": "\\", n: "\n", t: "\t" };
    let out = "";
    for (i++; ; i++) {
      const c = text[i];
      if (c === undefined || c === "\n") fail("a string has to end on the line it starts on");
      if (c === '"') {
        i++;
        return out;
      }
      if (c !== "\\") out += c;
      else if (text[i + 1] in escapes) out += escapes[text[++i]];
      else fail(`unknown escape \\${text[i + 1]}`);
    }
  };
  const name = () => {
    if (text[i] === '"') return string();
    const bare = /[A-Za-z0-9_-]+/y;
    bare.lastIndex = i;
    const m = bare.exec(text);
    if (!m) fail("a name was expected");
    i += m[0].length;
    return m[0];
  };
  const value = () => {
    if (text[i] === '"') return string();
    if (text[i] !== "[") fail("a value is a string or a list of strings");
    i++;
    const list = [];
    for (;;) {
      gap(true);
      if (text[i] === "]") {
        i++;
        return list;
      }
      if (text[i] !== '"') fail("a list holds strings");
      list.push(string());
      gap(true);
      if (text[i] === ",") i++;
      else if (text[i] !== "]") fail("a comma or the end of the list was expected");
    }
  };
  const endOfLine = () => {
    gap(false);
    if (i < text.length && text[i] !== "\n") fail("one entry on a line");
  };
  for (;;) {
    gap(true);
    if (i >= text.length) return root;
    if (text[i] === "[") {
      const many = text[i + 1] === "[";
      i += many ? 2 : 1;
      gap(false);
      const n = name();
      gap(false);
      if (!text.startsWith(many ? "]]" : "]", i)) fail(`the name of table ${n} does not end`);
      i += many ? 2 : 1;
      if (many) {
        if (Object.hasOwn(root, n) && !Array.isArray(root[n])) fail(`${n} is a table and a list of tables`);
        if (!Object.hasOwn(root, n)) root[n] = [];
        root[n].push((table = {}));
      } else {
        if (Object.hasOwn(root, n)) fail(`[${n}] is there twice`);
        table = root[n] = {};
      }
      tableName = n;
      endOfLine();
    } else {
      const start = i;
      const k = name();
      gap(false);
      if (text[i] !== "=") fail(`= was expected after ${k}`);
      i++;
      gap(false);
      if (Object.hasOwn(table, k)) fail(`${k} is set twice`);
      table[k] = value();
      if (spans) spans.push({ table: tableName, key: k, start, end: i });
      endOfLine();
    }
  }
}

// Letters are compared without their case. A path that differs from another only in the case of its
// letters is the same file on Windows and on macOS.
const fold = (s) => s.normalize("NFC").toLowerCase();

// An entry of the map: a file, or `folder/**` for everything under a folder. `*` stands for one name.
// A word in brackets after it says which part of a file is meant, and takes no part in matching.
export function parsePattern(text) {
  const m = /^(\S+)(?: \((.+)\))?$/.exec(text);
  if (!m) throw new Error(`"${text}" is not a path`);
  if (!/^[\x21-\x7e]+$/.test(m[1])) throw new Error(`"${text}": a path in the map is written in plain ASCII`);
  const parts = m[1].split("/");
  const glob = parts[parts.length - 1] === "**";
  const body = glob ? parts.slice(0, -1) : parts;
  if (!body.length) throw new Error(`"${text}" names no file and no folder`);
  for (const s of body) {
    if (s === "" || s === "." || s === ".." || s === "**" || (s !== "*" && /[*?[\]\\]/.test(s))) throw new Error(`"${text}": a path is names with / between them, and a * stands for one whole name`);
  }
  // more exact first: a file before a folder, a deep folder before a shallow one, a name before a *
  const rank = [glob ? 0 : 1, body.length, body.filter((s) => s !== "*").length];
  return { text, pattern: m[1], note: m[2] || null, body, key: body.map(fold), glob, rank };
}

const fits = (p, names) => (p.glob ? names.length > p.key.length : names.length === p.key.length) && p.key.every((s, i) => s === "*" || s === names[i]);
const sameRank = (a, b) => a.rank.every((x, i) => x === b.rank[i]);
const outranks = (a, b) => {
  for (let i = 0; i < 3; i++) if (a.rank[i] !== b.rank[i]) return a.rank[i] > b.rank[i];
  return false;
};

// Is there a path that both patterns fit?
function overlap(a, b) {
  const n = Math.min(a.key.length, b.key.length);
  for (let i = 0; i < n; i++) if (a.key[i] !== "*" && b.key[i] !== "*" && a.key[i] !== b.key[i]) return false;
  if (a.key.length === b.key.length) return a.glob === b.glob;
  return (a.key.length < b.key.length ? a : b).glob;
}

// Does a pattern lie in a folder? A file does when it is under the folder, and a folder pattern does
// when it is the folder or is under it. The folder is a list of names.
const liesIn = (p, folder) => (p.glob ? p.key.length >= folder.length : p.key.length > folder.length) && folder.every((s, i) => s === "*" || p.key[i] === "*" || p.key[i] === fold(s));

// The map as the check uses it. Throws when the file does not hold together on its own.
// It keeps its text, and where the list of each block stands in it: `claim` holds a change to the
// text outside the list of its block.
export function parseMap(text) {
  let toml;
  const spans = [];
  try {
    toml = parseToml(text, spans);
  } catch (e) {
    throw new Error(`plan/owners.toml, ${e.message}`);
  }
  const map = build(toml);
  map.text = text;
  map.lists = Object.fromEntries(spans.filter((s) => s.table === "blocks").map((s) => [s.key, [s.start, s.end]]));
  return map;
}

// The text of the map without the list of one block, or null where it is not known. The ends of the
// lines count as one kind, so that a checkout which writes them its own way reads the same.
const textAround = (map, block) => {
  const at = map.lists && Object.hasOwn(map.lists, block) ? map.lists[block] : null;
  return typeof map.text === "string" && at ? (map.text.slice(0, at[0]) + map.text.slice(at[1])).replace(/\r\n/g, "\n") : null;
};

// The map with more paths in the list of one block. Throws when the result does not hold together.
const grant = (map, block, texts) => build({ ...map.source, blocks: { ...map.source.blocks, [block]: [...(map.source.blocks[block] || []), ...texts] } });

// The map from what its file says. `source` keeps that, so that `grant` can build the map again.
function build(toml) {
  const problems = [];
  const strings = (x) => Array.isArray(x) && x.every((s) => typeof s === "string");
  for (const k of Object.keys(toml)) if (!["scaffold", "open", "endings", "shared", "blocks"].includes(k)) problems.push(`unknown entry ${k}`);
  if (typeof toml.scaffold !== "string") problems.push("scaffold has to name a block");
  if (toml.open !== undefined && !strings(toml.open)) problems.push("open is a list of folders");
  // The endings of the files that may be new ground: those of source code. See `claim`.
  if (toml.endings !== undefined && !(strings(toml.endings) && toml.endings.every((e) => /^[a-z0-9]+$/.test(e)))) problems.push("endings is a list of the endings of source files, each in small letters and digits and without a dot");
  if (!Array.isArray(toml.shared)) problems.push("there is no [[shared]] entry");
  if (!toml.blocks || typeof toml.blocks !== "object" || Array.isArray(toml.blocks)) problems.push("there is no [blocks] table");
  if (problems.length) throw new Error("plan/owners.toml: " + problems.join("; "));

  const rules = new Map(); // by pattern
  const entry = (raw, where) => {
    let p;
    try {
      p = parsePattern(raw);
    } catch (e) {
      problems.push(`${where}: ${e.message}`);
      return null;
    }
    return p;
  };
  const folder = (raw, where) => {
    const p = entry(raw, where);
    if (p && (p.glob || p.note)) {
      problems.push(`${where}: "${raw}" has to name a folder, without ** and without a note`);
      return null;
    }
    return p;
  };
  // Where a block may add new ground to its own list. See `claim`.
  const open = (strings(toml.open) ? toml.open : []).map((raw) => folder(raw, "open")).filter(Boolean);
  const shared = toml.shared.map((s, n) => {
    const where = `shared entry ${n + 1}`;
    for (const k of Object.keys(s)) if (!["rule", "paths", "within"].includes(k)) problems.push(`${where}: unknown entry ${k}`);
    if (typeof s.rule !== "string" || !s.rule.trim()) problems.push(`${where}: no rule`);
    if (!strings(s.paths) || !s.paths.length) problems.push(`${where}: no paths`);
    if (s.within !== undefined && typeof s.within !== "string") problems.push(`${where}: within names one folder`);
    // With `within`, the paths are shared among the blocks that own a path in that folder, and not among all.
    const within = typeof s.within === "string" ? folder(s.within, where) : null;
    const paths = (strings(s.paths) ? s.paths : []).map((raw) => entry(raw, where)).filter(Boolean);
    for (const p of paths) {
      if (p.note) problems.push(`${where}: "${p.text}" has a note. Notes belong to a block's part of a file`);
      if (within && !liesIn(p, within.body)) problems.push(`${where}: ${p.pattern} does not lie in ${within.pattern}`);
      if (rules.has(p.pattern)) problems.push(`${where}: ${p.pattern} is there twice`);
      else rules.set(p.pattern, { ...p, kind: "shared", rule: s.rule, within, blocks: [] });
    }
    return { rule: s.rule, within, paths };
  });
  const blocks = {};
  for (const [id, list] of Object.entries(toml.blocks)) {
    if (!strings(list)) {
      problems.push(`${id}: a block has a list of paths`);
      continue;
    }
    blocks[id] = list.map((raw) => entry(raw, id)).filter(Boolean);
    const seen = new Set();
    for (const p of blocks[id]) {
      if (seen.has(p.pattern)) problems.push(`${id}: ${p.pattern} is there twice`);
      seen.add(p.pattern);
      const old = rules.get(p.pattern);
      if (old && old.kind === "shared") problems.push(`${id}: ${p.pattern} is shared and cannot belong to a block as well`);
      else if (old) old.blocks.push(id);
      else rules.set(p.pattern, { ...p, kind: "block", blocks: [id] });
    }
  }
  // Two patterns that fit the same path and are equally exact would leave its owner to chance.
  const all = [...rules.values()];
  for (let a = 0; a < all.length; a++) {
    for (let b = a + 1; b < all.length; b++) {
      if (sameRank(all[a], all[b]) && overlap(all[a], all[b])) problems.push(`${all[a].pattern} and ${all[b].pattern} fit the same paths, and neither is the more exact one`);
    }
  }
  // Two spellings of one name would be two folders on Linux and one folder on Windows and macOS.
  const spelt = new Map();
  const cased = new Set();
  for (const p of [...all, ...open]) {
    for (let n = 1; n <= p.body.length; n++) {
      const k = p.key.slice(0, n).join("/");
      const v = p.body.slice(0, n).join("/");
      if (!spelt.has(k)) spelt.set(k, v);
      else if (spelt.get(k) !== v) cased.add(`${spelt.get(k)} and ${v} differ only in the case of their letters`);
    }
  }
  problems.push(...cased);
  if (problems.length) throw new Error("plan/owners.toml does not hold together:\n  " + problems.join("\n  "));
  return { scaffold: toml.scaffold, open, endings: toml.endings || [], shared, blocks, rules: all, source: toml };
}

// The map says of a path whether it is a file or a folder, and a change cannot make it the other.
// A path is a folder where a pattern names it as one, or names something under it. It is a file
// where a pattern names it as a file. A `*` stands for a name that the map does not know, so a
// pattern says this only of a path whose last name it spells out: `crates/*/Cargo.toml` makes a
// folder of `crates` and a file of the manifest of every crate, and says nothing of what else
// stands in `crates`. `names` are the names of a path, without their case.
//
// A file in the place of a folder would shut the blocks of that folder out of it, and so would a
// folder in the place of a file. Git cannot merge the two, and the block that came second could not
// take the first away, because the path is not its own.
const spells = (r, names, n) => r.key.length >= n && r.key[n - 1] === names[n - 1] && r.key.slice(0, n - 1).every((s, i) => s === "*" || s === names[i]);
// The pattern that makes a folder of a path, or null. A folder that the map opens for new ground is
// a folder as well, before anything lies in it.
const folderAt = (map, names) =>
  map.rules.find((r) => (r.key.length > names.length || (r.glob && r.key.length === names.length)) && spells(r, names, names.length)) ||
  map.open.find((o) => spells(o, names, names.length)) ||
  null;
// The pattern that makes a file of a path above this one, or null.
function fileAbove(map, names) {
  for (let n = 1; n < names.length; n++) {
    const r = map.rules.find((x) => !x.glob && x.key.length === n && spells(x, names, n));
    if (r) return r;
  }
  return null;
}

// A file and a folder of one name, side by side, are one thing to the code around them: `x.rs` and
// `x/` are one module in Rust, and `./x` is one address for an import in the web UI. The name of a
// file counts without its endings, however many it has: `x.d.ts` stands beside the folder `x`, and
// beside the folder `x.d`.
const ONE_MODULE = "A file and a folder of one name are one module in Rust, and one address for an import in the web UI";
// The name of a file up to each of its dots. A dot at the start is a part of the name.
const stemsOf = (name) => {
  const out = [];
  for (let i = name.indexOf(".", 1); i !== -1; i = name.indexOf(".", i + 1)) out.push(name.slice(0, i));
  return out;
};
// The root of a crate, src/lib.rs or src/main.rs, is no module named lib or main, and the mod.rs of
// a folder is the module of that folder and none named mod. That holds in the crates and nowhere
// else: in the web UI, `./main` is one address for main.ts and for the folder main. Deeper in a
// crate, main.rs is the module main like any other file. `folder` holds the names of the folder
// that the file lies in and `name` the name of the file, both without their case.
const isRoot = (folder, name) => folder[0] === "crates" && (name === "mod.rs" || ((name === "lib.rs" || name === "main.rs") && folder.length === 3 && folder[2] === "src"));
// The names of the folders that a file is one module with, when such a folder stands beside it.
const besideOf = (folder, name) => (isRoot(folder, name) ? [] : stemsOf(name));

// The most exact pattern that fits a path, or null. `names` are the names of the path, without their case.
function fitOf(map, names) {
  let best = null;
  for (const r of map.rules) if (fits(r, names) && (!best || outranks(r, best))) best = r;
  return best;
}

// The folders that a file is one module with, where a pattern of the map names such a folder: for
// each of them the most exact pattern that names the folder itself, with the name of the folder.
function foldersBeside(map, names) {
  const folder = names.slice(0, -1);
  const out = [];
  for (const stem of besideOf(folder, names[names.length - 1])) {
    const at = [...folder, stem];
    let best = null;
    for (const r of map.rules) if (r.glob && r.key.length === at.length && r.key.every((s, i) => s === "*" || s === at[i]) && (!best || outranks(r, best))) best = r;
    if (best) out.push({ rule: best, stem });
  }
  return out;
}

// Who owns a path: the blocks of the most exact pattern that fits it, or the shared rule, or nobody.
// For a shared path, `among` holds the names of the folder it is shared in: only the blocks that
// own a path in that folder may touch it. Where `among` is empty, every block may.
//
// A file in a folder of the map goes with the folder beside it that bears its name, where a
// pattern of the map names that folder: in `cockpit/**`, `actions.ts` beside `actions/**` belongs
// to whoever `actions/**` belongs to, and not to the block of `cockpit/**`. The file and the folder
// are one module, so the block around them would otherwise write the module of another. `beside`
// is set for such a file. A pattern that names the file itself decides before that. A file that is
// one module with two folders of different owners, as `x.d.ts` is beside `x/**` and `x.d/**`,
// belongs to nobody. And a file that no pattern reaches stays nobody's: this rule moves a file
// from one owner to another, and gives nobody new ground.
//
// A file where the map has a folder, and a path under a file of the map, belong to nobody: see
// `folderAt`. That holds for every block, the one of the folder included. Who wants a file where a
// folder was changes the map, which is asked for.
//
// `gone` says that the path is being removed. What stands where it cannot is not kept there by the
// rule that refuses it: the block that the patterns give the path to may remove it. So a tree that
// came to hold such a path, by two changes that met, is put right by a change of a block.
export function ownerOf(map, path, gone = false) {
  const given = path.split("/");
  const names = given.map(fold);
  const above = gone ? null : fileAbove(map, names);
  if (above) return { kind: "none", why: `${above.pattern} is a file by the map, and nothing lies under a file` };
  const folder = gone ? null : folderAt(map, names);
  if (folder) return { kind: "none", why: `the map has a folder there, by ${folder.pattern}, and a file cannot stand in the place of a folder` };
  let best = fitOf(map, names);
  // the names that say in which folder a shared path is shared: those of the path
  let at = given;
  let beside = false;
  if (best && best.glob) {
    const found = foldersBeside(map, names);
    const whose = (r) => (r.kind === "shared" ? JSON.stringify([r.rule, r.within ? r.within.pattern : null]) : [...r.blocks].sort().join(" "));
    if (found.some((f) => f.rule.kind !== found[0].rule.kind || whose(f.rule) !== whose(found[0].rule))) {
      return { kind: "none", why: `it is one module with ${found.map((f) => f.rule.pattern).join(" and with ")}, and those have different owners` };
    }
    if (found.length) {
      best = found[0].rule;
      beside = true;
      // or those of the folder that the file goes with
      at = [...given.slice(0, -1), given[given.length - 1].slice(0, found[0].stem.length)];
    }
  }
  if (!best) return { kind: "none" };
  const more = beside ? { beside: true } : {};
  if (best.kind === "shared") return { kind: "shared", pattern: best.pattern, rule: best.rule, among: best.within ? at.slice(0, best.within.body.length) : [], ...more };
  return { kind: "block", pattern: best.pattern, blocks: best.blocks, ...more };
}

// The blocks that own a path in a folder. The folder is a list of names.
export const blocksIn = (map, folder) => Object.keys(map.blocks).filter((id) => map.blocks[id].some((p) => liesIn(p, folder))).sort();

// The patterns of a block as its ticket shows them. `with` holds the blocks a pattern is held in turn
// with. `inside` holds what lies in a folder of the block and is not its own: the more exact patterns
// of other blocks, and the shared ones, which have no blocks. A * of such a pattern is shown as the
// name it stands for in this folder.
export function ownsOf(map, id) {
  return (map.blocks[id] || []).map((p) => {
    const rule = map.rules.find((r) => r.pattern === p.pattern);
    const shown = (r) => r.body.map((s, i) => (s === "*" && rule.body[i] && rule.body[i] !== "*" ? rule.body[i] : s)).join("/") + (r.glob ? "/**" : "");
    const inside = map.rules.filter((r) => r !== rule && overlap(rule, r) && outranks(r, rule) && !r.blocks.includes(id)).map((r) => ({ pattern: shown(r), blocks: r.blocks }));
    return { pattern: p.pattern, note: p.note, text: p.text, with: rule.blocks.filter((x) => x !== id), inside };
  });
}

// The file that holds the map, as a path of the repository.
export const MAP = "plan/owners.toml";

// The files of an empty crate or an empty module. The block that made the skeleton may add one of
// them under a path that is not its own, and nothing else.
const EMPTY_PARTS = new Set(["Cargo.toml", "lib.rs", "main.rs", "mod.rs"]);
// Is a path such a file, by its name? The check reads these files of a change, and no other.
export const isPart = (path) => EMPTY_PARTS.has(path.slice(path.lastIndexOf("/") + 1));

// Is such a file empty? A Rust file is when every line of it is a `//` comment or names a module, and
// in main.rs the empty `fn main() {}`. No attribute passes: the text between two attributes on one
// line would be code. A manifest is empty when its lines stand in [package] and [lints] only: it
// names no dependency, and it has no other table.
// `name` is the name of the file, without its folder.
//
// This holds an honest change to its word, and it is no wall. The block that made the skeleton also
// holds the map, so a change in its name could write the path into its own list instead. What stands
// between that block and the code of another is the person's approval of every change in its name.
export function emptyPart(name, text) {
  if (typeof text !== "string") return false;
  const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  if (name === "Cargo.toml") {
    let table = null;
    for (const line of lines) {
      if (line.startsWith("#")) continue;
      const head = /^\[([a-z-]+)\]\s*(?:#.*)?$/.exec(line);
      if (line.startsWith("[")) {
        if (!head || !["package", "lints", "dependencies", "dev-dependencies", "build-dependencies"].includes(head[1])) return false;
        table = head[1];
      } else if (table !== "package" && table !== "lints") return false;
    }
    return table !== null;
  }
  const rust = /^(?:\/\/.*|(?:pub(?:\([a-z ]+\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*;)$/;
  return lines.every((l) => rust.test(l) || (name === "main.rs" && l === "fn main() {}"));
}

// The patterns of the map that are one module with a pattern, as `besideOf` says it: the files
// beside a folder, and what lies in a folder beside a file.
function twins(rules, p) {
  const last = p.key[p.key.length - 1];
  const beside = p.key.slice(0, -1);
  if (last === "*") return [];
  const sameFolder = (r) => beside.every((s, i) => s === "*" || r.key[i] === "*" || r.key[i] === s);
  // the files beside a folder
  if (p.glob) return rules.filter((r) => !r.glob && r.key.length === p.key.length && sameFolder(r) && besideOf(r.key.slice(0, -1), r.key[r.key.length - 1]).includes(last));
  // what lies in a folder beside a file
  const stems = besideOf(beside, last);
  return rules.filter((r) => stems.some((s) => liesIn(r, [...beside, s])));
}

// New ground is a module of the code or a folder of the block's own, and nothing that a tool reads
// by its name. So its names are plain: each starts with a letter or a digit and holds letters,
// digits, - and _. A file has one ending more, and that is one of the endings of source code that
// the map lists. This leaves out what the tools look for from the files around it: a settings file
// such as package.json, tsconfig.json or .npmrc, a folder such as __mocks__ or .cargo, a file such
// as vitest.config.ts. A file of that kind has a say over more than itself. In a folder that several
// blocks fill it would decide for the code of all of them, so there it is asked for. In a folder of
// the block's own it has a say over that folder alone.
// `names` are the names below the folder that is open, and `endings` the list of the map. Returns
// what is wrong, or null.
const PLAIN = /^[A-Za-z0-9][A-Za-z0-9_-]*$/;
function unplain(names, glob, endings) {
  const bad = (glob ? names : names.slice(0, -1)).find((n) => !PLAIN.test(n));
  if (bad !== undefined) return `a folder of new ground has a plain name: letters, digits, - and _, with a letter or a digit first. ${JSON.stringify(bad)} is not one`;
  if (glob) return null;
  const name = names[names.length - 1];
  const dot = name.indexOf(".");
  if (dot > 0 && PLAIN.test(name.slice(0, dot)) && endings.includes(name.slice(dot + 1))) return null;
  return `a file of new ground is a file of source code: a plain name and one ending${endings.length ? `, one of ${endings.map((e) => `.${e}`).join(", ")}` : ", and the map lists no ending, so new ground is a folder here"}. ${JSON.stringify(name)} is not one. What else a block adds goes into a folder of its own, or is asked for`;
}

// May a block change the map as a part of its own change? It may add new ground to its own list: a
// file or a folder that lies in one of the folders the map opens for it, in a crate (or in ui/) where
// the block owns a path already, that no pattern of the old map reaches, and that reaches around no
// pattern of the old map. Its names are plain, and a file is a file of source code: see `unplain`.
// It is no file where the map has a folder, and it lies under no file of the map: see `folderAt`.
// Every other change to the map needs a ticket, and that holds for its text as well: outside the
// list of the block, no comment, no space and no line moves. `base` is the map of the branch, `head`
// the map as the change leaves it. Both come from `parseMap`, with their text.
export function claim(base, head, block) {
  const problems = [];
  const added = [];
  if (base.scaffold !== head.scaffold) problems.push("it names another block as the one that made the skeleton");
  const openOf = (m) => JSON.stringify([m.open.map((p) => p.text), m.endings]);
  if (openOf(base) !== openOf(head)) problems.push("it changes where new ground is allowed");
  const sharedOf = (m) => JSON.stringify(m.shared.map((s) => [s.rule, s.within ? s.within.text : null, s.paths.map((p) => p.text).sort()]));
  if (sharedOf(base) !== sharedOf(head)) problems.push("it changes what is shared");
  for (const id of [...new Set([...Object.keys(base.blocks), ...Object.keys(head.blocks)])].sort()) {
    const was = base.blocks[id];
    const is = head.blocks[id];
    if (!was || !is) {
      problems.push(`it ${was ? "removes" : "adds"} the block ${id}`);
      continue;
    }
    const gone = was.filter((p) => !is.some((q) => q.text === p.text));
    const come = is.filter((p) => !was.some((q) => q.text === p.text));
    if (id !== block) {
      if (gone.length || come.length) problems.push(`it changes the paths of ${id}`);
      continue;
    }
    for (const p of gone) problems.push(`it takes ${p.text} away from ${id}`);
    for (const p of come) {
      const area = base.open.find((o) => p.body.length > o.body.length && o.body.every((s, i) => s === "*" || s === p.body[i]));
      // A name that the three systems do not hold alike would be ground that no change can stand on.
      const odd = oddPath(p.body.join("/"));
      // What the path is made of below the folder that is open: see `unplain`.
      const shape = area ? unplain(p.body.slice(area.body.length), p.glob, base.endings) : null;
      // A file where the map has a folder, or a path under a file of the map: see `folderAt`.
      const file = fileAbove(base, p.glob ? [...p.key, "a new file"] : p.key);
      const folder = p.glob ? null : folderAt(base, p.key);
      if (p.body.includes("*")) problems.push(`${p.pattern} has a *. New ground is one file or one folder`);
      else if (odd) problems.push(`${p.pattern}: ${odd}`);
      else if (!area) problems.push(`${p.pattern} is not under a folder where a block may add new ground${base.open.length ? `. Those are ${base.open.map((o) => o.pattern).join(", ")}` : ""}`);
      else {
        // The crate, or ui/: the folder above the one that is open.
        const unit = p.body.slice(0, area.body.length - 1);
        // A folder is free when no old pattern reaches a new file in it. No pattern holds a space, so
        // only a folder pattern or a * can fit this name.
        const reach = fitOf(base, (p.glob ? [...p.body, "a new file"] : p.body).map(fold));
        const around = p.glob ? base.rules.find((r) => liesIn(r, p.body)) : null;
        // A file and a folder of one name are one module, so the two cannot have two owners. This
        // asks more than `ownerOf` does of a file beside a folder: any path of another block in that
        // folder counts, and not only a pattern that names the folder.
        const others = (r) => r.kind === "shared" || r.blocks.some((x) => x !== id);
        const whose = (r) => (r.kind === "shared" ? "is shared" : r.kind === "block" ? `belongs to ${r.blocks.join(" and ")}` : "is open for new ground");
        const twin = twins(base.rules, p).find(others);
        if (!was.some((q) => liesIn(q, unit))) problems.push(`${id} owns no path in ${unit.join("/")} yet`);
        else if (reach) problems.push(`${p.pattern} ${whose(reach)} already, by ${reach.pattern}`);
        else if (around) problems.push(`${p.pattern} reaches around ${around.pattern}, which ${whose(around)}`);
        else if (twin) problems.push(`${p.pattern} is one module with ${twin.pattern}, which ${whose(twin)}. ${ONE_MODULE}`);
        else if (file) problems.push(`${p.pattern} lies under ${file.pattern}, which is a file by the map and ${whose(file)}`);
        else if (folder) problems.push(`${p.pattern} is a folder by the map: ${folder.pattern} ${whose(folder)}. A file cannot stand in the place of a folder`);
        else if (shape) problems.push(`${p.pattern}: ${shape}`);
        else added.push(p.text);
      }
    }
  }
  if (!problems.length && !added.length) problems.push(`it adds no path to ${block}`);
  if (!problems.length) {
    const was = textAround(base, block);
    if (was === null || was !== textAround(head, block)) problems.push(`it changes the map outside the list of ${block}. A block writes inside its own list, and every other line of the file stays as it is: its comments, its order and its spaces`);
  }
  return { ok: !problems.length, added, problems };
}

// The new ground of a change, on the map of the branch as it stands now. What the change does to the
// map has to be new ground and nothing else: `claim`. Returns the map of the branch with those paths
// in it, built from the map of the branch and from nothing else that the change wrote.
function newGround(head, base, block) {
  if (base === head) return { ok: false, problems: ["the map as the change has it is not known here. Name the map of the branch with --base-map, or the commits with --base and --head"] };
  const c = claim(base, head, block);
  if (!c.ok) return c;
  try {
    return { ok: true, added: c.added, map: grant(base, block, c.added) };
  } catch (e) {
    return { ok: false, problems: [e.message] };
  }
}

// Why a path cannot be a path of the repository, or null where it can.
//
// Windows, macOS and Linux do not hold every path alike. Windows has names it cannot hold: see
// `unfitName`. It may know a file or a folder with a long name under a second, short name as well,
// such as PROJEC~1 for projections: see `shortName`. And a letter outside ASCII may be a letter of
// its own on one system and fold onto another letter on the next. In each case the map could not
// say whose such a path is on every system.
//
// And a folder named node_modules is where an install puts its packages. Node, TypeScript and the
// bundler look for a package in the nearest folder of that name, from every file beside it and
// below it. One that was a part of the repository would decide which packages the code of every
// block around it is checked and built with, and neither the manifest of the web UI nor its lock
// file, which a reviewer reads, would show it. The install of `just ui` writes ui/node_modules,
// and git ignores it. Nothing under that name is a part of the repository, wherever it stands.
export function oddPath(path) {
  const names = path.split("/");
  const bad = names.find(unfitName);
  if (bad !== undefined) return `Windows cannot hold a file or a folder named ${JSON.stringify(bad)}`;
  const short = names.find(shortName);
  if (short !== undefined) return `Windows may take ${JSON.stringify(short)} for the short name of another file or folder`;
  if (!/^[\x20-\x7e]*$/.test(path)) return "a path is written in plain ASCII. Windows, macOS and Linux do not fold a letter outside it alike";
  if (names.some((n) => fold(n) === "node_modules")) return "node_modules is the folder that an install fills, and the tools take their packages from the nearest one. Nothing under that name is a part of the repository";
  return null;
}

// A change is a list of { status, path }, with the status letters of `git diff --name-status`: what
// merging it does to the branch that it is to be merged into. It may touch the paths of its block
// and the shared ones. A path that is shared within a folder is for the blocks that own a path in
// that folder, and for the block that made the skeleton. That block may also add the files of an
// empty crate or module under a path that is not its own. Whose a path is, is said by `ownerOf`.
//
// Two maps take part. `base` is the map of the branch, as that branch stands now. It decides who
// owns a path, because a change can write anything into its own copy of the map. `head` is the map
// as the merge of the change leaves it. It counts in two cases only. The block that holds the map
// file, by the map of the branch, may change the map, so its change is held against the map as it
// made it. And a block may add new ground to its own list: see `newGround`. Without `base` the
// branch has no map yet, and the map of the change decides.
//
// `read` gives the text of a file as the change leaves it, or null. It is asked for the files that
// the skeleton block adds under a path of another block, which have to be empty: see `emptyPart`.
// `out.by` says which map decided: "base", "head" or "none before".
export function judge(head, block, changes, base = null, read = null) {
  const out = { own: [], shared: [], added: [], claimed: [], foreign: [], nobody: [] };
  // The change to the map file, under the one spelling of its name. Any other spelling is a path
  // like every other, and belongs to the block that holds the plan.
  const change = changes.find((c) => c.path === MAP);
  let map = head;
  let claimed = false;
  let refused = null;
  out.by = "none before";
  if (base) {
    const holder = ownerOf(base, MAP);
    if (holder.kind === "block" && holder.blocks.includes(block)) out.by = "head";
    else {
      map = base;
      out.by = "base";
      if (change && change.status === "M") {
        const g = newGround(head, base, block);
        if (g.ok) {
          map = g.map;
          claimed = true;
          out.claimed.push(...g.added);
        } else refused = g.problems;
      }
    }
  }
  const mine = map.blocks[block] || [];
  const skeleton = block === map.scaffold;
  for (const c of changes) {
    const { status, path } = c;
    if (claimed && c === change) continue;
    // A path that cannot be a path of the repository has no owner: a name that the three systems do
    // not hold alike, a path under node_modules, a file where the map has a folder, a path under a
    // file of the map. Whoever the patterns give it to may remove it.
    const odd = status === "D" ? null : oddPath(path);
    if (odd) {
      out.nobody.push({ path, why: odd });
      continue;
    }
    const o = ownerOf(map, path, status === "D");
    if (o.kind === "none") out.nobody.push(o.why ? { path, why: o.why } : { path });
    else if (o.kind === "shared") {
      const unit = o.among;
      if (!unit.length || skeleton || mine.some((p) => liesIn(p, unit))) out.shared.push({ path, rule: o.rule });
      else out.foreign.push({ path, blocks: blocksIn(map, unit), pattern: o.pattern, among: unit.join("/"), ...(o.beside ? { beside: true } : {}) });
    } else if (o.blocks.includes(block)) out.own.push({ path });
    else {
      const part = skeleton && status === "A" && isPart(path);
      if (part && emptyPart(path.slice(path.lastIndexOf("/") + 1), read ? read(path) : null)) out.added.push({ path, blocks: o.blocks });
      else out.foreign.push({ path, blocks: o.blocks, pattern: o.pattern, ...(o.beside ? { beside: true } : {}), ...(c === change && refused ? { why: refused } : {}), ...(part ? { full: true } : {}) });
    }
  }
  out.ok = !out.foreign.length && !out.nobody.length;
  return out;
}

// The lines of a manifest that name a crate of Hive with a feature, under [dependencies] or
// [build-dependencies], also those of a target. A feature of a crate of Hive is for tests (#152).
//
// `readDependencies` refuses every form of a dependency but one line, `name = { path = "../name" }`,
// and so holds the rule on its own: a manifest that writes a dependency in another form is refused,
// with or without a feature. This reads the line loosely as well, in each form that a manifest can
// write a feature in, so that the problem says which rule the line breaks:
//   hive-core = { path = "../hive-core", features = ["testing"] }     one line, an inline table
//   [dependencies.hive-core]  with  features = ["testing"]             a table of its own
//   hive-core.features = ["testing"]                                   a dotted key
// A key may stand in quotes. The crate is the one that the dependency names: the name it stands
// under, its `package`, or the last name of its `path`. Lines under [dev-dependencies] are not
// read. `header` is called with the name of every table, `line` with every line in a table, `end`
// once at the end, and `featured` then holds { crate, line, table } for each such line.
function noteFeatures(crates) {
  const kinds = "dependencies|build-dependencies|dev-dependencies";
  const table = new RegExp(`^(?:target\\..+\\.)?(${kinds})$`);
  const tableOfOne = new RegExp(`(?:^|\\.)\\s*(${kinds})\\s*\\.\\s*(["']?)([A-Za-z0-9_-]+)\\2$`);
  const inline = /^(["']?)([A-Za-z0-9_-]+)\1\s*=\s*\{(.*)\}\s*(?:#.*)?$/;
  const dotted = /^(["']?)([A-Za-z0-9_-]+)\1\s*\.\s*(["']?)([A-Za-z0-9_-]+)\3\s*=\s*(.*)$/;
  const plain = /^(["']?)([A-Za-z0-9_-]+)\1\s*=\s*(.*)$/;
  const inner = (k) => new RegExp(`(?:^|,)\\s*(["']?)${k}\\1\\s*=\\s*(.*)$`);
  const stringOf = (v) => {
    const m = /^\s*["']([^"']*)["']/.exec(v);
    return m ? m[1] : null;
  };
  const featured = [];
  // the table at hand, outside [dev-dependencies]: its name, the dependency it is a table of, and
  // for each dependency the names of the crate it may be and its lines with `features`
  let at = null;
  const note = (dep, key, value, line) => {
    if (!at.deps.has(dep)) at.deps.set(dep, { names: new Set([dep]), lines: [] });
    const d = at.deps.get(dep);
    const s = value === null ? null : stringOf(value);
    if (key === "features") d.lines.push(line);
    else if (key === "package" && s !== null) d.names.add(s);
    else if (key === "path" && s !== null) d.names.add(s.replace(/[\\/]+$/, "").split(/[\\/]/).pop());
  };
  const close = () => {
    if (at) {
      for (const d of at.deps.values()) {
        const crate = [...d.names].find((n) => crates.has(n));
        if (crate) for (const line of d.lines) featured.push({ crate, line, table: at.name });
      }
    }
    at = null;
  };
  return {
    featured,
    header(name) {
      close();
      if (name === null) return;
      const all = table.exec(name);
      const one = all ? null : tableOfOne.exec(name);
      const kind = all ? all[1] : one ? one[1] : null;
      if (kind && kind !== "dev-dependencies") at = { name, one: one ? one[3] : null, deps: new Map() };
    },
    line(line) {
      if (!at) return;
      if (at.one) {
        const m = plain.exec(line);
        if (m) note(at.one, m[2], m[3], line);
        return;
      }
      const i = inline.exec(line);
      if (i) {
        note(i[2], null, null, line);
        for (const key of ["features", "package", "path"]) {
          const m = inner(key).exec(i[3]);
          if (m) note(i[2], key, m[2], line);
        }
        return;
      }
      const d = dotted.exec(line);
      if (d) note(d[2], d[4], d[5], line);
    },
    end: close,
  };
}

// What every crate takes from the workspace, in [package], as `key.workspace = true`.
const FROM_WORKSPACE = ["version", "edition", "rust-version", "license", "repository", "publish"];

// The manifest of a crate, line by line. It holds these tables and no other:
//   [package]                  the name, the description, and what comes from the workspace as `key.workspace = true`.
//                              Every crate has every one of these lines
//   [lints]                    `workspace = true`, in every crate
//   [features]                 one feature on a line
//   [package.metadata. ...]    what a tool reads
//   [dependencies], [dev-dependencies], [build-dependencies], and the same under [target. ...]
//   [[bin]]                    a name and a path inside the crate. `lint` allows it in the test kit only
// A dependency is one line, in one of two forms:
//   name.workspace = true              a crate from outside. Its version is set in the workspace manifest.
//                                      `name = { workspace = true, optional = true }` is the same, with more said
//   name = { path = "../name" }        another crate of Hive
// In the braces, `features`, `default-features` and `optional` may follow, and nothing else. A
// crate of Hive is named with `features` under [dev-dependencies] alone, which `lint` holds.
// Returns:
//   problems   the lines that keep to none of this
//   missing    the lines of [package] and [lints] that every crate has, and this one has not
//   links      the crates of Hive that this one is built from: its [dependencies]
//   build      the crates of Hive under its [build-dependencies]
//   bins       the number of its [[bin]] tables
//   featured   the lines that name a crate of Hive with a feature outside [dev-dependencies], each
//              as { crate, line, table }: see `noteFeatures`
//   defaults   the lines of [features] that turn a feature on by default: anything but `default = []`
// `crates` is the set of the crates of Hive, and `self` the name of this one, which is the name of
// its folder.
//
// This is no TOML parser, and it refuses what it cannot read. Every line is a comment, the name of
// a table it knows, or `name = value` with the name written plainly, and a value ends on its line.
// So nothing can be written where it does not look: under a name in quotes or with an escape, in a
// string that runs over several lines, in a table of a target, or before the first table.
//
// The tables that set what Cargo builds and tests, [lib], [[test]], [[bench]] and [[example]], are
// refused with the rest. Cargo finds the library, the tests and the examples of a crate by their
// folders, and a line in such a table could switch a test of another block off.
export function readDependencies(text, crates, self = null) {
  const problems = [];
  const links = [];
  const build = [];
  const seen = new Set();
  let bins = 0;
  const features = noteFeatures(crates);
  const defaults = [];
  // `default` in [features], with or without quotes, and what it turns on
  const byDefault = /^(["']?)default\1\s*=\s*(.*)$/;
  const nothing = /^\[\s*\]\s*(?:#.*)?$/;
  const kinds = "dependencies|dev-dependencies|build-dependencies";
  const dependencyTable = new RegExp(`^(?:target\\..+\\.)?(${kinds})$`);
  const tableOfOne = new RegExp(`(?:^|\\.)(?:${kinds})\\..`);
  const plain = { 1: /^(?:package|package\.metadata(?:\..+)?|features|lints)$/, 2: /^bin$/ };
  // `name = value`, with the name written plainly
  const entry = /^([A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*)\s*=\s*(\S.*)$/;
  const isTrue = /^true\s*(?:#.*)?$/;
  // one string, with no quote and no backslash in it
  const string = /^"([^"\\]*)"\s*(?:#.*)?$/;
  // a file inside the crate
  const inside = /^"(?!\/)(?![^"]*\.\.)[A-Za-z0-9_.\/-]+"\s*(?:#.*)?$/;
  const ruleOf = (table, key, value) => {
    if (table === "package") {
      const s = string.exec(value);
      if (key === "name") return s && (self === null || s[1] === self) ? null : `a crate is named after its folder${self === null ? "" : `, ${self}`}`;
      if (key === "description") return s ? null : "a description is one string in double quotes, with no quote and no backslash in it";
      if (FROM_WORKSPACE.some((k) => key === `${k}.workspace`) && isTrue.test(value)) return null;
      return `the lines of [package] are the name, the description, and what comes from the workspace as key.workspace = true: ${FROM_WORKSPACE.join(", ")}. They are the same in every crate, and B01 changes them`;
    }
    if (table === "lints") return key === "workspace" && isTrue.test(value) ? null : "the lint settings of a crate are those of the workspace: workspace = true, and nothing else";
    if (table === "bin") {
      if (key === "name") return string.test(value) ? null : "the name of a program is one string";
      if (key === "path") return inside.test(value) ? null : "the path of a program names a file inside the crate";
      return "a program of the test kit has a name and a path, and nothing else";
    }
    // [features] and [package.metadata]: what the code and the tools of the crate read
    return null;
  };
  // The two forms of a dependency, written out in full. What may follow in the braces is named, so
  // that a version or an address cannot ride along, in a string or under a key in quotes.
  const name = "([A-Za-z0-9_-]+)";
  const more = "(?:\\s*,\\s*(?:(?:optional|default-features)\\s*=\\s*(?:true|false)|features\\s*=\\s*\\[[^\\[\\]{}]*\\]))*\\s*,?\\s*";
  const end = "\\s*(?:#.*)?$";
  const outsideShort = new RegExp(`^${name}\\.workspace\\s*=\\s*true${end}`);
  const outsideLong = new RegExp(`^${name}\\s*=\\s*\\{\\s*workspace\\s*=\\s*true${more}\\}${end}`);
  const ownCrate = new RegExp(`^${name}\\s*=\\s*\\{\\s*path\\s*=\\s*"\\.\\./${name}"${more}\\}${end}`);
  // null before the first table, "plain" in a table without dependencies, "unknown" in a refused one
  let section = null;
  let table = null; // the name of a plain table
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    // A string that runs over several lines could hold the name of a table, and hide from this
    // check where the lines after it belong.
    if (line.includes('"""') || line.includes("'''")) {
      problems.push(`${JSON.stringify(line)}: a value ends on the line it starts on`);
      continue;
    }
    if (line.startsWith("[")) {
      const head = /^(\[\[?)\s*([^[\]]*?)\s*(\]\]?)\s*(?:#.*)?$/.exec(line);
      const name = head && head[1].length === head[3].length ? head[2] : null;
      const kind = name !== null && head[1].length === 1 ? dependencyTable.exec(name) : null;
      features.header(head && head[1].length === 1 ? name : null);
      table = null;
      if (kind) section = kind[1];
      else if (name !== null && plain[head[1].length].test(name)) {
        section = "plain";
        table = name.startsWith("package.metadata") ? "metadata" : name;
        if (name === "bin") bins++;
      } else {
        section = "unknown";
        if (name !== null && tableOfOne.test(name)) problems.push(`${line}: a dependency is written on one line, not as a table of its own`);
        else problems.push(`${line} is a table that this check does not know. It refuses what it cannot read`);
      }
      continue;
    }
    if (section === null) {
      problems.push(`${JSON.stringify(line)} stands before the first table. The manifest of a crate starts with [package]`);
      continue;
    }
    features.line(line);
    if (section === "unknown") continue;
    if (section === "plain") {
      const d = table === "features" ? byDefault.exec(line) : null;
      if (d && !nothing.test(d[2])) defaults.push(line);
      const m = entry.exec(line);
      const why = m ? ruleOf(table, m[1], m[2]) : "a line is `name = value`, with the name written plainly and the value on the same line";
      if (why) problems.push(`${JSON.stringify(line)} in [${table === "bin" ? "[bin]" : table === "metadata" ? "package.metadata" : table}]: ${why}`);
      else seen.add(`${table}.${m[1]}`);
      continue;
    }
    const outside = outsideShort.exec(line) || outsideLong.exec(line);
    if (outside) {
      // A crate of Hive that came in through the workspace would be a link that nothing here follows.
      if (crates.has(outside[1])) problems.push(`${JSON.stringify(line)}: ${outside[1]} is a crate of Hive, and it is named by its path: ${outside[1]} = { path = "../${outside[1]}" }`);
      continue;
    }
    const own = ownCrate.exec(line);
    if (own && own[1] === own[2] && crates.has(own[1])) {
      if (section === "dependencies") links.push(own[1]);
      else if (section === "build-dependencies") build.push(own[1]);
      continue;
    }
    problems.push(`${JSON.stringify(line)} is not a dependency line. A crate from outside is named as name.workspace = true, and a crate of Hive as name = { path = "../name" }`);
  }
  // What is the same in every crate has to be there in every crate. Without its [lints] table a
  // crate would be free of the lint settings of the workspace, and nothing else would say so.
  const missing = ["name", "description", ...FROM_WORKSPACE.map((k) => `${k}.workspace`)].filter((k) => !seen.has(`package.${k}`)).map((k) => `[package] has no ${k.endsWith(".workspace") ? `${k} = true` : k}. The lines of [package] are the same in every crate`);
  if (!seen.has("lints.workspace")) missing.push("there is no [lints] table with workspace = true. Every crate takes the lint settings of the workspace");
  features.end();
  return { problems, missing, links, build, bins, featured: features.featured, defaults };
}

// The feature resolvers of Cargo that keep the features that a crate names under
// [dev-dependencies] to the builds of its tests. Resolver "1" turns them on in every build of the
// crate, `cargo build --release` too, so that a feature for tests would be in the binary. A
// virtual workspace that names no resolver gets "1".
const RESOLVERS = ["2", "3"];
const DEV_FEATURES = `Resolver "1" turns on, in every build of a crate, the features that the crate names under [dev-dependencies], so that a feature for tests would be in the binary. ${RESOLVERS.map((r) => `"${r}"`).join(" and ")} keep them to the builds of its tests`;

// A line of TOML with the text of its strings replaced by _ and without its comment, as long as the
// line up to the comment, and how many more brackets it opens than it closes.
function masked(line) {
  let code = "";
  let open = 0;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (c === "#") break;
    if (c === '"' || c === "'") {
      let j = i + 1;
      while (j < line.length && line[j] !== c) j += c === '"' && line[j] === "\\" ? 2 : 1;
      j = Math.min(j, line.length);
      code += c + "_".repeat(j - i - 1) + (j < line.length ? c : "");
      i = j;
      continue;
    }
    if (c === "[" || c === "{") open++;
    if (c === "]" || c === "}") open--;
    code += c;
  }
  return { code, open };
}

// The manifest of the Cargo workspace, Cargo.toml at the root, as far as the resolver goes: it
// names one in [workspace], on one line `resolver = "3"`, and the check knows that resolver to keep
// the features of [dev-dependencies] out of a build. A `resolver` anywhere else does not count.
// Returns the problems.
//
// Like `readDependencies`, this refuses what it cannot read. A table and a key are named plainly,
// without quotes, and a string ends on its line, so that the resolver cannot stand under a name
// that this does not read as one. `resolver` written anywhere but on that line, as a key of another
// table, as a dotted key, or in an inline table, is refused: the line in [workspace] is the one
// place that decides.
export function readResolver(text) {
  const problems = [];
  const found = [];
  const how = 'The check reads the resolver from one line, resolver = "3" in [workspace], and refuses what it cannot read';
  const plain = /^[A-Za-z0-9_-]+(?:\s*\.\s*[A-Za-z0-9_-]+)*$/;
  const named = /(?:^|[{,.\s])["']?resolver["']?\s*=/;
  let table = []; // the names of the table at hand, or null in a table that is refused
  let shown = ""; // its name as the manifest writes it, in its brackets
  let depth = 0; // the brackets of a list that runs over several lines
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    if (line.includes('"""') || line.includes("'''")) {
      problems.push(`${JSON.stringify(line)}: a string ends on the line it starts on. ${how}`);
      continue;
    }
    const m = masked(line);
    if (depth > 0) {
      depth += m.open;
      if (named.test(line)) problems.push(`${JSON.stringify(line)}: a resolver counts in [workspace] alone. ${how}`);
      continue;
    }
    if (line.startsWith("[")) {
      const head = /^(\[\[?)\s*([^[\]]*?)\s*(\]\]?)$/.exec(m.code.trim());
      if (!head || head[1].length !== head[3].length || !plain.test(head[2])) {
        problems.push(`${JSON.stringify(line)}: a table is named plainly, without quotes. ${how}`);
        table = null;
        continue;
      }
      table = head[2].split(".").map((s) => s.trim());
      shown = `${head[1]}${head[2]}${head[3]}`;
      // A list of tables is no table of that name.
      if (head[1].length === 2) table.push("[]");
      if (table.includes("resolver")) problems.push(`${JSON.stringify(line)}: a resolver counts in [workspace] alone, as a line resolver = "3". ${how}`);
      continue;
    }
    const eq = m.code.indexOf("=");
    const key = eq < 0 ? "" : m.code.slice(0, eq).trim();
    if (!plain.test(key)) {
      problems.push(`${JSON.stringify(line)}: a line is \`name = value\`, with the name written plainly, without quotes. ${how}`);
      continue;
    }
    depth = m.open;
    if (table === null) continue;
    const path = [...table, ...key.split(".").map((s) => s.trim())];
    const value = line.slice(eq + 1).trim();
    if (table.length === 1 && table[0] === "workspace" && key === "resolver") found.push({ line, value });
    else if (path.includes("resolver") || named.test(value)) problems.push(`${JSON.stringify(line)}${table.length ? ` in ${shown}` : ""}: a resolver counts in [workspace] alone, as a line resolver = "3". ${how}`);
    else if (path.length === 1 && path[0] === "workspace") problems.push(`${JSON.stringify(line)}: [workspace] is a table of its own. ${how}`);
  }
  if (depth > 0) problems.push(`a list does not end. ${how}`);
  if (!found.length) problems.push(`[workspace] has no line resolver = "3", and a virtual workspace without one is resolved with resolver "1". ${DEV_FEATURES}. Write resolver = "3" in [workspace]`);
  for (const f of found.slice(1)) problems.push(`${JSON.stringify(f.line)} in [workspace]: the resolver is named twice. ${how}`);
  if (found.length === 1) {
    const { line, value } = found[0];
    const s = /^"([^"\\]*)"\s*(?:#.*)?$/.exec(value);
    if (!s) problems.push(`${JSON.stringify(line)} in [workspace]: the resolver is one string in double quotes. ${how}`);
    else if (s[1] === "1") problems.push(`${JSON.stringify(line)} in [workspace]: ${DEV_FEATURES}. Write resolver = "3"`);
    else if (!RESOLVERS.includes(s[1])) problems.push(`${JSON.stringify(line)} in [workspace]: the check does not know resolver "${s[1]}", nor whether it keeps the features of [dev-dependencies] out of a build, and it refuses what it does not know. Write resolver = "3", or, once "${s[1]}" is known to keep them out, add it to RESOLVERS in plan/owner.mjs`);
  }
  return problems;
}

// Can Windows not hold a file or a folder of this name? The names of its devices, with any ending,
// some characters, and a dot or a space at the end.
const DEVICE = /^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\..*)?$/i;
export const unfitName = (n) => DEVICE.test(n) || /[<>:"|?*\\\x00-\x1f]/.test(n) || /[. ]$/.test(n);
// Does a name look like the short name that Windows gives a file or a folder beside its long one?
// Those end with a ~ and a number, before the ending of the name: PROJEC~1, or OWNERS~1.TOM. On a
// disk that keeps short names, a path through such a name is a path into the other folder.
export const shortName = (n) => /~\d+(?:\.[^.]*)?$/.test(n);

// Checks the map against the plan and the tree. `world` gives:
//   blocks   the blocks of the plan, each with `id` and `accept`
//   before   (id) => the ids that have to be merged before that block starts
//   joins    (id) => the ids that block joins: it may start before they are merged and cannot finish before
//   files    every file of the repository, with / between the names
//   read     (path) => the text of a file, or null when it is not there
// Returns the problems as sentences. An empty list means the map holds.
export function lint(map, world) {
  const problems = new Set();
  const byId = Object.fromEntries(world.blocks.map((b) => [b.id, b]));
  const files = new Set(world.files);

  if (!byId[map.scaffold]) problems.add(`scaffold names ${map.scaffold}, which is not a block of the plan`);
  for (const id of Object.keys(map.blocks)) if (!byId[id]) problems.add(`${id} is not a block of the plan`);
  for (const b of world.blocks) if (!b.accept && !(map.blocks[b.id] || []).length) problems.add(`${b.id} owns no path`);

  // Blocks that hold a path in turn are never at work on it side by side: the plan puts one of them
  // first. Either the later block starts after the earlier one is merged, or it joins the earlier
  // one. A block that joins another is built against a contract and cannot finish before the other
  // is merged, and it leaves the path alone until then.
  const earlier = {};
  const mergedBefore = (id) => {
    if (earlier[id]) return earlier[id];
    earlier[id] = new Set();
    for (const d of [...world.before(id), ...(world.joins ? world.joins(id) : [])]) {
      earlier[id].add(d);
      for (const x of mergedBefore(d)) earlier[id].add(x);
    }
    return earlier[id];
  };
  for (const r of map.rules) {
    const known = r.blocks.filter((id) => byId[id]);
    for (let a = 0; a < known.length; a++) {
      for (let b = a + 1; b < known.length; b++) {
        if (!mergedBefore(known[a]).has(known[b]) && !mergedBefore(known[b]).has(known[a])) problems.add(`${r.pattern} belongs to ${known[a]} and ${known[b]}, and the plan puts neither of them first: they are built side by side, and neither joins the other`);
      }
    }
  }

  // A file and a folder of one name are one module, so the two have the same owners.
  for (const r of map.rules) {
    if (r.glob) continue;
    for (const t of twins(map.rules, r)) {
      const same = r.kind === "block" && t.kind === "block" && r.blocks.length === t.blocks.length && r.blocks.every((id) => t.blocks.includes(id));
      if (!same) problems.add(`${r.pattern} and ${t.pattern} have different owners. ${ONE_MODULE}`);
    }
  }

  // The map says of a path whether it is a file or a folder, and says one thing only.
  for (const r of map.rules) {
    const above = fileAbove(map, r.glob ? [...r.key, "a file"] : r.key);
    if (above) problems.add(`${r.pattern} lies under ${above.pattern}, which is a file by the map`);
    const folder = !r.glob && r.key[r.key.length - 1] !== "*" ? folderAt(map, r.key) : null;
    if (folder) problems.add(`${r.pattern} is a file, and ${folder.pattern} makes a folder of it`);
  }

  // Every path belongs to a block or is shared.
  for (const f of world.files) {
    const o = ownerOf(map, f);
    if (o.kind === "none") problems.add(`${f} belongs to nobody${o.why ? `: ${o.why}` : ""}`);
  }

  // A name that Windows cannot hold would leave the repository impossible to check out there. A
  // letter outside ASCII is not one letter on the three systems. A pattern is written in ASCII already.
  for (const f of world.files) {
    const odd = oddPath(f);
    if (odd) problems.add(`${f}: ${odd}`);
  }
  for (const r of map.rules) {
    const odd = oddPath(r.body.filter((n) => n !== "*").join("/"));
    if (odd) problems.add(`${r.pattern}: ${odd}`);
  }

  // Two paths that differ only in the case of their letters are one file on Windows and on macOS.
  const spelt = new Map();
  for (const f of world.files) {
    const names = f.split("/");
    for (let n = 1; n <= names.length; n++) {
      const v = names.slice(0, n).join("/");
      const k = fold(v);
      if (!spelt.has(k)) spelt.set(k, v);
      else if (spelt.get(k) !== v) problems.add(`${spelt.get(k)} and ${v} differ only in the case of their letters`);
    }
  }

  for (const r of map.rules) {
    const [top, crate, src, ...mods] = r.body;
    if (top === "crates" && crate !== undefined && crate !== "*" && !files.has(`crates/${crate}/Cargo.toml`)) {
      problems.add(`there is no crate ${crate}, and the map names paths in it`);
      continue;
    }
    // A shared file that is named has to be there. A block's file may still be to come.
    if (r.kind === "shared" && !r.glob && !r.body.includes("*") && !files.has(r.pattern)) problems.add(`${r.pattern} is shared, and there is no such file`);
    // A module that the map gives to a block is a folder with a mod.rs, or with a file of its name
    // beside it, named in the module above it. That is what keeps two blocks of one crate out of the
    // same file.
    if (r.kind !== "block" || !r.glob || top !== "crates" || src !== "src" || !mods.length || r.body.includes("*")) continue;
    const rootOf = (n) => {
      if (n === 0) return `crates/${crate}/src/lib.rs`;
      const dir = `crates/${crate}/src/${mods.slice(0, n).join("/")}`;
      return !files.has(`${dir}/mod.rs`) && files.has(`${dir}.rs`) ? `${dir}.rs` : `${dir}/mod.rs`;
    };
    for (let n = 1; n <= mods.length; n++) {
      const dir = `crates/${crate}/src/${mods.slice(0, n).join("/")}`;
      const [parent, root] = [rootOf(n - 1), rootOf(n)];
      if (!files.has(root)) {
        problems.add(`${dir}/mod.rs is missing: the map gives that folder to a block`);
        continue;
      }
      const text = world.read(parent);
      const named = new RegExp(`^[ \\t]*(?:pub(?:\\([^)]*\\))?[ \\t]+)?mod[ \\t]+${mods[n - 1]}[ \\t]*;`, "m");
      if (text === null || !named.test(text)) problems.add(`${parent} does not name the module ${mods[n - 1]}`);
      // A block plugs its module in where the module is named. So the file that names it is shared,
      // or it belongs to the block of the module.
      const below = ownerOf(map, root);
      // The file beside the folder is one module with it, so the two have one owner.
      if (n === mods.length && root === `${dir}.rs` && !(below.kind === "block" && [...below.blocks].sort().join() === [...r.blocks].sort().join())) {
        problems.add(`${root} is one module with the folder beside it, which belongs to ${r.blocks.join(" and ")}. The two have one owner`);
        continue;
      }
      const above = ownerOf(map, parent);
      if (below.kind === "block" && above.kind === "block" && !below.blocks.every((id) => above.blocks.includes(id))) {
        problems.add(`${parent} belongs to ${above.blocks.join(" and ")} and names the module ${mods[n - 1]} of ${below.blocks.join(" and ")}. A file that names the module of another block has to be shared`);
      }
    }
  }

  // The manifests of the crates keep to the rule of their shared entry, as far as a script can tell.
  const crates = world.files.map((f) => /^crates\/([^/]+)\/Cargo\.toml$/.exec(f)).filter(Boolean).map((m) => m[1]);
  // Hive is one program, built from crates/hive/src/main.rs. The test kit may hold programs for tests.
  const one = "Hive is one program, built from crates/hive/src/main.rs, and only the test kit holds programs for tests beside it";
  for (const c of crates) {
    const d = readDependencies(world.read(`crates/${c}/Cargo.toml`) || "", new Set(crates), c);
    for (const p of [...d.problems, ...d.missing]) problems.add(`crates/${c}/Cargo.toml: ${p}`);
    if (d.bins && c !== "hive-testkit") problems.add(`crates/${c}/Cargo.toml has a [[bin]] table. ${one}`);
    // The test kit is never linked into the binary. No crate is built from it, whether the binary
    // reaches that crate today or not: a rule that held only along the lines the binary follows
    // could be broken by two changes that each keep to it.
    if (d.links.includes("hive-testkit") || d.build.includes("hive-testkit")) problems.add(`crates/${c}/Cargo.toml names hive-testkit outside [dev-dependencies]. The test kit is for tests, and no crate is built from it, so that it is never linked into the binary`);
    // A feature of a crate of Hive is for tests (#152): the simulated clock and the seeded source of
    // randomness are behind one, and a binary built with them would pass every check. So a crate
    // names a feature of another crate of Hive under [dev-dependencies] alone, and no crate turns a
    // feature on by default: a feature is then on only where a manifest names it for its tests, or
    // a command names it. The test kit may name one anywhere, since nothing but a test is built
    // from it.
    if (c !== "hive-testkit") {
      for (const f of d.featured) problems.add(`crates/${c}/Cargo.toml names ${f.crate} with a feature outside [dev-dependencies], in [${f.table}]: ${JSON.stringify(f.line)}. A feature of a crate of Hive is for tests, and a crate names one under [dev-dependencies] alone, so that the binary is built without it. Name the feature on the line of ${f.crate} under [dev-dependencies]`);
    }
    for (const line of d.defaults) problems.add(`crates/${c}/Cargo.toml turns a feature on by default, in [features]: ${JSON.stringify(line)}. A feature of a crate of Hive is for tests, and it is on only where a manifest names it for its tests or a command names it. Write default = [], or no default`);
  }
  // Both rules hold only under a resolver that keeps the features of [dev-dependencies] to the
  // builds of the tests, and the manifest of the Cargo workspace names it for every crate.
  if (crates.length || files.has("Cargo.toml")) {
    const root = world.read("Cargo.toml");
    if (root === null) problems.add(`there is no Cargo.toml, and the crates of Hive are built in the Cargo workspace that it makes, with the resolver that it names. ${DEV_FEATURES}. Write Cargo.toml with resolver = "3" in [workspace]`);
    else for (const p of readResolver(root)) problems.add(`Cargo.toml: ${p}`);
  }
  // Cargo makes a program of every src/main.rs and of every file under src/bin, without being told.
  for (const f of world.files) {
    const m = /^crates\/([^/]+)\/src\/(main\.rs$|bin\/)/.exec(fold(f));
    if (m && m[1] !== "hive-testkit" && !(m[1] === "hive" && m[2] === "main.rs")) problems.add(`${f} would be a second program. ${one}`);
    // A manifest anywhere else is a crate that the rules above do not reach.
    if (/(?:^|\/)cargo\.toml$/.test(fold(f)) && f !== "Cargo.toml" && !/^crates\/[^/]+\/Cargo\.toml$/.test(f)) {
      problems.add(`${f}: a crate has a folder of its own under crates/, and its manifest is named Cargo.toml. This check does not read a manifest anywhere else, so it refuses it. A crate in another place is asked for with a contract change`);
    }
  }
  return [...problems];
}
