// Usage: node tools/ci/frozen.mjs [--base <rev>] [--head <rev>]
//
//   --base <rev>   the commit that the change lands on. Default: origin/main, or main where there
//                  is no remote
//   --head <rev>   the commit of the change. Default: HEAD
//
// The guard of the contract freeze of B07. It holds a change against the contracts that its base
// holds frozen. What it judges is what would land: git merges the change into its base in memory,
// as the ownership check does (plan/owners.mjs), and the guard holds the tree of that merge, the
// head below, against the tree of the base. So a change that left the base a while ago is held
// against the base of today. In the merge queue the commit that is about to land holds its base
// already, and the merge is that commit. What the base does not hold is not frozen: a file that the
// base lacks is new and free.
//
// It holds these:
// - The ledger, crates/hive-core/golden/ledger.txt. Every line of the base, its head of comments
//   included, stands unchanged in the head and in the order of the base. Lines may be added
//   anywhere, since hive-core adds a line in the order of its kinds, but not a second line for a
//   kind and a version that a line of the base names, which the test of hive-core refuses as well.
//   A line is read as that test reads it, with `str::lines` of Rust: the text is split at LF, a CR
//   right before the LF is dropped, and a final LF ends the last line.
// - The golden files of the events, every file in a folder under crates/hive-core/golden/. Each file
//   of the base stands in the head at its path, as a file, with the same bytes. A file that is gone
//   or renamed is refused. references.txt beside the ledger is not held: hive-core writes it anew
//   from its types when a kind is added.
// - The envelope of the exported event schema, crates/hive-core/schema/event.schema.json, as
//   `envelopeOf` says, but for the words that only describe (DESCRIBING).
// - The document of the API, crates/hive-api/openapi.json, by the rule above `documentProblems`.
// - The formats of the test kit: the version of a scenario, of a script of the fake harness and of
//   the views of a golden log, each read from the one line that declares it (FORMATS). Each stays
//   or rises. The content of the kit's logs is not frozen.
// The examples of the API are not held, for the reason above EXAMPLES.
//
// Ends with 0 where the change holds every frozen contract of its base, with 1 where it does not,
// and with 2 where the guard cannot judge: a commit that git does not have, a change that does not
// merge into its base, or a frozen file of the base that does not read. Every refusal names the
// file, the line or the member, what the base has and what the head has, and how such a change is
// made: as a contract change that only adds. docs/testing.md says the same for a reader.
//
// The gate (tools/ci/gate.mjs) runs it after the ownership check, on the same two commits and from
// the checkout of the main branch, so a change is never judged by a guard of its own. By hand it
// runs in any checkout, from the repository of the folder it is started in. It reads both commits
// from git and changes nothing in the repository: what git writes for the merge goes into a folder
// of its own, which is removed again. It needs git 2.38 or later.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { isMain } from "./main.mjs";

export const LEDGER = "crates/hive-core/golden/ledger.txt";
export const GOLDEN = "crates/hive-core/golden/";
// The examples of the API, which the guard leaves alone. They are the answers of the mock server
// for the seed log: the test of the kit holds them byte for byte to the code, and a change to
// hive-core makes them all again in order (the module doc of crates/hive-testkit/src/mock_api/mod.rs).
// Held byte for byte here as well, they would refuse a change that only adds, such as a new kind
// that the seed log writes or a view that gains a name. What a client holds to is the document of
// the API, and the guard holds that. The examples stay held by the ownership check, which lets a
// change to them through only with an approved contract change, and by the test of the kit.
export const EXAMPLES = "crates/hive-testkit/src/mock_api/examples/";
export const SCHEMA = "crates/hive-core/schema/event.schema.json";
export const DOCUMENT = "crates/hive-api/openapi.json";
// The formats of the test kit, each by the one line that declares its version, as
// `pub const VERSION: u32 = 1;`.
export const FORMATS = [
  { file: "crates/hive-testkit/src/scenario/mod.rs", name: "VERSION", what: "the version of a scenario" },
  { file: "crates/hive-testkit/src/fake/script.rs", name: "SCRIPT", what: "the version of a script of the fake harness" },
  { file: "crates/hive-testkit/src/mock_api/golden.rs", name: "FORMAT", what: "the format of the views of a golden log" },
];

// How a change of each contract is made. Every refusal ends with one of these.
export const HOW = {
  ledger: "A line of the ledger is never changed once written, and keeps its place. A kind whose form changes gets a new version, whose line `HIVE_GOLDEN=add cargo test -p hive-core` adds among the others, in a contract change that only adds.",
  golden: "A golden file is written once and never again. A kind whose form changes gets a new version, whose golden file `HIVE_GOLDEN=add cargo test -p hive-core` writes beside the others, in a contract change that only adds.",
  envelope: "The envelope is what the schema says of every event, and it stays as it is but for its words that only describe. Events grow by a new kind or a new version of a kind, a branch of `oneOf` and entries of `$defs` beside the others, in a contract change that only adds.",
  keep: "A member of the base keeps its value. The document grows by a contract change that only adds, such as a route, an optional parameter, a name in an answer or a value in an open list of an answer, and that raises the revision.",
  request: "A request asks nothing more of a client of the base. It grows by what such a client may leave out, an optional name or parameter, or by a new route, in a contract change that only adds.",
  answer: "An answer gives a client of the base only what it reads. A new value goes into a list of values that has `other`, and a new shape into a new name or a new route, in a contract change that only adds.",
  security: "A client of the base keeps its way in: a route may take one more credential, and a route that takes none goes on taking none. Such a change is a contract change that only adds.",
  version: "The revision is `REVISION` in crates/hive-api/src/contract/mod.rs. A contract change that adds to the document raises it by one in the same change, and the major stays.",
  format: "A format of the test kit keeps its version or raises it, in the one line that declares it, and a later version is read beside the earlier ones, in a contract change that only adds.",
};

const maxBuffer = 256 * 1024 * 1024;

// What leaves the guard without an answer, as opposed to a refusal.
class Unjudged extends Error {}

// What git said went wrong, on one line: its first line that names an error, or else its last one.
const saidBy = (e) => {
  const lines = String(e?.stderr || e?.message || "").split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  return lines.find((l) => /^(?:fatal|error):/.test(l)) || lines[lines.length - 1] || "";
};

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
// A value as JSON with the members of every object sorted, so two values are the same where this is.
const sorted = (v) => (Array.isArray(v) ? v.map(sorted) : isObject(v) ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, sorted(v[k])])) : v);
export const canon = (v) => (v === undefined ? "undefined" : JSON.stringify(sorted(v)));
// A value as a refusal shows it: JSON, cut short.
const show = (v, most = 160) => {
  const text = v === undefined ? "nothing" : JSON.stringify(v);
  return text.length > most ? `${text.slice(0, most - 3)}...` : text;
};
// The values of the base and of the head as a refusal shows them. Two texts are shown from a little
// before the first character in which they differ, so that a long text shows where it changed.
const two = (b, h) => {
  if (typeof b !== "string" || typeof h !== "string") return [show(b), show(h)];
  let i = 0;
  while (i < b.length && i < h.length && b[i] === h[i]) i++;
  const from = Math.max(0, i - 40);
  const cut = (s) => JSON.stringify(`${from > 0 ? "..." : ""}${s.slice(from, from + 100)}${s.length > from + 100 ? "..." : ""}`);
  return [cut(b), cut(h)];
};
// A place in a JSON value as a JSON pointer.
export const pointer = (at) => (at.length ? `/${at.map((t) => String(t).replace(/~/g, "~0").replace(/\//g, "~1")).join("/")}` : "/");
const tokensOf = (ref) => (typeof ref === "string" && ref.startsWith("#/") ? ref.slice(2).split("/").map((t) => t.replace(/~1/g, "/").replace(/~0/g, "~")) : null);

