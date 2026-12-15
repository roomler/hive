// The shapes of what the harness wrote, and the diff of two of them (block B24, step 3).
//
// A shape is read from a fixture, which the scrubber of the test kit wrote: never from a
// recording. It holds, per surface and per kind of line, the places of the keys and the types of
// their values, and no value. A kind is read from a value that a rule keeps (`scrubbed.json`, the
// class `keep`, or `tool` for the name of a tool without `__`):
//
// | surface | kind |
// |---|---|
// | `hooks` | the point, and the name of the tool where the line holds one |
// | `status-line` | one kind |
// | `transcript` | `type`, and `/subtype` where the line holds one, as the probe of Hive's importer names a shape (`transcript::probe::SHAPES`) |
// | `telemetry` | the attribute `event.name` of a log record, whose attributes are its places and whose kinds of OTLP value are their types |
//
// Telemetry is read in the one form in which the adapter's scrub keeps it (block B13, the stage of
// `telemetry_scrub`): each attribute is `{"key": K, "value": {K': {<kind>: V}}}`, with K' the key
// with `_` for `.`, so that a rule names the value of each attribute by its key
// (`attributes[].value.event_name.stringValue`). An attribute in another form is refused: the
// canary guesses no form of a rule.
//
// A place is the path of a key as a rule of the scrubber writes it: keys joined by `.`, and `[]`
// after a key for the items of its list. A key that no rule names is an invented word, which
// differs between two scrubs, so it becomes `?` and is compared by its place and its type, with
// the most such keys that one line holds there. The rules are read as the scrubber reads them: a
// step `*` fits any key and names none, so a key below an invented word keeps its name where a rule
// names it after the `*`.
//
// Every fixture of a comparison is read under the rules of all of them ([`namingOf`]): a key keeps
// its name only where every one of their rules names it, and a value is a kind only where every
// one keeps it. So the base and the night name the same keys, a key that a later release's rules
// name and an earlier's did not is `?` on both sides, and its type and its count are compared
// with the base's `?` there.
//
// The diff of a night's fixture against the base holds only surfaces, places, kinds and types: no
// value, no invented word, nothing that the scrubber did not keep. The base of a surface is read
// from the fixtures of the adapter in the one layout `<folder>/release-<v>/<run>/`: the
// newest release that a line `fixtures` of the tested file names and that recorded the surface;
// of it, the run `canary` alone where it holds the surface, and else every run that does,
// together. A surface that the night recorded and no base holds is a change of its own, and so is
// a surface of the base of which the night holds no line. The kinds that the night must hold are
// those that the canary's own script makes the harness write on every night (`session.mjs`,
// `expectedKinds`), and those of the base's run of the canary, where the base holds one.

import fs from "node:fs";
import path from "node:path";
import { COUNTED_FILE, READ_FILE } from "./bench.mjs";
import { expectedKinds, prompts } from "./session.mjs";

/** The surfaces whose shapes the canary compares, by the file of a fixture that holds them. */
export const SURFACES = { "hooks.jsonl": "hooks", "status-line.jsonl": "status-line", "transcript.jsonl": "transcript", "telemetry.jsonl": "telemetry" };

/** The run of the canary among the runs of a release in the adapter's fixtures. */
export const CANARY_RUN = "canary";

/** The kinds that the canary's script makes the harness write on every night, as `<surface> <kind>`. */
export const SCRIPT_KINDS = expectedKinds(prompts({ file: READ_FILE, second: COUNTED_FILE }));

/**
 * The folders of the adapter's fixtures, from the root of the checkout, under which a release
 * recorded its runs as `release-<version>/<run>/`: the hooks and the status line are block B12's,
 * the transcripts and telemetry block B13's. A run of any of them stands for each surface whose
 * file it holds, so the fixture of a night whose shapes changed, which lands whole in B12's
 * folder as the run `canary`, stands for all four.
 */
