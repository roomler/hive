// Usage: node tools/ci/coverage.mjs relative <report> <out>
//        node tools/ci/coverage.mjs merge <folder> --expect <n> --scope <all | name,name,...> [--out <file>] [--floors <file>]
//
// Line coverage, as the test jobs measure it on each system, merged into one report and held
// against a floor per crate.
//
//   relative   rewrites the paths of one lcov report so that they start at the current folder, with
//              / between the names, and leaves out what lies outside it. A test job does this on
//              its own system, where the folder of the checkout is known.
//   merge      reads <folder>/<part>/lcov.info and <folder>/<part>/crates.txt for every part, where a
//              part is what one test job measured, writes the merged report, and holds every
//              measured crate against its floor in coverage.toml. A line counts as covered where
//              any system ran it. --expect is the number of parts, so that a part which never
//              arrived fails the check and does not pass as "nothing measured". --scope is what the
//              scope of the run chose, the crates that the change touches. Every part also says in
//              tested.json which slice of the tests of which crates it ran (tools/ci/cover.mjs), and
//              the merge holds that on each system the parts ran the tests of every measured crate,
//              each slice once, and that they measured what the scope chose. So a list of crates that
//              was lost on its way fails here, and no run passes without its tests.
//
// The coverage of a crate is that of the files under its src/ folder. A crate is held to its floor
// where its own tests and those of every crate that depends on it ran, which crates.txt says: `all`,
// or the names. A crate with fewer lines to measure than coverage.toml asks for is not judged.
// Ends with 0, with 1 where a crate is under its floor, with 2 where it could not run.
import fs from "node:fs";
import path from "node:path";
import { isMain } from "./main.mjs";

// Reads an lcov report into a map of file to { lines: line to hits, functions: name to { line, hits } }.
// Branches are not kept: the stable toolchain does not measure them.
export function parseLcov(text, into = new Map()) {
  let file = null;
  for (const raw of text.split(/\r?\n/)) {
    const at = raw.indexOf(":");
    const key = at < 0 ? raw : raw.slice(0, at);
    const rest = at < 0 ? "" : raw.slice(at + 1);
    if (key === "SF") {
      if (!into.has(rest)) into.set(rest, { lines: new Map(), functions: new Map() });
      file = into.get(rest);
    } else if (key === "end_of_record") file = null;
    else if (!file) continue;
    else if (key === "DA") {
      const [line, hits] = rest.split(",");
      file.lines.set(Number(line), (file.lines.get(Number(line)) || 0) + Number(hits));
    } else if (key === "FN") {
      // FN:<line>,<name>, and from lcov 2 on FN:<first line>,<last line>,<name>
      const m = rest.match(/^(\d+),(?:(\d+),)?(.*)$/);
      if (m && !file.functions.has(m[3])) file.functions.set(m[3], { line: Number(m[1]), hits: 0 });
    } else if (key === "FNDA") {
      const comma = rest.indexOf(",");
      const name = rest.slice(comma + 1);
      const f = file.functions.get(name) || { line: 0, hits: 0 };
      f.hits += Number(rest.slice(0, comma));
      file.functions.set(name, f);
    }
  }
  return into;
}

export function writeLcov(files) {
  const out = [];
  for (const name of [...files.keys()].sort()) {
    const f = files.get(name);
    out.push(`SF:${name}`);
    const functions = [...f.functions].sort((a, b) => a[1].line - b[1].line || (a[0] < b[0] ? -1 : 1));
    for (const [fn, v] of functions) out.push(`FN:${v.line},${fn}`);
    for (const [fn, v] of functions) out.push(`FNDA:${v.hits},${fn}`);
    out.push(`FNF:${functions.length}`, `FNH:${functions.filter(([, v]) => v.hits > 0).length}`);
    const lines = [...f.lines].sort((a, b) => a[0] - b[0]);
    for (const [line, hits] of lines) out.push(`DA:${line},${hits}`);
    out.push(`LF:${lines.length}`, `LH:${lines.filter(([, hits]) => hits > 0).length}`, "end_of_record");
  }
  return out.join("\n") + "\n";
}