// ---- the ledger

// The lines of a text as `str::lines` of Rust gives them, which is how hive-core reads the ledger:
// split at LF, a CR right before the LF dropped, and no last line after a final LF.
export function linesOf(text) {
  const pieces = text.split("\n");
  const last = pieces.pop();
  return [...pieces.map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l)), ...(last === "" ? [] : [last])];
}

// The kind and the version that a line names, as hive-core reads a line of the ledger (`line_of` in
// crates/hive-core/src/event/golden.rs): five fields split at single spaces, a version that reads
// as a u32, and two SHA-256 in lowercase hexadecimal. A comment, or any other line, names none.
export function ledgerLineOf(text) {
  const fields = text.split(" ");
  if (fields.length !== 5) return null;
  const [family, kind, version, schema, golden] = fields;
  const hash = /^[0-9a-f]{64}$/;
  if (!/^\+?\d+$/.test(version) || Number(version) > 4294967295 || !hash.test(schema) || !hash.test(golden)) return null;
  return { family, kind, version: Number(version), key: `${kind} v${Number(version)}` };
}

const quoted = (line, most = 200) => (line === "" ? "an empty line" : `\`${line.length > most ? `${line.slice(0, most - 3)}...` : line}\``);

// Holds the ledger of the head against the ledger of the base. Returns the refusals.
export function ledgerProblems(baseText, headText, file = LEDGER) {
  const base = linesOf(baseText);
  const head = linesOf(headText);
  // Each line of the base is looked for in the head after the line of the base before it. Taking
  // the first such line in the head finds every line of the base in order wherever that can be done.
  const used = new Array(head.length).fill(false);
  const found = [];
  let from = 0;
  for (const line of base) {
    const at = head.indexOf(line, from);
    found.push(at);
    if (at !== -1) {
      used[at] = true;
      from = at + 1;
    }
  }
  const problems = [];
  base.forEach((line, k) => {
    if (found[k] !== -1) return;
    // The line stands elsewhere, out of the order of the base.
    const moved = head.findIndex((h, i) => !used[i] && h === line);
    if (moved !== -1) {
      used[moved] = true;
      problems.push(`${file}, line ${k + 1}: the base has ${quoted(line)} there, and the head has it as line ${moved + 1}, out of the order of the base. ${HOW.ledger}`);
      return;
    }
    // A line of the head in its place names the same kind and version: the line was changed.
    const key = ledgerLineOf(line)?.key;
    const changed = key ? head.findIndex((h, i) => !used[i] && ledgerLineOf(h)?.key === key) : -1;
    if (changed !== -1) {
      used[changed] = true;
      problems.push(`${file}, line ${k + 1}: the base has ${quoted(line)}, and the head has ${quoted(head[changed])} in its place, as line ${changed + 1}. ${HOW.ledger}`);
      return;
    }
    problems.push(`${file}, line ${k + 1}: the base has ${quoted(line)}, and the head does not have it. ${HOW.ledger}`);
  });
  // A line that the head adds may not name a kind and a version that a line of the base names.
  const named = new Map();
  base.forEach((line, k) => {
    const key = ledgerLineOf(line)?.key;
    if (key && !named.has(key)) named.set(key, k);
  });
  head.forEach((line, i) => {
    if (used[i]) return;
    const key = ledgerLineOf(line)?.key;
    if (key && named.has(key)) {
      const k = named.get(key);
      problems.push(`${file}, line ${i + 1} of the head: ${quoted(line)} is a second line for ${key}, which line ${k + 1} of the base names as ${quoted(base[k])}. ${HOW.ledger}`);
    }
  });
  return problems;
}

// ---- the words that only describe

// The words of a schema that only describe: those that hive-core leaves out of the canonical text
// of a kind's schema, whose hash the ledger holds (`DESCRIBING` in
// crates/hive-core/src/event/golden.rs), so that the guard and the ledger agree on what describes
// and what states. Such a word may change, come or go, in the envelope of the event schema and in
// the document of the API, though a document that differs in one still raises its revision. A
// description is read by people and by no client. The generator of the document rewrites one where
// the API only gains: the list of the codes of a refusal in its description, or the text "Reserved"
// of a resource that becomes served. And `Source`, whose description names the sources of an open
// set, gains a name in its description when a source is added. Every other word states, as it does
// in the canonical text, `deprecated` included.
export const DESCRIBING = ["description", "title", "examples", "$comment"];

// The members of a schema that hold a map of names to schemas, one schema, or a list of schemas.
const SCHEMA_MAPS = ["properties", "patternProperties", "$defs", "dependentSchemas"];
const SCHEMA_ONE = ["items", "additionalProperties", "unevaluatedProperties", "unevaluatedItems", "contains", "propertyNames", "not", "if", "then", "else", "contentSchema"];
const SCHEMA_LISTS = ["allOf", "anyOf", "oneOf", "prefixItems"];

// A schema without the words that only describe: the words of DESCRIBING are left out of the schema
// and of every schema in it, as hive-core leaves them out of the canonical text of a kind. A name
// under `properties` or `$defs` is no word, and nor is a member of a value, such as that of `const`,
// `enum` or `default`: both stay.
export function bare(schema) {
  if (!isObject(schema)) return schema;
  const kept = {};
  for (const [key, value] of Object.entries(schema)) {
    if (DESCRIBING.includes(key)) continue;
    if (SCHEMA_MAPS.includes(key) && isObject(value)) kept[key] = Object.fromEntries(Object.entries(value).map(([name, inner]) => [name, bare(inner)]));
    else if (SCHEMA_LISTS.includes(key) && Array.isArray(value)) kept[key] = value.map(bare);
    else if (SCHEMA_ONE.includes(key)) kept[key] = bare(value);
    else kept[key] = value;
  }
  return kept;
}

// ---- the envelope of the event schema