export const FOLDERS = ["crates/hive-claude/fixtures/hooks", "crates/hive-claude/fixtures/transcripts", "crates/hive-claude/fixtures/telemetry"];

/** The order of the changes in a diff, by their names. */
const CHANGES = ["no base", "missing surface", "new kind", "missing kind", "new key", "missing key", "changed type", "more unnamed keys"];

/** The step of a place that stands for a key that no rule names. */
const UNNAMED = "?";

/** The path of a log record in a line of telemetry, an export request of OTLP. */
const RECORDS = ["resourceLogs", "[]", "scopeLogs", "[]", "logRecords", "[]"];

/** The path of an attribute of a log record. */
const ATTRIBUTE = [...RECORDS, "attributes", "[]"];

/**
 * The type of a value as JSON holds it; on the surface `telemetry`, the type of an attribute is
 * the kind of its value as OTLP names it (`stringValue`, `intValue`, `boolValue`, `doubleValue`,
 * `arrayValue`, `kvlistValue`, `bytesValue`).
 * @typedef {"null" | "boolean" | "number" | "string" | "list" | "object" | string} Type
 */

/**
 * The shape of one place of one kind: its types, in how many lines of the kind it stood, for
 * `?`, the most keys that one line held there, and its steps.
 * @typedef {{ types: Set<Type>, lines: number, most: number, steps: string[] }} Place
 */

/**
 * The shape of one kind of line of one surface.
 * @typedef {{ surface: string, kind: string, lines: number, places: Map<string, Place> }} KindShape
 */

/** The shapes of a fixture, by `<surface> <kind>`. @typedef {Map<string, KindShape>} Shapes */

/**
 * A change between two shapes. `was` and `now` are types, never values. A change of a whole
 * surface names no kind.
 * @typedef {{ change: "no base" | "missing surface" | "new kind" | "missing kind" | "new key" | "missing key" | "changed type" | "more unnamed keys",
 *   surface: string, kind: string | null, place: string | null, was: Type[] | null, now: Type[] | null }} Change
 */

/**
 * A rule of a fixture: its steps, and the class that it gives.
 * @typedef {{ steps: string[], class: string }} Rule
 */

/**
 * The type of a value as JSON holds it.
 * @param {unknown} value
 * @returns {Type}
 */
export function typeOf(value) {
  if (value === null) return "null";
  if (Array.isArray(value)) return "list";
  const type = typeof value;
  if (type === "boolean" || type === "number" || type === "string") return type;
  if (type === "object") return "object";
  throw new Error(`no value of JSON: ${type}`);
}

/**
 * The steps of a rule of the scrubber, as the kit reads them: `input.tool_input.file_path` is
 * three keys, `content[].text` a key, its items, and a key, `x[][]` a key and two steps of items,
 * and `[].id` the items of a line that is a list, and a key.
 * @param {string} rule
 * @returns {string[]}
 */
export function stepsOf(rule) {
  return rule.split(".").flatMap((part) => {
    let key = part;
    let items = 0;
    while (key.endsWith("[]")) {
      key = key.slice(0, -2);
      items += 1;
    }
    return [...(key === "" ? [] : [key]), ...Array(items).fill("[]")];
  });
}

/**
 * Whether the steps of a rule fit a path: as long, each key the same, a `*` any key, and `[]`
 * the items of a list.
 * @param {string[]} steps
 * @param {string[]} path
 */
const fits = (steps, path) => steps.length === path.length && steps.every((step, at) => (step === "[]" ? path[at] === "[]" : path[at] !== "[]" && (step === "*" || step === path[at])));

/**
 * Whether the rules name a key at a path, as the scrubber keeps a key: some rule names the key
 * itself at its depth, after steps that fit the keys above it. A step `*` fits any key above and
 * names none, and an item of a list is no key.
 * @param {string[][]} rules the steps of each rule
 * @param {string[]} path the steps of the key, items as `[]`
 * @returns {boolean}
 */