// The paths of a report from the root of the checkout. Windows writes \ and may write the letter of
// the drive in either case. A file outside the root is no file of the repository and is left out.
export function relative(files, root) {
  const norm = (p) => p.replace(/\\/g, "/").replace(/^([A-Za-z]):/, (m, d) => `${d.toLowerCase()}:`);
  const base = norm(root).replace(/\/+$/, "") + "/";
  const out = new Map();
  for (const [name, f] of files) {
    const p = norm(name);
    if (p.startsWith(base)) out.set(p.slice(base.length), f);
    else if (!/^([a-z]:)?\//.test(p)) out.set(p.replace(/^\.\//, ""), f);
  }
  return out;
}

// Per crate, the lines of its src/ folder: { crate: { found, hit } }.
export function byCrate(files) {
  const crates = {};
  for (const [name, f] of files) {
    const m = name.match(/^crates\/([^/]+)\/src\//);
    if (!m) continue;
    const c = (crates[m[1]] ||= { found: 0, hit: 0 });
    c.found += f.lines.size;
    for (const hits of f.lines.values()) if (hits > 0) c.hit++;
  }
  return crates;
}

// Reads coverage.toml: `default = 80`, `smallest = 10`, and under [floor] one line per crate that
// has a floor of its own. It is no TOML parser. It reads these lines and comments, and refuses the rest.
export function parseFloors(text) {
  const floors = { default: null, smallest: null, crates: {} };
  let table = null;
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.replace(/#.*$/, "").trim();
    if (!line) return;
    const fail = (what) => {
      throw new Error(`coverage.toml, line ${i + 1}: ${what}`);
    };
    if (line === "[floor]") return void (table = "floor");
    const m = line.match(/^([A-Za-z0-9_-]+)\s*=\s*(\d{1,3})$/);
    if (!m) fail("a line is `default = <per cent>`, `smallest = <lines>`, `[floor]`, or `<crate> = <per cent>` under it");
    const value = Number(m[2]);
    // Outside of [floor] stand the two general values. `smallest` is a number of lines, and every
    // other value is a floor in per cent. Under [floor] a name is that of a crate, whatever it is.
    const general = table === null && (m[1] === "default" || m[1] === "smallest");
    if (!(general && m[1] === "smallest") && value > 100) fail("a floor is between 0 and 100 per cent");
    if (general) {
      if (floors[m[1]] !== null) fail(`${m[1]} is set twice`);
      floors[m[1]] = value;
    } else if (table === "floor") {
      if (Object.hasOwn(floors.crates, m[1])) fail(`${m[1]} is set twice`);
      floors.crates[m[1]] = value;
    } else fail(`${m[1]} stands outside of [floor]`);
  });
  if (floors.default === null) throw new Error("coverage.toml names no default floor");
  if (floors.smallest === null) throw new Error("coverage.toml names no `smallest`, the number of lines from which a crate is judged");
  return floors;
}

// Holds the measured crates against their floors. `measured` is "all" or a list of names. Returns
// the rows of the report, and the crates that are under their floor.
export function hold(crates, floors, measured) {
  const names = measured === "all" ? [...new Set([...Object.keys(crates), ...Object.keys(floors.crates)])].sort() : [...measured].sort();
  const rows = names.map((name) => {
    const c = crates[name] || { found: 0, hit: 0 };
    const floor = floors.crates[name] ?? floors.default;
    // A crate with fewer lines to measure than `smallest` is not judged: a floor in per cent says
    // nothing about a handful of lines, as the empty `main` of a skeleton is one.
    const percent = c.found ? (100 * c.hit) / c.found : null;
    const judged = c.found > 0 && c.found >= floors.smallest;
    return { name, ...c, percent, floor, judged, under: judged && percent < floor };
  });
  return { rows, under: rows.filter((r) => r.under) };
}

// The crates of the checkout, by the folders under crates/, whose names are those of their packages
// (tools/ci/crates.mjs holds it).
export const cratesIn = (top) => (fs.existsSync(top) ? fs.readdirSync(top).filter((d) => fs.existsSync(path.join(top, d, "Cargo.toml"))).sort() : []);

// Did the parts measure what the scope chose? `scope` and `measured` are "all" or a list of names,
// and `crates` are those of the checkout. A crate that the scope names and the checkout lacks was
// removed, and then every crate is measured. Returns what is wrong, or null.
export function outOfScope(scope, measured, crates) {
  if (measured === "all") return crates.length ? null : "The checkout holds no crate.";
  if (!measured.length) return "No crate was measured, though the scope of the run chose some.";
  if (scope === "all" || scope.some((name) => !crates.includes(name))) return `The scope of the run chose every crate, and the parts measured ${measured.join(", ")} alone.`;
  const missing = scope.filter((name) => !measured.includes(name));
  return missing.length ? `The scope of the run chose ${missing.join(", ")}, and no part measured that.` : null;
}

// Were the tests of each measured crate run on each system, every slice of them once? `parts` are
// { system, slice, slices, crates } of every part, with `crates` "all" or a list of names, and
// `measured` is the list of names. Returns one text for each crate and system where it is not so.
export function untested(parts, measured) {
  const problems = [];
  for (const system of [...new Set(parts.map((p) => p.system))].sort()) {
    const own = parts.filter((p) => p.system === system).map((p) => ({ ...p, crates: p.crates === "all" ? measured : p.crates }));
    for (const crate of [...new Set([...measured, ...own.flatMap((p) => p.crates)])].sort()) {
      const ran = own.filter((p) => p.crates.includes(crate));
      if (!measured.includes(crate)) problems.push(`${crate} on ${system}: its tests ran, and it is no crate that was measured`);
      else if (!ran.length) problems.push(`${crate} on ${system}: no part ran its tests`);
      else {
        const slices = ran.map((p) => p.slice).sort((a, b) => a - b);
        const of = ran[0].slices;
        if (ran.some((p) => p.slices !== of) || slices.length !== of || slices.some((slice, i) => slice !== i + 1)) problems.push(`${crate} on ${system}: the parts ran ${ran.map((p) => `slice ${p.slice} of ${p.slices}`).join(", ")} of its tests, and not each slice once`);
      }
    }
  }
  return problems;
}

const show = (p) => (p === null ? "nothing to measure" : `${(Math.floor(p * 10) / 10).toFixed(1)} %`);

if (isMain(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2);
  const option = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : undefined);
  const stop = (text) => {
    console.error(text);
    process.exit(2);
  };
  if (command === "relative" && rest.length === 2) {
    const files = relative(parseLcov(fs.readFileSync(rest[0], "utf8")), process.cwd());
    fs.writeFileSync(rest[1], writeLcov(files));
    console.log(`${files.size} ${files.size === 1 ? "file" : "files"} of the repository in ${rest[1]}.`);
  } else if (command === "merge" && rest[0] && !rest[0].startsWith("--")) {
    const expect = Number(option("--expect"));
    if (!Number.isInteger(expect) || expect < 1) stop("--expect is the number of parts that the test jobs sent.");
    const scope = option("--scope");
    if (!/^[A-Za-z0-9_-]+(,[A-Za-z0-9_-]+)*$/.test(scope || "") || scope === "none") stop("--scope is what the scope of the run chose: `all`, or the names of crates with a comma between them.");
    const parts = fs.existsSync(rest[0]) ? fs.readdirSync(rest[0]).filter((d) => fs.existsSync(path.join(rest[0], d, "lcov.info"))).sort() : [];
    if (parts.length !== expect) stop(`${expect} parts were expected and ${parts.length} are there${parts.length ? `: ${parts.join(", ")}` : ""}. A test job did not send its report.`);
    const files = new Map();
    const said = new Set();
    const ran = [];
    for (const part of parts) {
      parseLcov(fs.readFileSync(path.join(rest[0], part, "lcov.info"), "utf8"), files);
      const list = path.join(rest[0], part, "crates.txt");
      if (!fs.existsSync(list)) stop(`${part} does not say which crates it measured: crates.txt is missing.`);
      said.add(fs.readFileSync(list, "utf8").trim());
      const system = part.match(/^(.+)-\d+$/)?.[1];
      if (!system) stop(`${part} is no name of a part: it ends with the system and the number of the shard.`);
      let tested = null;
      try {
        tested = JSON.parse(fs.readFileSync(path.join(rest[0], part, "tested.json"), "utf8"));
      } catch {
        // Said below, with every other form that is not the one of cover.mjs.
      }
      if (!Number.isInteger(tested?.slice) || !Number.isInteger(tested.slices) || !(tested.crates === "all" || Array.isArray(tested.crates))) stop(`${part} does not say which tests it ran: tested.json is missing or cannot be read.`);
      ran.push({ system, slice: tested.slice, slices: tested.slices, crates: tested.crates });
    }
    if (said.size !== 1) stop(`The parts do not agree on the crates they measured: ${[...said].join(" | ")}.`);
    const [list] = said;
    const measured = list === "all" ? "all" : list.split(",").filter(Boolean);
    const crates = cratesIn("crates");
    const wrong = outOfScope(scope === "all" ? "all" : scope.split(","), measured, crates);
    if (wrong) stop(wrong);
    const left = untested(ran, measured === "all" ? crates : measured);
    if (left.length) stop(`The parts did not run the tests of every measured crate once on each system:\n${left.map((l) => `  ${l}`).join("\n")}`);
    let floors;
    try {
      floors = parseFloors(fs.readFileSync(option("--floors") || "coverage.toml", "utf8"));
    } catch (e) {
      stop(e.message);
    }
    const out = option("--out");
    if (out) {
      fs.mkdirSync(path.dirname(path.resolve(out)), { recursive: true });
      fs.writeFileSync(out, writeLcov(files));
    }
    const { rows, under } = hold(byCrate(files), floors, measured);
    const table = ["| Crate | Lines | Covered | Coverage | Floor |", "|---|---:|---:|---:|---:|", ...rows.map((r) => `| \`${r.name}\` | ${r.found} | ${r.hit} | ${r.under ? `**${show(r.percent)}**` : show(r.percent)} | ${r.judged ? `${r.floor} %` : "not judged"} |`)];
    const verdict = under.length ? `${under.length === 1 ? "One crate is" : `${under.length} crates are`} under the floor: ${under.map((r) => `${r.name} at ${show(r.percent)}, floor ${r.floor} %`).join("; ")}.` : rows.some((r) => r.judged) ? "Every judged crate is at or above its floor." : "No measured crate has enough lines to be judged.";
    const note = rows.some((r) => !r.judged) ? [`A crate with fewer than ${floors.smallest} lines to measure is not judged: coverage.toml.`, ""] : [];
    const text = [`Line coverage, merged from ${parts.length} parts. ${verdict}`, "", ...table, "", ...note].join("\n");
    console.log(text);
    if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Coverage\n\n${text}\n`);
    process.exit(under.length ? 1 : 0);
  } else stop("Usage: node tools/ci/coverage.mjs relative <report> <out>\n       node tools/ci/coverage.mjs merge <folder> --expect <n> --scope <all | name,name,...> [--out <file>] [--floors <file>]");
}