// The envelope of the exported event schema: what the schema says of every event, and not of a
// kind. It is
// - every member of the root of the schema but `oneOf` and `$defs`. At the freeze these are
//   `$schema`, `title`, `type`, `properties`, which holds the members of every event with the type
//   of each, and `required`, the list of the members that every event has;
// - every entry of `$defs` that those members reach through `$ref`, directly or through another
//   such entry. At the freeze these are Actor, AgentId, EventId, KindName, NodeId, PersonId,
//   ProjectId, RuleName, RunId, ScheduleName, SessionId, Source, Timestamp, TurnId and Version.
// The branches of `oneOf`, one for each kind with its name, its version and its data, and the other
// entries of `$defs`, the data of the kinds and the types that only the data reaches, are the kinds
// and not the envelope. So a new kind, or a new version of a kind, which adds a branch or changes its
// own branch and its own entries, leaves the envelope as it is. The envelope is compared as JSON
// values, every name of a type included, since a reader may know a type by its name, and without
// the words that only describe, which `bare` leaves out of the root and of every type. The order of
// the members of an object counts for nothing, and so does the order of a list whose order says
// nothing (UNORDERED).
// Returns { members, types }: the members of the root, and the entries of `$defs` by name, with
// `undefined` for a name that a `$ref` reaches and `$defs` does not hold.
export function envelopeOf(schema) {
  const members = {};
  if (isObject(schema)) for (const [key, value] of Object.entries(schema)) if (key !== "oneOf" && key !== "$defs") members[key] = value;
  const defs = isObject(schema?.$defs) ? schema.$defs : {};
  const types = new Map();
  const reach = (v) => {
    if (Array.isArray(v)) return v.forEach(reach);
    if (!isObject(v)) return;
    for (const [key, value] of Object.entries(v)) {
      const to = key === "$ref" ? tokensOf(value) : null;
      if (to && to[0] === "$defs" && to.length > 1) {
        if (!types.has(to[1])) {
          types.set(to[1], Object.hasOwn(defs, to[1]) ? defs[to[1]] : undefined);
          reach(types.get(to[1]));
        }
      } else reach(value);
    }
  };
  reach(members);
  return { members, types };
}

// The lists of a schema whose order says nothing: a reader takes no number for a value, a name or
// an alternative. hive-core reads them so for the canonical text of a kind as well.
export const UNORDERED = ["enum", "required", "type", "oneOf", "anyOf", "allOf"];

// A value of a schema with the members of every object sorted, and every list whose order says
// nothing sorted by the text of its items. `key` is the member that holds the value.
function ordered(v, key) {
  if (Array.isArray(v)) {
    const items = v.map((x) => ordered(x));
    if (!UNORDERED.includes(key)) return items;
    return items.map((x) => [JSON.stringify(x), x]).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)).map(([, x]) => x);
  }
  return isObject(v) ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, ordered(v[k], k)])) : v;
}
// The text of a member of a schema in which no order that says nothing counts.
const textOf = (v, key) => (v === undefined ? "undefined" : JSON.stringify(ordered(v, key)));

// The places where two schemas differ, each as { at, base, head }, down to the first member or item
// that differs on each path. In a list whose order says nothing, each item of the base is matched
// with the same item of the head, and where one item of each is left over, the two are held against
// each other.
function differences(base, head, at = [], out = []) {
  const key = at[at.length - 1];
  if (textOf(base, key) === textOf(head, key)) return out;
  if (isObject(base) && isObject(head)) {
    for (const k of new Set([...Object.keys(base), ...Object.keys(head)])) differences(base[k], head[k], [...at, k], out);
  } else if (Array.isArray(base) && Array.isArray(head) && UNORDERED.includes(key)) {
    // The places in `list` of the items that `other` does not hold, item for item.
    const over = (list, other) => {
      const pool = other.map((x) => textOf(x));
      return list.flatMap((x, i) => {
        const j = pool.indexOf(textOf(x));
        if (j === -1) return [i];
        pool.splice(j, 1);
        return [];
      });
    };
    const b = over(base, head);
    const h = over(head, base);
    if (b.length === 1 && h.length === 1) differences(base[b[0]], head[h[0]], [...at, b[0]], out);
    else out.push({ at, base, head });
  } else if (Array.isArray(base) && Array.isArray(head) && base.length === head.length) {
    base.forEach((item, i) => differences(item, head[i], [...at, i], out));
  } else out.push({ at, base, head });
  return out;
}

// The places where the envelopes of two schemas differ, with the words that only describe left out
// where `words` is false, and held as well where it is true.
function envelopeDifferences(baseSchema, headSchema, words = false) {
  const base = envelopeOf(baseSchema);
  const head = envelopeOf(headSchema);
  const as = (schema) => (words ? schema : bare(schema));
  const [b, h] = [as(base.members), as(head.members)];
  const found = [];
  for (const key of new Set([...Object.keys(b), ...Object.keys(h)])) differences(b[key], h[key], [key], found);
  for (const name of new Set([...base.types.keys(), ...head.types.keys()])) differences(as(base.types.get(name)), as(head.types.get(name)), ["$defs", name], found);
  return found;
}

// Holds the envelope of the head against the envelope of the base. Returns the refusals.
export function envelopeProblems(baseSchema, headSchema, file = SCHEMA) {
  return envelopeDifferences(baseSchema, headSchema).map((d) => `${file}, the envelope at \`${pointer(d.at)}\`: the base has ${two(d.base, d.head).join(", and the head has ")}. ${HOW.envelope}`);
}

// ---- the document of the API

// The rule of the document of the API: a client written against the base keeps working against the
// head. Every member of the base that states stays and keeps its value. A word that only describes
// (DESCRIBING_API) may change, come or go. An object may gain members, but for these cases:
// - On the side of a request, an object gains only what a client of the base never has to send: a
//   word that only describes, an extension `x-`, a new name in `properties`, a new type of content in
//   `content`, `required: false`, or `deprecated`. A new limit such as `maxLength`, a new list
//   `required` or a new `enum` would refuse a request that a client of the base sends. `deprecated`
//   states, so a value of the base keeps it, but it refuses nothing that a client of the base sends.
// - An operation that gains `parameters` is held as a list that had none. One that gains a
//   `requestBody` is refused where it requires the body. One that gains `security` is held against
//   the `security` of the root of the base, which held for it before.
// - The root that gains `security` is held against none: before, a route took a request without a
//   credential.
// An object of an answer may gain any member. Every keyword of a schema narrows what it allows, and
// a client takes a name that it does not know (the rule of evolution of the API, in
// crates/hive-api/src/contract/mod.rs).
//
// Where the base has a list, what the head may do with it depends on the list:
// - `enum`, and `oneOf` or `anyOf` whose alternatives are values, a `const` each or a common tag
//   that is a `const`, as crates/hive-api/src/contract/evolution.rs reads a list of values. A value
//   of the base stays. A request may take one more, since a client of the base sends only values
//   that it knows. An answer may give one more only where the list of the base has `other`, which a
//   client of the base reads it as. Otherwise one more is refused.
// - `required` of a schema. A name of the base stays. One more is refused for a request, whose
//   client does not send it, and passes for an answer, which then always has it.
// - `type` of a schema, where one type reads as a list of one. A type of the base stays. One more
//   passes for a request, which then takes more, and is refused for an answer, whose client does
//   not read a value of that type, `null` included.
// - `oneOf` or `anyOf` whose alternatives are not values. An alternative of the base stays. One
//   more passes in `anyOf` of a request, and is refused in `oneOf` of a request, where a value that
//   a client of the base sends could then match two alternatives, and in an answer, whose client
//   does not read the new shape.
// - `parameters`, held by `in` and `name`, or by `$ref`. A parameter of the base stays. One more
//   passes where it is not required, and is refused where it is: a client of the base does not
//   send it.
// - `security`. A requirement of the base stays. One more passes, since a client of the base keeps
//   its own. Where the base takes a request without a credential, the head takes it too.
// - `tags` of the root, held by `name`, and of an operation, `servers`, held by `url`, and
//   `x-hive-codes` of an answer. An entry of the base stays, and one more passes: a tag groups
//   routes, a server is another address, and the code of a refusal is read through the list of
//   values of the error, which has `other`.
// - `x-hive-frames` of the live stream, held by `event`. A frame of the base stays, and one more
//   passes: a client passes over a frame of a name that it does not know
//   (crates/hive-api/src/contract/live.rs).
// - `x-hive-reserved`, held by `name`. An entry of the base stays, but for one whose path the head
//   serves, at that path or below it: building a reserved resource moves its name from that list
//   to the routes. One more passes.
// - Any other list stays as it is, item by item, with nothing taken away and nothing added. Under an
//   extension `x-`, items may be added. A list under a word that only describes, such as
//   `examples`, is not held.
// A word of a schema is told from a name in one of its maps and from a member of a value, such as
// that of `const` or `default`, so a property that is named `type` or `description` is held as a
// property.
//
// The side of a place is that of the operation around it: its `parameters` and its `requestBody`
// are of a request, and its `responses` of an answer. A schema of `components` takes the side of
// what reaches it through `$ref` in the base: a request, an answer, or both, which keeps the rules
// of both, as does a schema that nothing reaches. A parameter or a body of `components` is of a
// request, and a response or a header of `components` of an answer.
//
// So a new entry of `components.parameters` or `components.requestBodies` is refused, as a member
// that an object of a request gains, even where it is optional or nothing reaches it. The
// generator of the document writes parameters and bodies in their operations, and only headers,
// schemas and ways in as `components`, so no change of today meets this. The refusal is the safe
// side and is meant: a client meets such an entry where an operation reaches it, and the day the
// generator writes one, a contract change to this guard judges the entry there, through
// `resolved`, as the rule of `parameters` already judges whether a parameter is required.
//
// `info.version` is MAJOR.REVISION.0, as crates/hive-api/src/contract/mod.rs writes it. The major
// stays, the revision never falls, and where the document differs at all, in a word that only
// describes as well, the revision rises.
//
// The words of the document that only describe are those of a schema (DESCRIBING), and the three of
// OpenAPI that JSON Schema does not have: `summary`, the short description of an operation,
// `externalDocs`, a link to more documentation, and `example`, which OpenAPI keeps beside the
// `examples` of JSON Schema.
export const DESCRIBING_API = [...DESCRIBING, "summary", "externalDocs", "example"];
const describes = (key) => DESCRIBING_API.includes(key);
const extension = (key) => key.startsWith("x-");