export function named(rules, path) {
  const depth = path.length - 1;
  const key = path[depth];
  if (depth < 0 || key === "[]" || key === "*") return false;
  const above = path.slice(0, depth);
  return rules.some((steps) => steps[depth] === key && fits(steps.slice(0, depth), above));
}

/**
 * The class that the first rule that fits a path gives it, or null where none does.
 * @param {Rule[]} rules
 * @param {string[]} path
 * @returns {string | null}
 */
const classOf = (rules, path) => rules.find((rule) => fits(rule.steps, path))?.class ?? null;

/**
 * Whether the rules keep a value as a word of the harness: the class `keep`, or the class `tool`
 * for the name of a tool without `__`.
 * @param {Rule[]} rules
 * @param {string[]} path
 * @param {string} value
 */
const keeps = (rules, path, value) => {
  const kind = classOf(rules, path);
  return kind === "keep" || (kind === "tool" && !value.includes("__"));
};

/** The place of a path of steps: keys joined by `.`, and `[]` after the key of a list. */
const placeOf = (/** @type {string[]} */ steps) => steps.reduce((text, step, at) => (step === "[]" ? `${text}[]` : at === 0 ? step : `${text}.${step}`), "");

/**
 * The rules of a fixture, from its `scrubbed.json`.
 * @param {unknown} scrubbed
 * @returns {Rule[]}
 */
export const rulesOf = (scrubbed) => {
  const rules = /** @type {any} */ (scrubbed)?.rules;
  if (/** @type {any} */ (scrubbed)?.scrubbed !== 2 || !Array.isArray(rules)) throw new Error("a fixture's scrubbed.json is of the form 2 of the scrubber, with its rules");
  return rules.map((rule) => {
    if (!Array.isArray(rule) || typeof rule[0] !== "string" || typeof rule[1] !== "string") throw new Error("a rule of scrubbed.json is a path and a class");
    return { steps: stepsOf(rule[0]), class: rule[1] };
  });
};

/**
 * How the fixtures of one comparison name keys and keep values: under the rules of every one of
 * them at once.
 * @typedef {{ names: (path: string[]) => boolean, kept: (path: string[], value: unknown) => string | null }} Naming
 */

/**
 * The naming of the fixtures of a comparison, from the rules of each ([`rulesOf`]): a key keeps
 * its name only where every set of rules names it, and a value is kept as a word of the harness
 * only where every set keeps it. What it found at a path is kept, since a fixture asks of the
 * same paths again and again.
 * @param {Rule[][]} sets
 * @returns {Naming}
 */
export function namingOf(sets) {
  if (sets.length === 0) throw new Error("a comparison reads one set of rules at least");
  const steps = sets.map((rules) => rules.map((rule) => rule.steps));
  /** @type {Map<string, boolean>} */
  const names = new Map();
  /** @type {Map<string, boolean>} */
  const keptAt = new Map();
  return {
    names(at) {
      const id = at.join("\u0000");
      let known = names.get(id);
      if (known === undefined) {
        known = steps.every((rules) => named(rules, at));
        names.set(id, known);
      }
      return known;
    },
    kept(at, value) {
      if (typeof value !== "string" || value === "") return null;
      const tool = value.includes("__");
      const id = `${tool ? "t" : "w"}\u0000${at.join("\u0000")}`;
      let known = keptAt.get(id);
      if (known === undefined) {
        known = sets.every((rules) => keeps(rules, at, value));
        keptAt.set(id, known);
      }
      return known ? value : null;
    },
  };
}

/**
 * What one line gives a kind: the types at each place, and for each place of `?`, the invented
 * words that stood there, so that the line counts its keys.
 * @typedef {{ types: Map<string, { types: Set<Type>, steps: string[] }>, words: Map<string, Set<string>> }} Seen
 */

/** @returns {Seen} */
const seen = () => ({ types: new Map(), words: new Map() });

/**
 * Notes one value of a line at a place.
 * @param {Seen} into
 * @param {string[]} steps
 * @param {Type} type
 * @param {string | null} word the key as the fixture holds it, where no rule names it
 */
const note = (into, steps, type, word) => {
  const place = placeOf(steps);
  const at = into.types.get(place) ?? { types: new Set(), steps };
  at.types.add(type);
  into.types.set(place, at);
  if (word !== null) into.words.set(place, (into.words.get(place) ?? new Set()).add(word));
};

/**
 * Walks a value of a line, noting the place and the type of every key and every item below it.
 * `path` is the path as the fixture holds it, which the rules fit, and `steps` the place, with
 * `?` for a key that the naming does not name.
 * @param {unknown} value
 * @param {string[]} path
 * @param {string[]} steps
 * @param {Naming} naming
 * @param {Seen} into
 */
const walk = (value, path, steps, naming, into) => {
  if (Array.isArray(value)) {
    for (const item of value) {
      note(into, [...steps, "[]"], typeOf(item), null);
      walk(item, [...path, "[]"], [...steps, "[]"], naming, into);
    }
  } else if (value !== null && typeof value === "object") {
    for (const [key, inner] of Object.entries(value)) {
      const name = key === "" || naming.names([...path, key]);
      const step = name ? key : UNNAMED;
      note(into, [...steps, step], typeOf(inner), name ? null : key);
      walk(inner, [...path, key], [...steps, step], naming, into);
    }
  }
};

/** The key under which the adapter's scrub stages the value of an attribute: its key with `_` for `.`. */
export const stagedKey = (/** @type {string} */ key) => key.replace(/\./g, "_");

/** Whether a value is an object of JSON with one key alone. */
const single = (/** @type {unknown} */ value) => value !== null && typeof value === "object" && !Array.isArray(value) && Object.keys(value).length === 1;

/**
 * The kind of OTLP value of an attribute in the staged form of the adapter's scrub: the one key of
 * the value under its staged key. An attribute in any other form is refused.
 * @param {any} attribute
 * @returns {Type}
 */
const otlpType = (attribute) => {
  const key = attribute?.key;
  const value = attribute?.value;
  const staged = typeof key === "string" && single(value) ? value[stagedKey(key)] : undefined;
  if (!single(staged)) throw new Error("a record of telemetry.jsonl of a fixture holds an attribute that is not in the staged form of the adapter's scrub, {\"key\": K, \"value\": {K': {<kind>: V}}}");
  return Object.keys(staged)[0];
};

/**
 * The kind of a log record: the value of its attribute `event.name`, where the naming keeps its key
 * and its value at `attributes[].value.event_name.stringValue`, or `?`.
 * @param {any} record
 * @param {Naming} naming
 * @returns {string}
 */
const eventOf = (record, naming) => {
  const attributes = Array.isArray(record?.attributes) ? record.attributes : [];
  const event = attributes.find((/** @type {any} */ a) => a?.key === "event.name" && naming.kept([...ATTRIBUTE, "key"], a.key) !== null);
  return naming.kept([...ATTRIBUTE, "value", stagedKey("event.name"), "stringValue"], event?.value?.[stagedKey("event.name")]?.stringValue) ?? UNNAMED;
};

/**
 * The units of a line of a surface, each with its kind and what it gives: the line itself, or on
 * the surface `telemetry`, each log record of the export request.
 * @param {string} surface
 * @param {unknown} line
 * @param {Naming} naming
 * @returns {{ kind: string, seen: Seen }[]}
 */