const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];
// The roles whose objects map names to values, where a member is a name and not a word of OpenAPI.
const MAPS = ["paths", "responses", "headers", "content", "schemas", "parameterMap", "bodies", "schemaMap"];
// Whether the members of an object of role `role` are words of OpenAPI or of JSON Schema: they are
// not in a map of names, nor in a value.
const wordsIn = (role) => !MAPS.includes(role) && role !== "value";

// The role of a member `key` of a value of role `role`: what kind of thing of OpenAPI it is.
function roleOf(role, key) {
  const pick = (table) => (Object.hasOwn(table, key) ? table[key] : "other");
  switch (role) {
    case "document":
      return pick({ info: "info", paths: "paths", webhooks: "paths", components: "components", security: "security", tags: "tags", servers: "servers", "x-hive-reserved": "reserved" });
    case "paths":
      return "path";
    case "path":
      return METHODS.includes(key) ? "operation" : pick({ parameters: "parameters", servers: "servers" });
    case "operation":
      return pick({ parameters: "parameters", requestBody: "body", responses: "responses", security: "security", tags: "tags", servers: "servers" });
    case "parameters":
      return "parameter";
    case "parameter":
    case "header":
      return pick({ schema: "schema", content: "content" });
    case "body":
      return pick({ content: "content" });
    case "responses":
      return "response";
    case "response":
      return pick({ headers: "headers", content: "content", "x-hive-codes": "codes" });
    case "headers":
      return "header";
    case "content":
      return "media";
    case "media":
      return pick({ schema: "schema", "x-hive-frames": "frames" });
    case "frames":
      return "frame";
    case "frame":
      return pick({ data: "schema" });
    case "components":
      return pick({ schemas: "schemas", responses: "responses", parameters: "parameterMap", headers: "headers", requestBodies: "bodies", pathItems: "paths" });
    case "schemas":
    case "parameterMap":
      return role === "schemas" ? "schema" : "parameter";
    case "bodies":
      return "body";
    case "schema":
      if (SCHEMA_MAPS.includes(key)) return "schemaMap";
      if (SCHEMA_ONE.includes(key)) return "schema";
      return pick({ type: "types", enum: "enum", required: "required", oneOf: "alternatives", anyOf: "alternatives", allOf: "schemaList", prefixItems: "schemaList", const: "value", default: "value" });
    case "schemaMap":
    case "schemaList":
    case "alternatives":
      return "schema";
    case "value":
      return "value";
    default:
      return "other";
  }
}

// The side of a member `key` of a value of role `role` on side `side`.
function sideOf(role, key, side, ctx) {
  if ((role === "path" || role === "operation") && key === "parameters") return "request";
  if (role === "operation" && key === "requestBody") return "request";
  if (role === "operation" && key === "responses") return "answer";
  if (role === "components") return { parameters: "request", requestBodies: "request", responses: "answer", headers: "answer" }[key] ?? side;
  if (role === "schemas") return ctx.sides.get(key) ?? "both";
  return side;
}

// The side of every schema of `components`, by what reaches it through `$ref` in a document:
// name to "request", "answer" or "both".
export function sidesOf(doc) {
  const reached = new Map();
  const components = isObject(doc?.components) ? doc.components : {};
  const follow = (value, side) => {
    if (Array.isArray(value)) return value.forEach((v) => follow(v, side));
    if (!isObject(value)) return;
    for (const [key, v] of Object.entries(value)) {
      const to = key === "$ref" ? tokensOf(v) : null;
      if (!to) {
        follow(v, side);
        continue;
      }
      if (to[0] !== "components" || to.length < 3) continue;
      const id = `${to[1]}\0${to[2]}`;
      if (!reached.has(id)) reached.set(id, new Set());
      if (reached.get(id).has(side)) continue;
      reached.get(id).add(side);
      follow(components[to[1]]?.[to[2]], side);
    }
  };
  for (const item of Object.values(isObject(doc?.paths) ? doc.paths : {})) {
    if (!isObject(item)) continue;
    follow(item.parameters, "request");
    for (const method of METHODS) {
      if (!isObject(item[method])) continue;
      follow(item[method].parameters, "request");
      follow(item[method].requestBody, "request");
      follow(item[method].responses, "answer");
    }
  }
  for (const [kind, side] of [["parameters", "request"], ["requestBodies", "request"], ["responses", "answer"], ["headers", "answer"]]) follow(components[kind], side);
  const sides = new Map();
  for (const name of Object.keys(isObject(components.schemas) ? components.schemas : {})) {
    const by = reached.get(`schemas\0${name}`);
    sides.set(name, by?.size === 1 ? [...by][0] : "both");
  }
  return sides;
}

// The value that a `$ref` of a document names, or the value itself where it is no `$ref`.
const resolved = (doc, v) => {
  const to = isObject(v) ? tokensOf(v.$ref) : null;
  return to ? to.reduce((x, t) => (isObject(x) || Array.isArray(x) ? x[t] : undefined), doc) : v;
};

// The values of a list of alternatives, as crates/hive-api/src/contract/evolution.rs reads them: a
// `const` of each, or else a tag, a member of `properties` of the first that is a `const` in each.
// Returns { tag, values }, with a tag of null for consts, or null where the alternatives are no
// values. With `tag` given, the list is read that way only, as the list of the base was read.
function valuesOf(alternatives, tag) {
  const constOf = (x) => (isObject(x) && Object.hasOwn(x, "const") ? [x.const] : null);
  const read = (name) => {
    const found = alternatives.map((a) => constOf(name === null ? a : isObject(a?.properties) ? a.properties[name] : null));
    return found.every(Boolean) ? { tag: name, values: found.map((f) => f[0]) } : null;
  };
  if (tag !== undefined) return read(tag);
  const names = Object.keys(isObject(alternatives[0]?.properties) ? alternatives[0].properties : {});
  return read(null) ?? names.reduce((got, name) => got ?? read(name), null);
}

const OTHER = canon("other");
const listed = (values) => values.map((v) => show(v, 80)).join(", ");

// Holds the document of the head against the document of the base. Returns { problems, unjudged }.
export function documentProblems(baseDoc, headDoc, file = DOCUMENT) {
  const problems = [];
  const unjudged = [];
  const ctx = {
    base: baseDoc,
    head: headDoc,
    sides: sidesOf(baseDoc),
    refuse: (at, what, how) => problems.push(`${file}, at \`${pointer(at)}\`: ${what}. ${how}`),
  };
  // The version, judged apart.
  const form = /^(\d+)\.(\d+)\.0$/;
  const bv = baseDoc?.info?.version;
  const hv = headDoc?.info?.version;
  const b = typeof bv === "string" ? form.exec(bv) : null;
  const h = typeof hv === "string" ? form.exec(hv) : null;
  if (!b) unjudged.push(`${file}: the version of the base, ${show(bv)} at \`/info/version\`, is not written MAJOR.REVISION.0, so nothing says what the head has to raise.`);
  else if (!h) ctx.refuse(["info", "version"], `the base has ${show(bv)}, and the head has ${show(hv)}, which is not written MAJOR.REVISION.0`, HOW.version);
  else {
    const [major, revision] = [Number(b[1]), Number(b[2])];
    const [major2, revision2] = [Number(h[1]), Number(h[2])];
    const unversioned = (doc) => (isObject(doc) && isObject(doc.info) ? { ...doc, info: { ...doc.info, version: undefined } } : doc);
    const differs = canon(unversioned(baseDoc)) !== canon(unversioned(headDoc));
    if (major2 !== major) ctx.refuse(["info", "version"], `the base has ${show(bv)}, and the head has ${show(hv)}, of another major version`, HOW.version);
    else if (revision2 < revision) ctx.refuse(["info", "version"], `the base has ${show(bv)}, and the head has ${show(hv)}, an earlier revision`, HOW.version);
    else if (differs && revision2 === revision) ctx.refuse(["info", "version"], `the document differs from the base, and the head keeps the revision of the base, ${show(hv)}: it is ${major}.${revision + 1}.0`, HOW.version);
  }
  walk(baseDoc, headDoc, [], "document", null, false, ctx);
  return { problems, unjudged };
}

const kindOf = (v) => (Array.isArray(v) ? "list" : v === null ? "null" : typeof v);
const typesOf = (v) => (typeof v === "string" ? [v] : Array.isArray(v) ? v : null);

// Holds a value of the head against the value of the base at `at`. `free` is set under an extension
// `x-`, where anything may be added.
function walk(b, h, at, role, side, free, ctx) {
  if (h === undefined) return ctx.refuse(at, `the base has ${show(b)}, and the head has no such member`, HOW.keep);
  if (role === "types" && typesOf(b) && typesOf(h)) return typesRule(typesOf(b), typesOf(h), at, side, ctx);
  if (kindOf(b) !== kindOf(h)) return ctx.refuse(at, `the base has ${show(b)}, and the head has ${show(h)}`, HOW.keep);
  if (Array.isArray(b)) return listRule(b, h, at, role, side, free, ctx);
  if (!isObject(b)) {
    if (b !== h) ctx.refuse(at, `the base has ${two(b, h).join(", and the head has ")}`, HOW.keep);
    return;
  }
  const words = wordsIn(role);
  // A word that only describes is not held: it may change, come or go. The version is judged apart.
  const held = (key) => !(words && describes(key)) && !(role === "info" && key === "version");
  for (const key of Object.keys(b)) {
    if (held(key)) walk(b[key], h[key], [...at, key], roleOf(role, key), sideOf(role, key, side, ctx), free || (words && extension(key)), ctx);
  }
  for (const key of Object.keys(h)) {
    if (held(key) && !Object.hasOwn(b, key)) gained(h[key], key, at, role, side, free || (words && extension(key)), ctx);
  }
}

// A member `key` that the head adds to an object of role `role` at `at`.
function gained(value, key, at, role, side, free, ctx) {
  const where = [...at, key];
  if (free) return;
  if ((role === "path" || role === "operation") && key === "parameters") {
    if (Array.isArray(value)) return parametersRule([], value, where, ctx);
  }
  if (role === "operation" && key === "requestBody") {
    if (resolved(ctx.head, value)?.required === true) ctx.refuse(where, `the head adds a body that the route requires, ${show(value)}, and the base takes the route without one`, HOW.request);
    return;
  }
  if (role === "operation" && key === "security") return securityRule(Array.isArray(ctx.base?.security) ? ctx.base.security : [], value, where, ctx);
  if (role === "document" && key === "security") return securityRule([], value, where, ctx);
  if (side !== "request" && side !== "both") return;
  if (role === "schemaMap" && at[at.length - 1] === "properties") return;
  if (role === "schema" && key === "properties" && isObject(value)) return;
  if (role === "schema" && key === "required" && Array.isArray(value)) return requiredRule([], value, where, side, ctx);
  if (role === "content") return;
  if ((role === "parameter" || role === "body") && key === "required" && value === false) return;
  if (wordsIn(role) && key === "deprecated") return;
  ctx.refuse(where, `the head adds ${show(value)} to a request, which the base does not have`, HOW.request);
}

// A list of the base at `at`, by what the list is.
function listRule(b, h, at, role, side, free, ctx) {
  const byName = (key) => (x) => (isObject(x) ? canon(x[key]) : canon(x));
  switch (role) {
    case "enum":
      return valuesRule(b, h, at, side, ctx);
    case "required":
      return requiredRule(b, h, at, side, ctx);
    case "alternatives":
      return alternativesRule(b, h, at, side, ctx);
    case "parameters":
      return parametersRule(b, h, at, ctx);
    case "security":
      return securityRule(b, h, at, ctx);
    case "tags":
      return keyedRule(b, h, at, side, ctx, { keyOf: byName("name"), role: "other" });
    case "servers":
      return keyedRule(b, h, at, side, ctx, { keyOf: byName("url"), role: "other" });
    case "codes":
      return keyedRule(b, h, at, side, ctx, { keyOf: canon, role: "other" });
    case "frames":
      return keyedRule(b, h, at, side, ctx, { keyOf: byName("event"), role: "frame" });
    case "reserved":
      return keyedRule(b, h, at, side, ctx, { keyOf: byName("name"), role: "other", leaves: (x) => served(ctx.head, x?.path) });
    default:
      return sameList(b, h, at, role, side, free, ctx);
  }
}