const unitsOf = (surface, line, naming) => {
  /** @type {any} */
  const at = line;
  if (surface === "telemetry") {
    const records = [];
    for (const resource of Array.isArray(at?.resourceLogs) ? at.resourceLogs : [])
      for (const scope of Array.isArray(resource?.scopeLogs) ? resource.scopeLogs : [])
        for (const record of Array.isArray(scope?.logRecords) ? scope.logRecords : []) records.push(record);
    return records.map((record) => {
      const into = seen();
      for (const attribute of Array.isArray(record?.attributes) ? record.attributes : []) {
        const key = naming.kept([...ATTRIBUTE, "key"], attribute?.key);
        note(into, [key ?? UNNAMED], otlpType(attribute), key === null ? String(attribute?.key) : null);
      }
      return { kind: eventOf(record, naming), seen: into };
    });
  }
  const into = seen();
  walk(line, [], [], naming, into);
  /** @type {string} */
  let kind = surface;
  if (surface === "hooks") {
    const point = naming.kept(["point"], at?.point) ?? UNNAMED;
    const tool = naming.kept(["input", "tool_name"], at?.input?.tool_name);
    kind = tool === null ? point : `${point} ${tool}`;
  } else if (surface === "transcript") {
    const type = naming.kept(["type"], at?.type) ?? UNNAMED;
    const subtype = naming.kept(["subtype"], at?.subtype);
    kind = subtype === null ? type : `${type}/${subtype}`;
  }
  return [{ kind, seen: into }];
};

/**
 * A fixture as the canary reads it: its `scrubbed.json`, and the text of each file of
 * [`SURFACES`] that it holds, by its name.
 * @typedef {{ scrubbed: unknown, files: Record<string, string> }} Fixture
 */

/**
 * The shapes of the files of a fixture, under its own rules and those of the other fixtures of
 * its comparison ([`namingOf`]), of the surfaces asked for.
 * @param {Fixture} fixture
 * @param {Rule[][]} [also] the rules of the other fixtures of the comparison
 * @param {string[]} [surfaces] the surfaces to read, all by default
 * @returns {Shapes}
 */
export function shapesOf(fixture, also = [], surfaces = Object.values(SURFACES)) {
  const naming = namingOf([rulesOf(fixture.scrubbed), ...also]);
  /** @type {Shapes} */
  const shapes = new Map();
  for (const [file, surface] of Object.entries(SURFACES)) {
    const text = fixture.files[file];
    if (text === undefined || !surfaces.includes(surface)) continue;
    for (const [number, line] of text.split("\n").entries()) {
      if (line.trim() === "") continue;
      let value;
      try {
        value = JSON.parse(line);
      } catch {
        throw new Error(`line ${number + 1} of ${file} of a fixture is no JSON`);
      }
      for (const unit of unitsOf(surface, value, naming)) {
        const id = `${surface} ${unit.kind}`;
        const shape = shapes.get(id) ?? { surface, kind: unit.kind, lines: 0, places: new Map() };
        shape.lines += 1;
        for (const [place, at] of unit.seen.types) {
          const was = shape.places.get(place) ?? { types: new Set(), lines: 0, most: 0, steps: at.steps };
          for (const type of at.types) was.types.add(type);
          was.lines += 1;
          was.most = Math.max(was.most, unit.seen.words.get(place)?.size ?? 0);
          shape.places.set(place, was);
        }
        shapes.set(id, shape);
      }
    }
  }
  return shapes;
}

/**
 * The shapes of a fixture beside the fixtures of a comparison, surface by surface: each surface
 * under its own rules and those of the fixtures that the comparison reads for that surface, as a
 * night is read beside its base ([`compareNight`]).
 * @param {Fixture} fixture
 * @param {Record<string, Rule[][]>} others the rules of the other fixtures, by surface
 * @returns {Shapes}
 */
export function shapesBeside(fixture, others) {
  /** @type {Shapes} */
  const shapes = new Map();
  for (const surface of Object.values(SURFACES)) for (const [id, shape] of shapesOf(fixture, others[surface] ?? [], [surface])) shapes.set(id, shape);
  return shapes;
}

/**
 * The shapes of several runs of a release as one: the places of a kind are those of any run, and
 * a place is in every line only where it is so in every run that holds the kind.
 * @param {Shapes[]} runs
 * @returns {Shapes}
 */