// Whether a document serves a path, at the path itself or below it.
const served = (doc, p) => typeof p === "string" && isObject(doc?.paths) && Object.keys(doc.paths).some((k) => k === p || k.startsWith(`${p}/`));

// Values that the head adds to a list of values of the base on `side`. `open` says whether the list
// of the base has `other`.
function addedValues(added, open, at, side, ctx) {
  if (!added.length || side === "request" || open) return;
  ctx.refuse(at, `the head adds ${listed(added)} to a list of values of an answer that has no \`other\`, and a client of the base does not read a value that it does not know`, HOW.answer);
}

function valuesRule(b, h, at, side, ctx) {
  const head = new Set(h.map(canon));
  b.forEach((v, i) => {
    if (!head.has(canon(v))) ctx.refuse([...at, i], `the base has the value ${show(v)}, and the head does not`, HOW.keep);
  });
  const base = new Set(b.map(canon));
  addedValues(h.filter((v) => !base.has(canon(v))), base.has(OTHER), at, side, ctx);
}

function requiredRule(b, h, at, side, ctx) {
  const head = new Set(h.map(canon));
  b.forEach((name, i) => {
    if (!head.has(canon(name))) ctx.refuse([...at, i], `the base requires ${show(name)}, and the head does not`, HOW.keep);
  });
  const base = new Set(b.map(canon));
  const added = h.filter((name) => !base.has(canon(name)));
  if (added.length && side !== "answer") ctx.refuse(at, `the head requires ${listed(added)} of a request as well, and a client of the base does not send it`, HOW.request);
}

function typesRule(b, h, at, side, ctx) {
  for (const t of b) if (!h.includes(t)) ctx.refuse(at, `the base takes the type ${show(t)}, and the head does not`, HOW.keep);
  const added = h.filter((t) => !b.includes(t));
  if (added.length && side !== "request") ctx.refuse(at, `the head adds the type ${listed(added)} to ${show(b)} of an answer, and a client of the base does not read a value of that type`, HOW.answer);
}

// Whether the head's value keeps the base's value, with no refusal.
function keeps(b, h, at, role, side, ctx) {
  const trial = { ...ctx, refused: 0 };
  trial.refuse = () => trial.refused++;
  walk(b, h, at, role, side, false, trial);
  return trial.refused === 0;
}

function alternativesRule(b, h, at, side, ctx) {
  const keyword = at[at.length - 1];
  const base = valuesOf(b);
  const head = base ? valuesOf(h, base.tag) : null;
  if (base && head) {
    const index = new Map(head.values.map((v, j) => [canon(v), j]));
    base.values.forEach((v, i) => {
      const j = index.get(canon(v));
      if (j === undefined) ctx.refuse([...at, i], `the base has the alternative ${show(v)}, and the head does not`, HOW.keep);
      else walk(b[i], h[j], [...at, i], "schema", side, false, ctx);
    });
    const known = new Set(base.values.map(canon));
    return addedValues(head.values.filter((v) => !known.has(canon(v))), known.has(OTHER), at, side, ctx);
  }
  // Alternatives of other shapes: each of the base is matched with one of the head that is the
  // same, or else with one that keeps it.
  const used = new Set();
  const pair = new Array(b.length).fill(-1);
  b.forEach((x, i) => {
    pair[i] = h.findIndex((y, j) => !used.has(j) && canon(x) === canon(y));
    if (pair[i] !== -1) used.add(pair[i]);
  });
  b.forEach((x, i) => {
    if (pair[i] !== -1) return;
    const j = h.findIndex((y, j) => !used.has(j) && keeps(x, y, [...at, i], "schema", side, ctx));
    if (j === -1) return ctx.refuse([...at, i], `the base has the alternative ${show(x)}, and the head has none that keeps it`, HOW.keep);
    used.add(j);
    walk(x, h[j], [...at, i], "schema", side, false, ctx);
  });
  const added = h.filter((_, j) => !used.has(j));
  if (!added.length || (keyword === "anyOf" && side === "request")) return;
  if (side === "request") ctx.refuse(at, `the head adds ${listed(added)} to \`oneOf\` of a request, and a value that a client of the base sends could then match two alternatives, which \`oneOf\` refuses`, HOW.request);
  else ctx.refuse(at, `the head adds ${listed(added)} as an alternative of an answer, and a client of the base does not read that shape`, HOW.answer);
}

function parametersRule(b, h, at, ctx) {
  const keyOf = (p) => (isObject(p) && typeof p.$ref === "string" ? `$ref ${p.$ref}` : isObject(p) ? `${p.in} ${p.name}` : canon(p));
  const label = (p) => (isObject(p) && typeof p.$ref === "string" ? `the parameter ${p.$ref}` : `the parameter ${show(p?.name)} in ${show(p?.in)}`);
  const index = new Map();
  h.forEach((p, j) => index.has(keyOf(p)) || index.set(keyOf(p), j));
  const used = new Set();
  b.forEach((p, i) => {
    const j = index.get(keyOf(p));
    if (j === undefined) return ctx.refuse([...at, i], `the base takes ${label(p)}, and the head does not, so it refuses a request of a client of the base that sends it`, HOW.keep);
    used.add(j);
    walk(p, h[j], [...at, i], "parameter", "request", false, ctx);
  });
  h.forEach((p, j) => {
    if (used.has(j) || resolved(ctx.head, p)?.required !== true) return;
    ctx.refuse([...at, j], `the head adds ${label(p)}, which it requires, and a client of the base does not send it`, HOW.request);
  });
}

function securityRule(b, h, at, ctx) {
  if (!Array.isArray(h)) return ctx.refuse(at, `the base has ${show(b)}, and the head has ${show(h)}`, HOW.security);
  const open = (list) => list.length === 0 || list.some((r) => isObject(r) && Object.keys(r).length === 0);
  const head = new Set(h.map(canon));
  b.forEach((r, i) => {
    if (isObject(r) && Object.keys(r).length === 0) return;
    if (!head.has(canon(r))) ctx.refuse([...at, i], `the base takes ${show(r)} as a way in, and the head does not`, HOW.security);
  });
  if (open(b) && !open(h)) ctx.refuse(at, `the base takes a request without a credential, and the head asks for ${show(h)}`, HOW.security);
}

function keyedRule(b, h, at, side, ctx, { keyOf, role, leaves = () => false }) {
  const index = new Map();
  h.forEach((x, j) => index.has(keyOf(x)) || index.set(keyOf(x), j));
  b.forEach((x, i) => {
    const j = index.get(keyOf(x));
    if (j !== undefined) walk(x, h[j], [...at, i], role, side, false, ctx);
    else if (!leaves(x)) ctx.refuse([...at, i], `the base has ${show(x)}, and the head does not`, HOW.keep);
  });
}

function sameList(b, h, at, role, side, free, ctx) {
  const both = Math.min(b.length, h.length);
  for (let i = 0; i < both; i++) walk(b[i], h[i], [...at, i], roleOf(role, i), side, free, ctx);
  if (h.length < b.length) ctx.refuse([...at, h.length], `the base has ${show(b.slice(h.length))} at the end of the list, and the head does not`, HOW.keep);
  if (h.length > b.length && !free) ctx.refuse([...at, b.length], `the head adds ${show(h.slice(b.length))} to a list that the rule does not let grow`, HOW.keep);
}

// ---- the formats of the test kit

// The versions that a text declares in lines such as `pub const VERSION: u32 = 1;`.
export const declared = (text, name) => [...text.matchAll(new RegExp(`^pub const ${name}: u32 = (\\d+);`, "gm"))].map((m) => Number(m[1]));

// Holds the version of a format in the head against the base. `headText` is null where the head
// has no such file. Returns { problems, unjudged, held }.
export function formatProblems({ file, name, what }, baseText, headText) {
  const out = { problems: [], unjudged: [], held: null };
  const base = declared(baseText, name);
  if (!base.length) return { ...out, held: `${file}: the base declares no ${name}, so nothing is frozen there` };
  if (base.length > 1) return { ...out, unjudged: [`${file}: the base declares ${name} in ${base.length} lines, so nothing says which of them is ${what}.`] };
  const line = `\`pub const ${name}: u32 = ${base[0]};\``;
  const head = headText === null ? [] : declared(headText, name);
  if (head.length !== 1) {
    const has = headText === null ? "no such file" : head.length ? `${head.length} such lines` : "no such line";
    out.problems.push(`${file}: the base declares ${what} in the line ${line}, and the head has ${has}, so the guard no longer finds it. ${HOW.format}`);
  } else if (head[0] < base[0]) out.problems.push(`${file}: the base declares ${what} as ${base[0]}, in the line ${line}, and the head as ${head[0]}, which is lower. ${HOW.format}`);
  else out.held = `${file}: ${what} is ${head[0]}, and the base has ${base[0]}`;
  return out;
}

// ---- reading the two trees

// Every path that the guard reads, for one listing of each tree.
const READ = [GOLDEN, SCHEMA, DOCUMENT, ...FORMATS.map((f) => f.file)];

const isFile = (e) => e?.type === "blob" && (e.mode === "100644" || e.mode === "100755");

// The tree that would land and the tree of the base, as `use` gets them: { base, head, landing,
// entries: (tree) => path to { mode, type, id }, bytes: (id) => Buffer }. `base` and `head` are
// the two commits.
function withLanding(cwd, { base, head } = {}, use) {
  const run = (argv, env = {}) => execFileSync("git", argv, { cwd, maxBuffer, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
  let objects;
  try {
    objects = run(["rev-parse", "--path-format=absolute", "--git-path", "objects"]).toString("utf8").trim();
  } catch (e) {
    throw new Unjudged(`git finds no repository here: ${saidBy(e)}`);
  }
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "hive-frozen-"));
  try {
    fs.mkdirSync(path.join(scratch, "objects"));
    // Git reads the second setting as a list. A path that holds the sign which parts the list, or
    // starts with a quote, is written in quotes there, as git asks for it.
    const listed = objects.startsWith('"') || objects.includes(path.delimiter) ? `"${objects.replace(/[\\"]/g, "\\$&")}"` : objects;
    const env = {
      GIT_OBJECT_DIRECTORY: path.join(scratch, "objects"),
      GIT_ALTERNATE_OBJECT_DIRECTORIES: [listed, process.env.GIT_ALTERNATE_OBJECT_DIRECTORIES].filter(Boolean).join(path.delimiter),
    };
    const git = (...argv) => run(argv, env);
    const commitOf = (rev, flag) => {
      try {
        return git("rev-parse", "--verify", "--quiet", "--end-of-options", `${rev}^{commit}`).toString("utf8").trim();
      } catch {
        throw new Unjudged(`there is no commit ${rev} for ${flag}.`);
      }
    };
    const has = (rev) => {
      try {
        return Boolean(commitOf(rev, "--base"));
      } catch {
        return false;
      }
    };
    const from = base || (has("origin/main") ? "origin/main" : "main");
    const tip = commitOf(from, "--base");
    const change = commitOf(head || "HEAD", "--head");
    const r = spawnSync("git", ["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", tip, change], { cwd, encoding: "utf8", maxBuffer, env: { ...process.env, ...env } });
    if (r.error) throw new Unjudged(`git did not start: ${r.error.message}`);
    const [landing, ...rest] = (r.stdout || "").split("\0");
    if (r.status === 1) {
      const paths = rest.slice(0, rest.indexOf("") === -1 ? rest.length : rest.indexOf("")).filter(Boolean);
      throw new Unjudged(`the change does not merge into ${from} as it stands, so nothing says what would land.${paths.length ? ` In conflict: ${paths.join(", ")}.` : ""} Bring the change up to date with ${from}, by a merge or a rebase, and run the guard again.`);
    }
    if (r.status !== 0 || !/^[0-9a-f]{40,64}$/.test(landing)) throw new Unjudged(`git could not merge the change into ${from}: ${saidBy(r)}${/unknown option|usage:/i.test(r.stderr || "") ? ". The guard needs git 2.38 or later." : ""}`);
    const entries = (tree) => {
      const found = new Map();
      for (const record of git("ls-tree", "-r", "-z", "--full-tree", tree, "--", ...READ).toString("utf8").split("\0")) {
        const m = /^(\d+) (\w+) ([0-9a-f]+)\t([\s\S]*)$/.exec(record);
        if (m) found.set(m[4], { mode: m[1], type: m[2], id: m[3] });
      }
      return found;
    };
    return use({ base: tip, head: change, from, tree: git("rev-parse", `${tip}^{tree}`).toString("utf8").trim(), landing, entries, bytes: (id) => git("cat-file", "blob", id) });
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true, maxRetries: 5 });
  }
}

// The first line where two texts differ, as a refusal says it.
function firstDifference(base, head) {
  const b = base.split("\n");
  const h = head.split("\n");
  for (let i = 0; i < Math.max(b.length, h.length); i++) {
    if (b[i] === h[i]) continue;
    if (b[i] === undefined || h[i] === undefined) return `line ${i + 1}: the base has ${b[i] === undefined ? "no such line" : show(b[i], 120)}, and the head has ${h[i] === undefined ? "no such line" : show(h[i], 120)}`;
    return `line ${i + 1}: the base has ${two(b[i], h[i]).join(", and the head has ")}`;
  }
  return "the same text in other bytes";
}

// The most refusals that the guard prints. A change that rewrites a generated file can have many
// more, and the first ones say what is wrong.
export const MOST = 50;