export function together(runs) {
  /** @type {Shapes} */
  const all = new Map();
  for (const run of runs) {
    for (const [id, shape] of run) {
      const into = all.get(id) ?? { surface: shape.surface, kind: shape.kind, lines: 0, places: new Map() };
      into.lines += shape.lines;
      for (const [place, at] of shape.places) {
        const was = into.places.get(place) ?? { types: new Set(), lines: 0, most: 0, steps: at.steps };
        for (const type of at.types) was.types.add(type);
        was.lines += at.lines;
        was.most = Math.max(was.most, at.most);
        into.places.set(place, was);
      }
      all.set(id, into);
    }
  }
  return all;
}

/** The types of a place, in a fixed order. */
const typesOf = (/** @type {Place} */ place) => [...place.types].sort();

/** Whether a place is that of a key that no rule names. */
const unnamed = (/** @type {Place} */ place) => place.steps.at(-1) === UNNAMED;

/** The places above a place, nearest last. */
const above = (/** @type {Place} */ place) => place.steps.slice(0, -1).map((_, at) => placeOf(place.steps.slice(0, at + 1)));

/** The surface and the kind of an id `<surface> <kind>`. */
const partsOf = (/** @type {string} */ id) => ({ surface: id.slice(0, id.indexOf(" ")), kind: id.slice(id.indexOf(" ") + 1) });

/**
 * The changes from the base to the night, both read under one naming ([`namingOf`]):
 * - a surface of which the night holds lines and the base none, which is not compared further, and
 *   a surface of the base of which the night holds no line;
 * - a kind that the night holds and the base does not, and a kind of `expected` that the night
 *   lacks, where a kind stands for its kinds with a tool as well (`hooks PreToolUse` for
 *   `hooks PreToolUse Read`), on a surface that the night recorded or that no base holds;
 * - a named place that is new, or in every line of the base's kind and in no line of the night's;
 * - a place whose types the base never held, and more keys at a `?` than the base held, where a
 *   `?` that the base lacks held none. A key that the night's rules name and the base's did not is
 *   `?` on both sides, so its type and its count are compared there.
 *
 * A `?` is never missing: fewer keys that no rule names is no finding. A night holds fewer types
 * than all the runs of the base together, so a type that the night lacks changes nothing. A place
 * below a new or a missing one is not named again.
 * @param {Shapes} base
 * @param {Shapes} night
 * @param {string[]} expected kinds as `<surface> <kind>`
 * @returns {Change[]}
 */
export function diff(base, night, expected) {
  /** @type {Change[]} */
  const changes = [];
  const surfaces = new Set([...base.values()].map((shape) => shape.surface));
  const recorded = new Set([...night.values()].map((shape) => shape.surface));
  for (const surface of recorded) if (!surfaces.has(surface)) changes.push({ change: "no base", surface, kind: null, place: null, was: null, now: null });
  for (const surface of surfaces) if (!recorded.has(surface)) changes.push({ change: "missing surface", surface, kind: null, place: null, was: null, now: null });
  for (const [id, now] of night) {
    if (!surfaces.has(now.surface)) continue;
    const was = base.get(id);
    const at = { surface: now.surface, kind: now.kind };
    if (was === undefined) {
      changes.push({ change: "new kind", ...at, place: null, was: null, now: null });
      continue;
    }
    const isNew = (/** @type {string} */ place) => now.places.has(place) && !was.places.has(place);
    for (const [place, shape] of now.places) {
      const before = was.places.get(place);
      if (above(shape).some(isNew)) continue;
      if (before === undefined) {
        changes.push({ change: unnamed(shape) ? "more unnamed keys" : "new key", ...at, place, was: null, now: typesOf(shape) });
        continue;
      }
      if (![...shape.types].every((type) => before.types.has(type))) changes.push({ change: "changed type", ...at, place, was: typesOf(before), now: typesOf(shape) });
      if (unnamed(shape) && shape.most > before.most) changes.push({ change: "more unnamed keys", ...at, place, was: typesOf(before), now: typesOf(shape) });
    }
    const missing = (/** @type {string} */ place) => {
      const shape = was.places.get(place);
      return shape !== undefined && !unnamed(shape) && shape.lines === was.lines && !now.places.has(place);
    };
    for (const [place, shape] of was.places) {
      if (missing(place) && !above(shape).some(missing)) changes.push({ change: "missing key", ...at, place, was: typesOf(shape), now: null });
    }
  }
  const held = (/** @type {string} */ id) => night.has(id) || [...night.keys()].some((kind) => kind.startsWith(`${id} `));
  for (const id of new Set(expected)) {
    const { surface, kind } = partsOf(id);
    if (!held(id) && (recorded.has(surface) || !surfaces.has(surface))) changes.push({ change: "missing kind", surface, kind, place: null, was: null, now: null });
  }
  const surfaceAt = (/** @type {string} */ surface) => Object.values(SURFACES).indexOf(surface);
  const text = (/** @type {string | null} */ a, /** @type {string | null} */ b) => ((a ?? "") < (b ?? "") ? -1 : (a ?? "") > (b ?? "") ? 1 : 0);
  return changes.sort((a, b) => surfaceAt(a.surface) - surfaceAt(b.surface) || text(a.kind, b.kind) || CHANGES.indexOf(a.change) - CHANGES.indexOf(b.change) || text(a.place, b.place));
}

/**
 * The diff as a table of Markdown for a ticket: one row per change, in a fixed order, with the
 * surface, the kind, the place and the types. It holds nothing that a change does not hold.
 * @param {Change[]} changes
 * @returns {string}
 */
export function render(changes) {
  const cell = (/** @type {string | null} */ text) => (text === null ? "" : `\`${text}\``);
  const rows = changes.map((c) => `| ${c.change} | ${c.surface} | ${cell(c.kind)} | ${cell(c.place)} | ${c.was?.join(", ") ?? ""} | ${c.now?.join(", ") ?? ""} |`);
  return ["| change | surface | kind | place | was | now |", "|---|---|---|---|---|---|", ...rows].join("\n");
}

/**
 * A fixture as a folder holds it: its `scrubbed.json`, and the text of each file of
 * [`SURFACES`] that it holds.
 * @param {string} folder
 * @returns {Fixture}
 */
export function fixtureAt(folder) {
  /** @type {Record<string, string>} */
  const files = {};
  for (const file of Object.keys(SURFACES)) {
    const at = path.join(folder, file);
    if (fs.existsSync(at)) files[file] = fs.readFileSync(at, "utf8");
  }
  return { scrubbed: JSON.parse(fs.readFileSync(path.join(folder, "scrubbed.json"), "utf8")), files };
}

/**
 * The base of each surface: the release of the newest line `fixtures` of the tested lines that
 * recorded the surface, and of its runs that did, each a folder of [`FOLDERS`] that holds
 * `scrubbed.json` and the file of the surface, the run `canary` alone where it is one of them,
 * and else all of them. A surface that no such release recorded has none. The canary reads no
 * other layout of the fixtures than `release-<v>/<run>/`.
 * @param {string} root the root of the checkout
 * @param {import("./release.mjs").TestedLine[]} tested the lines of the tested file, oldest first
 * @param {string[]} [folders] the folders of the fixtures, from the root
 * @returns {Map<string, { version: string, runs: string[] } | null>}
 */