// Holds the change of `head` against `base` in the repository of `cwd`. Returns { status, text }:
// the status that the guard ends with, and what it prints.
export function judge(cwd, range = {}) {
  let found;
  try {
    found = withLanding(cwd, range, (r) => findings(r));
  } catch (e) {
    // A failure of git or of the guard itself is no refusal: nothing was judged.
    return { status: 2, text: `The guard cannot judge the change: ${e instanceof Unjudged ? e.message : saidBy(e) || String(e)}` };
  }
  const { problems, unjudged, held, base, head } = found;
  const status = problems.length ? 1 : unjudged.length ? 2 : 0;
  if (status === 0) return { status, text: [`The change holds every frozen contract of its base, ${base.slice(0, 9)}, in what ${head.slice(0, 9)} lands:`, ...held.map((h) => `- ${h}`)].join("\n") };
  const shown = problems.slice(0, MOST);
  const paragraphs = [...shown, ...(problems.length > shown.length ? [`And ${problems.length - shown.length} more refusals, which this list leaves out.`] : []), ...unjudged];
  if (problems.length) paragraphs.push(`The change does not hold the frozen contracts of its base, ${base.slice(0, 9)}: ${problems.length} ${problems.length === 1 ? "refusal" : "refusals"}. A frozen contract grows only by a contract change that only adds, and docs/testing.md says what the guard holds.`);
  else paragraphs.push(`The guard cannot judge the change against its base, ${base.slice(0, 9)}, for the ${unjudged.length === 1 ? "reason" : "reasons"} above.`);
  return { status, text: paragraphs.join("\n\n") };
}

// What the guard finds in the two trees.
function findings({ base, head, tree, landing, entries, bytes }) {
  const problems = [];
  const unjudged = [];
  const held = [];
  const before = entries(tree);
  const after = landing === tree ? before : entries(landing);
  const text = (e) => bytes(e.id).toString("utf8");
  // A file of one path: null where the base holds no file there, and otherwise the entries.
  const one = (file) => (isFile(before.get(file)) ? { b: before.get(file), h: after.get(file) } : null);
  const gone = (file, h, how) => problems.push(`${file}: the base holds this file, and the head ${h ? "holds no file there but another kind of entry" : "does not"}. ${how}`);
  const readJson = (file, e, side) => {
    try {
      return { value: JSON.parse(text(e)) };
    } catch (err) {
      return { error: `${file}: the ${side} does not read as JSON: ${err.message}` };
    }
  };

  // The ledger.
  const ledger = one(LEDGER);
  if (!ledger) held.push(`${LEDGER}: not in the base, so nothing is frozen there`);
  else if (!isFile(ledger.h)) gone(LEDGER, ledger.h, HOW.ledger);
  else if (ledger.h.id === ledger.b.id) held.push(`${LEDGER}: the same`);
  else {
    const found = ledgerProblems(text(ledger.b), text(ledger.h));
    problems.push(...found);
    if (!found.length) held.push(`${LEDGER}: every line of the base stands, and the head adds ${linesOf(text(ledger.h)).length - linesOf(text(ledger.b)).length}`);
  }

  // The golden files, each in a folder of its kind. The examples of the API are not held (EXAMPLES).
  const frozen = [...before].filter(([p, e]) => p.startsWith(GOLDEN) && p.slice(GOLDEN.length).includes("/") && isFile(e));
  const added = [...after].filter(([p]) => !before.has(p));
  let refused = 0;
  for (const [p, b] of frozen) {
    const h = after.get(p);
    if (isFile(h) && h.id === b.id) continue;
    refused++;
    if (!h) {
      const moved = added.filter(([, e]) => e.id === b.id).map(([q]) => q);
      problems.push(`${p}: the base holds this file, and the head ${moved.length ? `holds its bytes at ${moved.join(", ")} instead` : "does not"}. ${HOW.golden}`);
    } else if (!isFile(h)) gone(p, h, HOW.golden);
    else problems.push(`${p}: the head changes this file of the base, at ${firstDifference(text(b), text(h))}. ${HOW.golden}`);
  }
  if (!refused) held.push(`${GOLDEN}: ${frozen.length} golden files of events of the base, each the same`);

  // The envelope of the event schema.
  const schema = one(SCHEMA);
  if (!schema) held.push(`${SCHEMA}: not in the base, so nothing is frozen there`);
  else if (!isFile(schema.h)) gone(SCHEMA, schema.h, HOW.envelope);
  else if (schema.h.id === schema.b.id) held.push(`${SCHEMA}: the same`);
  else {
    const b = readJson(SCHEMA, schema.b, "base");
    const h = readJson(SCHEMA, schema.h, "head");
    if (b.error) unjudged.push(`${b.error}. Its envelope cannot be read.`);
    else if (h.error) problems.push(`${h.error}. ${HOW.envelope}`);
    else {
      const found = envelopeProblems(b.value, h.value);
      problems.push(...found);
      if (!found.length) {
        const words = envelopeDifferences(b.value, h.value, true).length ? " but for words that only describe" : "";
        held.push(`${SCHEMA}: the envelope is the same${words}, ${envelopeOf(b.value).types.size} types of \`$defs\` with it`);
      }
    }
  }

  // The document of the API.
  const doc = one(DOCUMENT);
  if (!doc) held.push(`${DOCUMENT}: not in the base, so nothing is frozen there`);
  else if (!isFile(doc.h)) gone(DOCUMENT, doc.h, HOW.keep);
  else if (doc.h.id === doc.b.id) held.push(`${DOCUMENT}: the same`);
  else {
    const b = readJson(DOCUMENT, doc.b, "base");
    const h = readJson(DOCUMENT, doc.h, "head");
    if (b.error) unjudged.push(`${b.error}. Nothing says what a client of the base reads.`);
    else if (h.error) problems.push(`${h.error}. ${HOW.keep}`);
    else {
      const found = documentProblems(b.value, h.value);
      problems.push(...found.problems);
      unjudged.push(...found.unjudged);
      if (!found.problems.length && !found.unjudged.length) held.push(`${DOCUMENT}: only adds, from ${b.value.info.version} to ${h.value.info.version}`);
    }
  }

  // The formats of the test kit. A file that the head leaves as it is keeps its version, whatever
  // the base declares in it.
  for (const format of FORMATS) {
    const f = one(format.file);
    if (!f) {
      held.push(`${format.file}: not in the base, so nothing is frozen there`);
      continue;
    }
    if (isFile(f.h) && f.h.id === f.b.id) {
      held.push(`${format.file}: the same`);
      continue;
    }
    const found = formatProblems(format, text(f.b), isFile(f.h) ? text(f.h) : null);
    problems.push(...found.problems);
    unjudged.push(...found.unjudged);
    if (found.held) held.push(found.held);
  }
  return { problems, unjudged, held, base, head };
}

// The range that the command line names: { base, head }, or { problem }.
export function rangeOf(args) {
  const range = {};
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    const [flag, inline] = arg.split(/=([\s\S]*)/);
    const value = inline ?? args[++i];
    if (flag !== "--base" && flag !== "--head") return { problem: `${arg} is not read.` };
    if (!value) return { problem: `${flag} names no commit.` };
    range[flag.slice(2)] = value;
  }
  return range;
}

if (isMain(import.meta.url)) {
  const range = rangeOf(process.argv.slice(2));
  if (range.problem) {
    console.error(`Usage: node tools/ci/frozen.mjs [--base <rev>] [--head <rev>]\n\n${range.problem}`);
    process.exit(2);
  }
  const { status, text } = judge(process.cwd(), range);
  console.log(text);
  process.exit(status);
}