export function basesOf(root, tested, folders = FOLDERS) {
  const fileOf = Object.fromEntries(Object.entries(SURFACES).map(([file, surface]) => [surface, file]));
  /** @type {Map<string, { version: string, runs: string[] } | null>} */
  const bases = new Map();
  for (const surface of Object.values(SURFACES)) {
    bases.set(surface, null);
    for (const line of [...tested].reverse()) {
      if (line.by !== "fixtures") continue;
      const runs = folders
        .map((folder) => path.join(root, folder, `release-${line.version}`))
        .filter((release) => fs.existsSync(release))
        .flatMap((release) =>
          fs
            .readdirSync(release, { withFileTypes: true })
            .filter((entry) => entry.isDirectory())
            .map((entry) => path.join(release, entry.name)),
        )
        .filter((run) => fs.existsSync(path.join(run, "scrubbed.json")) && fs.existsSync(path.join(run, fileOf[surface])))
        .sort();
      if (runs.length > 0) {
        const canary = runs.filter((run) => path.basename(run) === CANARY_RUN);
        bases.set(surface, { version: line.version, runs: canary.length > 0 ? canary : runs });
        break;
      }
    }
  }
  return bases;
}

/**
 * The base of a night: the shapes of the base of each surface, all its runs together, each read
 * under the rules of every run of that surface's base and those of `also`, which are the night's;
 * the rules of the runs of each surface's base, under which the night is read in turn; the kinds
 * that the night must hold of the runs `canary` of the bases; the release of the newest line
 * `fixtures` of the tested file, whose fixtures stand for a green night's release; and the release
 * of the base of each surface, null where no tested release recorded it.
 * @param {string} root the root of the checkout
 * @param {import("./release.mjs").TestedLine[]} tested
 * @param {string[]} [folders]
 * @param {Rule[][]} [also] the rules of the night
 * @returns {{ shapes: Shapes, rules: Record<string, Rule[][]>, expected: string[], like: string | null, bases: Record<string, string | null> }}
 */
export function baseOf(root, tested, folders = FOLDERS, also = []) {
  const bases = basesOf(root, tested, folders);
  /** @type {Map<string, Fixture>} */
  const read = new Map();
  const fixture = (/** @type {string} */ run) => {
    const at = read.get(run) ?? fixtureAt(run);
    read.set(run, at);
    return at;
  };
  /** @type {Shapes[]} */
  const parts = [];
  /** @type {Record<string, Rule[][]>} */
  const rules = {};
  /** @type {string[]} */
  const expected = [];
  for (const [surface, base] of bases) {
    if (base === null) continue;
    rules[surface] = base.runs.map((run) => rulesOf(fixture(run).scrubbed));
    const runs = base.runs.map((run) => shapesOf(fixture(run), [...rules[surface], ...also], [surface]));
    parts.push(together(runs));
    base.runs.forEach((run, at) => {
      if (path.basename(run) === CANARY_RUN) expected.push(...runs[at].keys());
    });
  }
  return {
    shapes: together(parts),
    rules,
    expected,
    like: [...tested].reverse().find((line) => line.by === "fixtures")?.version ?? null,
    bases: Object.fromEntries([...bases].map(([surface, base]) => [surface, base?.version ?? null])),
  };
}

/**
 * The comparison of a night's fixture with its base ([`baseOf`]), the night read beside it
 * ([`shapesBeside`]): the changes, with the kinds of the canary's script among those that the
 * night must hold, the release whose fixtures stand for a green night's release, and the release
 * of the base of each surface.
 * @param {string} root the root of the checkout
 * @param {import("./release.mjs").TestedLine[]} tested
 * @param {string} night the folder of the night's fixture
 * @param {string[]} [folders]
 * @param {string[]} [script] the kinds that the canary's script makes the harness write
 * @returns {{ changes: Change[], like: string | null, bases: Record<string, string | null> }}
 */
export function compareNight(root, tested, night, folders = FOLDERS, script = SCRIPT_KINDS) {
  const fixture = fixtureAt(night);
  const base = baseOf(root, tested, folders, [rulesOf(fixture.scrubbed)]);
  return { changes: diff(base.shapes, shapesBeside(fixture, base.rules), [...base.expected, ...script]), like: base.like, bases: base.bases };
}
