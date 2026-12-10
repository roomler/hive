// Tests of the guard of the contract freeze, tools/ci/frozen.mjs. Run: node --test tools/ci/frozen.test.mjs
// No network. Each test that reads git builds a throwaway repository in the system's temporary
// folder, with the files that its case needs and none of this repository's own contracts.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { LEDGER, EXAMPLES, SCHEMA, DOCUMENT, FORMATS, HOW, MOST, UNORDERED, DESCRIBING, DESCRIBING_API, linesOf, ledgerLineOf, ledgerProblems, bare, envelopeOf, envelopeProblems, documentProblems, sidesOf, declared, formatProblems, judge, rangeOf } from "./frozen.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.join(here, "frozen.mjs");
const scratch = (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hive-frozen-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
};
const gitIn = (dir) => (...argv) => execFileSync("git", ["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", "-c", "core.hooksPath=", ...argv], { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
const write = (dir, name, text) => {
  fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
  fs.writeFileSync(path.join(dir, name), text);
};

// A repository of its own whose branch main holds `files` as the base. `commit` makes a commit of
// files to write, or to remove where the text is null, on the branch it is on, and `judge` holds a
// commit against the base, or against `from`.
function repo(t, files) {
  const dir = scratch(t);
  const git = gitIn(dir);
  git("init", "--quiet", "-b", "main");
  const commit = (changes, message = "a change") => {
    for (const [name, text] of Object.entries(changes)) text === null ? fs.rmSync(path.join(dir, name), { force: true }) : write(dir, name, text);
    git("add", "-A");
    git("commit", "--quiet", "--allow-empty", "-m", message);
    return git("rev-parse", "HEAD");
  };
  const base = commit(files, "the base");
  // A change on a branch of its own from `from`, the base unless named.
  const change = (changes, from = base) => {
    git("checkout", "--quiet", "--detach", from);
    const sha = commit(changes);
    git("checkout", "--quiet", "main");
    return sha;
  };
  return { dir, git, base, commit, change, judge: (head, from = base) => judge(dir, { base: from, head }) };
}

const hash = (c) => c.repeat(64);
const line = (kind, version, schema = "a", golden = "b") => `${kind.split(".")[0]} ${kind} ${version} ${hash(schema)} ${hash(golden)}`;
const COMMENT = "# The ledger of the test. A line is never changed once written.";
const ledgerOf = (...lines) => [COMMENT, ...lines].map((l) => `${l}\n`).join("");
const LINES = [line("run.started", 1), line("run.ended", 1), line("agent.started", 1)];

// ---- the ledger

test("a line of the ledger is read as hive-core reads it, with the lines of Rust", () => {
  assert.deepEqual(linesOf("a\nb\n"), ["a", "b"]);
  assert.deepEqual(linesOf("a\r\nb"), ["a", "b"], "a CR before an LF is dropped, and the last line needs no LF");
  assert.deepEqual(linesOf("a\r"), ["a\r"], "a CR at the very end is no line end");
  assert.deepEqual(linesOf("a\rb\n"), ["a\rb"], "nor is a CR in a line");
  assert.deepEqual(linesOf(""), []);
  assert.deepEqual(linesOf("\n"), [""]);
  assert.deepEqual(linesOf("a\n\n"), ["a", ""]);
  // A line names a kind and a version as `line_of` of hive-core reads it.
  assert.deepEqual(ledgerLineOf(line("run.started", 2)), { family: "run", kind: "run.started", version: 2, key: "run.started v2" });
  assert.equal(ledgerLineOf(`run run.started +2 ${hash("a")} ${hash("b")}`).key, "run.started v2", "u32 reads a leading +");
  assert.equal(ledgerLineOf(`run run.started 02 ${hash("a")} ${hash("b")}`).key, "run.started v2");
  for (const no of [COMMENT, "", `run run.started 4294967296 ${hash("a")} ${hash("b")}`, `run run.started 1 ${hash("A")} ${hash("b")}`, `run run.started 1 ${hash("a")}`, `run  run.started 1 ${hash("a")} ${hash("b")}`, `${line("run.started", 1)} `]) {
    assert.equal(ledgerLineOf(no), null, no);
  }
});

test("the ledger takes new lines anywhere, as hive-core adds them in the order of its kinds", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES) });
  // A new version of run.ended goes after its first, and a new kind at the end.
  const head = r.change({ [LEDGER]: ledgerOf(LINES[0], LINES[1], line("run.ended", 2, "c", "d"), LINES[2], line("agent.finished", 1)) });
  const out = r.judge(head);
  assert.equal(out.status, 0, out.text);
  assert.match(out.text, /ledger\.txt: every line of the base stands, and the head adds 2/);
  // A ledger with CRLF line ends holds the same lines.
  const crlf = r.change({ [LEDGER]: ledgerOf(...LINES).replace(/\n/g, "\r\n") });
  assert.equal(r.judge(crlf).status, 0);
  // And a ledger that the base does not have is new and free.
  const fresh = repo(t, { "README.md": "A repository.\n" });
  const added = fresh.change({ [LEDGER]: ledgerOf(...LINES) });
  const said = fresh.judge(added);
  assert.equal(said.status, 0, said.text);
  assert.match(said.text, /ledger\.txt: not in the base, so nothing is frozen there/);
});

test("a line of the ledger that the head changes is refused with the line, both texts and how a form changes", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES) });
  const changed = line("run.ended", 1, "c");
  const out = r.judge(r.change({ [LEDGER]: ledgerOf(LINES[0], changed, LINES[2]) }));
  assert.equal(out.status, 1, out.text);
  assert.ok(out.text.includes(`${LEDGER}, line 3: the base has \`${LINES[1]}\`, and the head has \`${changed}\` in its place, as line 3. ${HOW.ledger}`), out.text);
  assert.match(out.text, /1 refusal\. A frozen contract grows only by a contract change that only adds/);
});

test("a line of the ledger that is gone, or out of its order, is refused", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES) });
  const gone = r.judge(r.change({ [LEDGER]: ledgerOf(LINES[0], LINES[2]) }));
  assert.equal(gone.status, 1, gone.text);
  assert.ok(gone.text.includes(`${LEDGER}, line 3: the base has \`${LINES[1]}\`, and the head does not have it.`), gone.text);
  const swapped = r.judge(r.change({ [LEDGER]: ledgerOf(LINES[1], LINES[0], LINES[2]) }));
  assert.equal(swapped.status, 1, swapped.text);
  assert.ok(swapped.text.includes(`${LEDGER}, line 3: the base has \`${LINES[1]}\` there, and the head has it as line 2, out of the order of the base.`), swapped.text);
  // The head of comments is held as well.
  const comment = r.judge(r.change({ [LEDGER]: ledgerOf(...LINES).replace(COMMENT, "# Another head.") }));
  assert.equal(comment.status, 1, comment.text);
  assert.ok(comment.text.includes(`line 1: the base has \`${COMMENT}\``), comment.text);
  // And so is the ledger itself.
  const removed = r.judge(r.change({ [LEDGER]: null }));
  assert.equal(removed.status, 1, removed.text);
  assert.ok(removed.text.includes(`${LEDGER}: the base holds this file, and the head does not. ${HOW.ledger}`), removed.text);
});

test("a second line for a kind and version that a line of the base names is refused, as the test of hive-core refuses it", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES) });
  const second = line("run.started", 1, "e");
  const out = r.judge(r.change({ [LEDGER]: ledgerOf(...LINES, second) }));
  assert.equal(out.status, 1, out.text);
  assert.ok(out.text.includes(`${LEDGER}, line 5 of the head: \`${second}\` is a second line for run.started v1, which line 2 of the base names as \`${LINES[0]}\`.`), out.text);
  // The same text twice is a second line as well.
  assert.equal(ledgerProblems(ledgerOf(...LINES), ledgerOf(...LINES, LINES[2])).length, 1);
  // A comment may stand twice.
  assert.deepEqual(ledgerProblems(ledgerOf(...LINES), ledgerOf(...LINES, COMMENT)), []);
});

// ---- the golden files, and the examples that the guard leaves alone

const GOLDEN_FILE = "crates/hive-core/golden/run.started/v1.jsonl";
const goldenBase = {
  [LEDGER]: ledgerOf(...LINES),
  [GOLDEN_FILE]: '{"v":1}\n{"v":1,"run":"r"}\n',
  "crates/hive-core/golden/references.txt": "run.started run: RunId\n",
};

test("a golden file of the base that differs by a byte is refused, with the line where it differs", (t) => {
  const r = repo(t, goldenBase);
  const out = r.judge(r.change({ [GOLDEN_FILE]: goldenBase[GOLDEN_FILE].replace('"run":"r"', '"run":"s"') }));
  assert.equal(out.status, 1, out.text);
  assert.ok(out.text.includes(`${GOLDEN_FILE}: the head changes this file of the base, at line 2: the base has "{\\"v\\":1,\\"run\\":\\"r\\"}", and the head has "{\\"v\\":1,\\"run\\":\\"s\\"}". ${HOW.golden}`), out.text);
  // A line end of another kind is a byte that differs as well.
  const crlf = r.judge(r.change({ [GOLDEN_FILE]: '{"v":1}\r\n{"v":1,"run":"r"}\n' }));
  assert.equal(crlf.status, 1, crlf.text);
  assert.ok(crlf.text.includes(`${GOLDEN_FILE}: the head changes this file of the base, at line 1: the base has "{\\"v\\":1}", and the head has "{\\"v\\":1}\\r". ${HOW.golden}`), crlf.text);
});

test("a golden file that is gone, renamed or no longer a file is refused", (t) => {
  const r = repo(t, goldenBase);
  const gone = r.judge(r.change({ [GOLDEN_FILE]: null }));
  assert.equal(gone.status, 1, gone.text);
  assert.ok(gone.text.includes(`${GOLDEN_FILE}: the base holds this file, and the head does not. ${HOW.golden}`), gone.text);
  const moved = "crates/hive-core/golden/run.started/v1-old.jsonl";
  const renamed = r.judge(r.change({ [GOLDEN_FILE]: null, [moved]: goldenBase[GOLDEN_FILE] }));
  assert.equal(renamed.status, 1, renamed.text);
  assert.ok(renamed.text.includes(`${GOLDEN_FILE}: the base holds this file, and the head holds its bytes at ${moved} instead.`), renamed.text);
  // An entry of another kind at the path, here a commit of another repository, is no file.
  r.git("checkout", "--quiet", "--detach", r.base);
  r.git("rm", "--quiet", "--cached", GOLDEN_FILE);
  r.git("update-index", "--add", "--cacheinfo", `160000,${r.base},${GOLDEN_FILE}`);
  r.git("commit", "--quiet", "-m", "a link in place of a file");
  const linked = r.judge(r.git("rev-parse", "HEAD"));
  r.git("checkout", "--quiet", "--force", "main");
  assert.equal(linked.status, 1, linked.text);
  assert.ok(linked.text.includes(`${GOLDEN_FILE}: the base holds this file, and the head holds no file there but another kind of entry.`), linked.text);
});

test("a new golden file, a new version and a new references.txt only add", (t) => {
  const r = repo(t, goldenBase);
  const head = r.change({
    "crates/hive-core/golden/run.started/v2.jsonl": '{"kind":"run.started","version":2}\n',
    "crates/hive-core/golden/run.ended/v1.jsonl": '{"kind":"run.ended","version":1}\n',
    "crates/hive-core/golden/references.txt": "run.started run: RunId\nrun.ended run: RunId\n",
  });
  const out = r.judge(head);
  assert.equal(out.status, 0, out.text);
  assert.match(out.text, /crates\/hive-core\/golden\/: 1 golden files of events of the base, each the same/);
});

// The examples of the API are made again whole by a change to hive-core, and the ownership check
// and the test of the kit hold them, so the guard does not.
test("the guard leaves the examples of the API alone: one that changes, goes or moves passes, and a golden file beside them is held", (t) => {
  const [list, get] = [`${EXAMPLES}runs.list.json`, `${EXAMPLES}runs.get.json`];
  const r = repo(t, { ...goldenBase, [list]: '{"route":"runs.list","answer":[]}\n', [get]: '{"route":"runs.get"}\n' });
  const out = r.judge(r.change({ [list]: '{"route":"runs.list","answer":[{"run":"r"}]}\r\n', [get]: null, [`${EXAMPLES}runs.get.old.json`]: '{"route":"runs.get"}\n' }));
  assert.equal(out.status, 0, out.text);
  assert.ok(!out.text.includes(EXAMPLES), out.text);
  assert.match(out.text, /crates\/hive-core\/golden\/: 1 golden files of events of the base, each the same/);
  // Every example gone, and a golden file with them: the golden file alone is refused.
  const both = r.judge(r.change({ [list]: null, [get]: null, [GOLDEN_FILE]: null }));
  assert.equal(both.status, 1, both.text);
  assert.ok(both.text.includes(`${GOLDEN_FILE}: the base holds this file, and the head does not. ${HOW.golden}`), both.text);
  assert.ok(!both.text.includes(EXAMPLES), both.text);
  assert.match(both.text, /: 1 refusal\./);
});

// ---- the envelope of the event schema

const kindBranch = (kind, version) => ({ properties: { kind: { const: kind }, version: { const: version }, data: { $ref: `#/$defs/${kind}` }, run: { $ref: "#/$defs/RunId" } }, required: ["kind", "version", "data", "run"] });
const schemaBase = () => ({
  $schema: "https://json-schema.org/draft/2020-12/schema",
  title: "Event",
  type: "object",
  properties: {
    id: { $ref: "#/$defs/EventId" },
    actor: { anyOf: [{ $ref: "#/$defs/Actor" }, { type: "null" }] },
    run: { anyOf: [{ $ref: "#/$defs/RunId" }, { type: "null" }] },
    kind: { $ref: "#/$defs/KindName" },
    version: { $ref: "#/$defs/Version" },
    data: { type: "object" },
  },
  oneOf: [kindBranch("run.started", 1)],
  required: ["id", "kind", "version", "data"],
  $defs: {
    EventId: { type: "string", format: "uuid" },
    Actor: { oneOf: [{ properties: { kind: { const: "person" }, id: { $ref: "#/$defs/PersonId" } } }] },
    PersonId: { type: "string", format: "uuid" },
    RunId: { type: "string", format: "uuid", description: "The id of a run." },
    KindName: { type: "string", pattern: "^[a-z]+\\.[a-z_]+$" },
    Version: { type: "integer", minimum: 1 },
    "run.started": { type: "object", properties: { goal: { $ref: "#/$defs/Goal" } } },
    Goal: { type: "string" },
  },
});
const json = (v) => `${JSON.stringify(v, null, 2)}\n`;

test("the envelope is the root of the schema without oneOf and $defs, with every type of $defs that it reaches", () => {
  const { members, types } = envelopeOf(schemaBase());
  assert.deepEqual(Object.keys(members), ["$schema", "title", "type", "properties", "required"]);
  // PersonId is reached through Actor. The data of a kind, and Goal that only the data reaches, are not.
  assert.deepEqual([...types.keys()].sort(), ["Actor", "EventId", "KindName", "PersonId", "RunId", "Version"]);
  // A name that a `$ref` reaches and `$defs` lacks is part of it, as nothing.
  const lacking = schemaBase();
  delete lacking.$defs.Version;
  assert.equal(envelopeOf(lacking).types.get("Version"), undefined);
  assert.ok(envelopeOf(lacking).types.has("Version"));
});

test("a new kind, and a new version of a kind, leave the envelope as it is", (t) => {
  const r = repo(t, { [SCHEMA]: json(schemaBase()) });
  const head = schemaBase();
  head.oneOf[0] = kindBranch("run.started", 2);
  head.$defs["run.started"].properties.reason = { type: "string" };
  head.$defs.Goal.maxLength = 100;
  head.oneOf.push(kindBranch("run.ended", 1));
  head.$defs["run.ended"] = { type: "object" };
  const out = r.judge(r.change({ [SCHEMA]: json(head) }));
  assert.equal(out.status, 0, out.text);
  assert.match(out.text, /event\.schema\.json: the envelope is the same, 6 types of `\$defs` with it/);
});

test("the order of the members of an object, and of a list whose order says nothing, is no change of the envelope", () => {
  const base = schemaBase();
  const reordered = { $defs: base.$defs, required: base.required, oneOf: base.oneOf, properties: base.properties, type: base.type, title: base.title, $schema: base.$schema };
  assert.deepEqual(envelopeProblems(schemaBase(), reordered), []);
  const shuffled = schemaBase();
  shuffled.required.reverse();
  shuffled.properties.actor.anyOf.reverse();
  shuffled.$defs.Actor.oneOf.unshift({ const: "nobody" });
  const more = schemaBase();
  more.$defs.Actor.oneOf.push({ const: "nobody" });
  assert.deepEqual(envelopeProblems(more, shuffled), []);
  assert.deepEqual(UNORDERED, ["enum", "required", "type", "oneOf", "anyOf", "allOf"]);
  // The order of another list counts.
  const prefix = schemaBase();
  prefix.$defs.EventId = { type: "array", prefixItems: [{ type: "string" }, { type: "integer" }] };
  const swapped = structuredClone(prefix);
  swapped.$defs.EventId.prefixItems.reverse();
  assert.equal(envelopeProblems(prefix, swapped).length, 2);
});

test("a change of the envelope is refused: a member, the list required, a type that it reaches, and a member more", (t) => {
  const r = repo(t, { [SCHEMA]: json(schemaBase()) });
  const head = schemaBase();
  head.properties.actor = { $ref: "#/$defs/Actor" };
  head.required.push("run");
  head.$defs.RunId.format = "ulid";
  head.$defs.PersonId.maxLength = 36;
  head.properties.trace = { type: "string" };
  // An alternative that changes, in a list whose order says nothing, is held against the one it
  // replaces, wherever it stands.
  head.properties.run.anyOf = [{ type: "string" }, { $ref: "#/$defs/RunId" }];
  const out = r.judge(r.change({ [SCHEMA]: json(head) }));
  assert.equal(out.status, 1, out.text);
  for (const [at, base, now] of [
    ["/properties/actor/anyOf", '[{"$ref":"#/$defs/Actor"},{"type":"null"}]', "nothing"],
    ["/properties/actor/$ref", "nothing", '"#/$defs/Actor"'],
    ["/required", '["id","kind","version","data"]', '["id","kind","version","data","run"]'],
    ["/$defs/RunId/format", '"uuid"', '"ulid"'],
    ["/$defs/PersonId/maxLength", "nothing", "36"],
    ["/properties/trace", "nothing", '{"type":"string"}'],
    ["/properties/run/anyOf/1/type", '"null"', '"string"'],
  ]) {
    assert.ok(out.text.includes(`${SCHEMA}, the envelope at \`${at}\`: the base has ${base}, and the head has ${now}. ${HOW.envelope}`), `${at}\n${out.text}`);
  }
  // The type that only the data of a kind reaches is no part of it.
  const data = schemaBase();
  data.$defs.Goal.minLength = 1;
  assert.deepEqual(envelopeProblems(schemaBase(), data), []);
});

test("an event schema that is gone, or does not read, is refused in the head and leaves the guard without an answer in the base", (t) => {
  const r = repo(t, { [SCHEMA]: json(schemaBase()) });
  const broken = r.judge(r.change({ [SCHEMA]: "{ not json\n" }));
  assert.equal(broken.status, 1, broken.text);
  assert.match(broken.text, /event\.schema\.json: the head does not read as JSON/);
  const gone = r.judge(r.change({ [SCHEMA]: null }));
  assert.equal(gone.status, 1, gone.text);
  assert.ok(gone.text.includes(`${SCHEMA}: the base holds this file, and the head does not. ${HOW.envelope}`), gone.text);
  const bad = repo(t, { [SCHEMA]: "{ not json\n" });
  const unread = bad.judge(bad.change({ [SCHEMA]: json(schemaBase()) }));
  assert.equal(unread.status, 2, unread.text);
  assert.match(unread.text, /event\.schema\.json: the base does not read as JSON/);
});

// ---- the document of the API

// A document with a route of each side: GET /v1/things takes a parameter and answers a Thing, and
// POST /v1/things takes a body. Name is reached from both sides, Kind from a request only, and
// Colour, Shape and Thing from answers only.
const docBase = () => ({
  openapi: "3.1.1",
  info: { title: "A test", version: "1.4.0" },
  security: [{ token: [] }],
  tags: [{ name: "things" }],
  servers: [{ url: "http://127.0.0.1:7700" }],
  paths: {
    "/v1/things": {
      get: {
        operationId: "things.list",
        tags: ["things"],
        parameters: [
          { name: "limit", in: "query", required: false, schema: { type: "integer" } },
          { name: "order", in: "query", schema: { type: "string" } },
        ],
        responses: {
          200: { description: "The things.", content: { "application/json": { schema: { $ref: "#/components/schemas/Thing" } } } },
          400: { description: "Refused.", "x-hive-codes": ["bad_parameter"], content: { "application/json": { schema: { $ref: "#/components/schemas/Problem" } } } },
        },
      },
      post: {
        operationId: "things.make",
        requestBody: { required: true, content: { "application/json": { schema: { $ref: "#/components/schemas/NewThing" } } } },
        responses: { 201: { description: "Made.", content: { "application/json": { schema: { $ref: "#/components/schemas/Thing" } } } } },
      },
    },
    "/v1/open": { post: { operationId: "open", security: [], responses: { 200: { description: "Open." } } } },
    "/v1/live": {
      get: {
        operationId: "live",
        responses: { 200: { description: "The stream.", content: { "text/event-stream": { schema: { type: "string" }, "x-hive-frames": [{ event: "event", id: "the cursor", data: { $ref: "#/components/schemas/Thing" } }] } } } },
      },
    },
  },
  components: {
    schemas: {
      Thing: {
        type: "object",
        properties: { name: { $ref: "#/components/schemas/Name" }, colour: { $ref: "#/components/schemas/Colour" }, shape: { $ref: "#/components/schemas/Shape" }, size: { type: "integer" }, note: { anyOf: [{ $ref: "#/components/schemas/Name" }, { type: "null" }] }, owner: { $ref: "#/components/schemas/Owner" } },
        required: ["name"],
      },
      NewThing: {
        type: "object",
        additionalProperties: false,
        properties: { name: { $ref: "#/components/schemas/Name" }, kind: { $ref: "#/components/schemas/Kind" }, type: { type: "string" }, description: { type: "string" }, size: { type: "integer" }, value: { anyOf: [{ type: "integer" }, { type: "string" }] }, origin: { oneOf: [{ type: "integer" }, { type: "boolean" }] } },
        required: ["name"],
      },
      Name: { type: "string", maxLength: 64, description: "A name." },
      Kind: { enum: ["small", "large"] },
      Colour: { oneOf: [{ const: "red", type: "string", description: "Red." }, { const: "other", type: "string", description: "Later." }] },
      Shape: { enum: ["round", "square"] },
      Owner: { oneOf: [{ type: "object", properties: { kind: { const: "person" }, id: { type: "string" } }, required: ["kind", "id"] }, { type: "object", properties: { kind: { const: "agent" }, id: { type: "string" } }, required: ["kind", "id"] }] },
      Problem: { type: "object", properties: { code: { $ref: "#/components/schemas/ErrorCode" } }, required: ["code"] },
      ErrorCode: { oneOf: [{ const: "bad_parameter", type: "string" }, { const: "other", type: "string" }] },
      Unreached: { enum: ["a"] },
    },
    securitySchemes: { token: { type: "http", scheme: "bearer" } },
  },
  "x-hive-reserved": [{ name: "boards", path: "/v1/boards", phase: 2 }],
});
// The refusals of a change of the document, made on a copy of the base with the revision raised.
const refusals = (change, base = docBase()) => {
  const head = structuredClone(base);
  head.info.version = "1.5.0";
  change(head);
  const found = documentProblems(base, head);
  assert.deepEqual(found.unjudged, []);
  return found.problems;
};
const passes = (name, change) => assert.deepEqual(refusals(change), [], name);
const refused = (name, change, at, ...words) => {
  const found = refusals(change);
  assert.equal(found.length, 1, `${name}:\n${found.join("\n")}`);
  assert.ok(found[0].startsWith(`${DOCUMENT}, at \`${at}\`: `), `${name}:\n${found[0]}`);
  for (const w of words) assert.ok(found[0].includes(w), `${name}: ${w}\n${found[0]}`);
};
const things = (d) => d.paths["/v1/things"];
const schemas = (d) => d.components.schemas;

test("the side of a schema is that of what reaches it, and a schema that nothing reaches is held as both", () => {
  assert.deepEqual(Object.fromEntries(sidesOf(docBase())), { Thing: "answer", NewThing: "request", Name: "both", Kind: "request", Colour: "answer", Shape: "answer", Owner: "answer", Problem: "answer", ErrorCode: "answer", Unreached: "both" });
});

test("the document that differs raises its revision and keeps its major, and a revision that only rises passes", () => {
  const base = docBase();
  const run = (version, change = () => {}) => {
    const head = structuredClone(base);
    head.info.version = version;
    change(head);
    return documentProblems(base, head);
  };
  assert.deepEqual(run("1.4.0").problems, [], "the same document");
  assert.deepEqual(run("1.5.0").problems, [], "a revision that rises alone");
  const addRoute = (h) => (h.paths["/v1/more"] = { get: { operationId: "more", responses: { 200: { description: "More." } } } });
  assert.deepEqual(run("1.5.0", addRoute).problems, [], "a new route with a raised revision");
  assert.deepEqual(run("1.4.0", addRoute).problems, [`${DOCUMENT}, at \`/info/version\`: the document differs from the base, and the head keeps the revision of the base, "1.4.0": it is 1.5.0. ${HOW.version}`]);
  assert.match(run("2.5.0", addRoute).problems.join("\n"), /the base has "1\.4\.0", and the head has "2\.5\.0", of another major version/);
  assert.match(run("1.3.0").problems.join("\n"), /the base has "1\.4\.0", and the head has "1\.3\.0", an earlier revision/);
  assert.match(run("1.5").problems.join("\n"), /the head has "1\.5", which is not written MAJOR\.REVISION\.0/);
  // A base whose version does not read leaves the guard without an answer.
  const odd = docBase();
  odd.info.version = "one";
  assert.match(documentProblems(odd, docBase()).unjudged.join("\n"), /the version of the base, "one" at `\/info\/version`, is not written MAJOR\.REVISION\.0/);
});

test("an object of the base may gain members, and every member of the base that states keeps its value", () => {
  passes("a route", (h) => (h.paths["/v1/more"] = { get: { responses: { 200: { description: "More." } } } }));
  passes("a method on a path", (h) => (h.paths["/v1/open"].get = { responses: { 200: { description: "Open." } } }));
  passes("a name in an answer", (h) => (schemas(h).Thing.properties.age = { type: "integer" }));
  passes("a limit on an answer", (h) => (schemas(h).Thing.properties.size.maximum = 10));
  passes("an answer of another status", (h) => (things(h).get.responses[404] = { description: "Not found." }));
  passes("a schema of components", (h) => (schemas(h).More = { type: "string" }));
  passes("a word that describes", (h) => (things(h).get.summary = "List the things."));
  refused("a member that is gone", (h) => delete schemas(h).Thing.properties.size, "/components/schemas/Thing/properties/size", 'the base has {"type":"integer"}, and the head has no such member', HOW.keep);
  refused("a value that changes", (h) => (schemas(h).Name.maxLength = 32), "/components/schemas/Name/maxLength", "the base has 64, and the head has 32");
  refused("a path that is gone", (h) => delete h.paths["/v1/live"], "/paths/~1v1~1live", "and the head has no such member");
  refused("a value of another kind", (h) => (schemas(h).Thing.properties.size = [1]), "/components/schemas/Thing/properties/size", 'the base has {"type":"integer"}, and the head has [1]');
});

test("an object of a request gains only what a client of the base never has to send", () => {
  passes("an optional name of a body", (h) => (schemas(h).NewThing.properties.colour = { type: "string" }));
  passes("a word that describes", (h) => (schemas(h).NewThing.description = "A new thing."));
  passes("an extension", (h) => (things(h).get.parameters[0]["x-hive-note"] = "a note"));
  passes("another type of content", (h) => (things(h).post.requestBody.content["application/yaml"] = { schema: { type: "string" } }));
  passes("required false on a parameter", (h) => (things(h).get.parameters[1].required = false));
  passes("a list of names where there was none", (h) => (schemas(h).Kind.properties = { more: { type: "string" } }));
  refused("a limit", (h) => (schemas(h).NewThing.properties.size.maximum = 10), "/components/schemas/NewThing/properties/size/maximum", "the head adds 10 to a request, which the base does not have", HOW.request);
  refused("a limit on a type of both sides", (h) => (schemas(h).Name.minLength = 1), "/components/schemas/Name/minLength", "to a request");
  refused("a format of a parameter", (h) => (things(h).get.parameters[0].schema.format = "int32"), "/paths/~1v1~1things/get/parameters/0/schema/format", "to a request");
  refused("required true on a parameter that did not say", (h) => (things(h).get.parameters[1].required = true), "/paths/~1v1~1things/get/parameters/1/required", "the head adds true to a request");
  refused("a list of names that a request requires", (h) => (schemas(h).Kind.required = ["more"]), "/components/schemas/Kind/required", 'the head requires "more" of a request as well');
  // A property named as a word of a schema is a property.
  refused("a limit on a property named description", (h) => (schemas(h).NewThing.properties.description.maxLength = 3), "/components/schemas/NewThing/properties/description/maxLength", "to a request");
  refused("a limit on a property named type", (h) => (schemas(h).NewThing.properties.type.maxLength = 3), "/components/schemas/NewThing/properties/type/maxLength", "to a request");
});

test("a value more in a list of values passes for a request, and for an answer only where the list has other", () => {
  passes("a value of a request", (h) => schemas(h).Kind.enum.push("medium"));
  passes("a value of an open answer", (h) => schemas(h).Colour.oneOf.push({ const: "blue", type: "string" }));
  passes("a code of a refusal, read through the open list of codes", (h) => {
    schemas(h).ErrorCode.oneOf.splice(1, 0, { const: "bad_body", type: "string" });
    things(h).get.responses[400]["x-hive-codes"].push("bad_body");
  });
  refused("a value of a closed answer", (h) => schemas(h).Shape.enum.push("oval"), "/components/schemas/Shape/enum", 'the head adds "oval" to a list of values of an answer that has no `other`', HOW.answer);
  refused("a tag of a closed answer", (h) => schemas(h).Owner.oneOf.push({ type: "object", properties: { kind: { const: "rule" }, id: { type: "string" } }, required: ["kind", "id"] }), "/components/schemas/Owner/oneOf", 'the head adds "rule"');
  refused("a value of an unreached list, held as both", (h) => schemas(h).Unreached.enum.push("b"), "/components/schemas/Unreached/enum", 'the head adds "b"');
  refused("a value that is gone", (h) => schemas(h).Kind.enum.pop(), "/components/schemas/Kind/enum/1", 'the base has the value "large", and the head does not');
  refused("an alternative that is gone", (h) => schemas(h).Colour.oneOf.shift(), "/components/schemas/Colour/oneOf/0", 'the base has the alternative "red", and the head does not');
  // A value is matched by its `const`, so one whose words change is the same value.
  passes("an alternative whose words change", (h) => (schemas(h).Colour.oneOf[0].description = "Red, warm."));
});

test("a name more in a list required passes for an answer and is refused for a request", () => {
  passes("a name that an answer always has", (h) => schemas(h).Thing.required.push("size"));
  refused("a name that a request needs", (h) => schemas(h).NewThing.required.push("size"), "/components/schemas/NewThing/required", 'the head requires "size" of a request as well, and a client of the base does not send it', HOW.request);
  refused("a name of a type of both sides", (h) => (schemas(h).Name.required = ["x"]), "/components/schemas/Name/required", "of a request as well");
  refused("a name that is gone", (h) => schemas(h).Thing.required.pop(), "/components/schemas/Thing/required/0", 'the base requires "name", and the head does not');
});

test("a type more passes for a request and is refused for an answer, and one type reads as a list of one", () => {
  passes("null for a request", (h) => (schemas(h).NewThing.properties.size.type = ["integer", "null"]));
  refused("null for an answer", (h) => (schemas(h).Thing.properties.size.type = ["integer", "null"]), "/components/schemas/Thing/properties/size/type", 'the head adds the type "null" to ["integer"] of an answer', HOW.answer);
  refused("null for both sides", (h) => (schemas(h).Name.type = ["string", "null"]), "/components/schemas/Name/type", 'the head adds the type "null"');
  refused("a type that is gone", (h) => (schemas(h).NewThing.properties.size.type = "number"), "/components/schemas/NewThing/properties/size/type", 'the base takes the type "integer", and the head does not');
});

test("an alternative more passes in anyOf of a request and is refused in oneOf of a request and in an answer", () => {
  passes("anyOf of a request", (h) => schemas(h).NewThing.properties.value.anyOf.push({ type: "boolean" }));
  refused("oneOf of a request", (h) => schemas(h).NewThing.properties.origin.oneOf.push({ type: "string" }), "/components/schemas/NewThing/properties/origin/oneOf", 'the head adds {"type":"string"} to `oneOf` of a request, and a value that a client of the base sends could then match two alternatives', HOW.request);
  refused("anyOf of an answer", (h) => schemas(h).Thing.properties.note.anyOf.push({ type: "integer" }), "/components/schemas/Thing/properties/note/anyOf", 'the head adds {"type":"integer"} as an alternative of an answer', HOW.answer);
  refused("an alternative that is gone", (h) => schemas(h).Thing.properties.note.anyOf.pop(), "/components/schemas/Thing/properties/note/anyOf/1", 'the base has the alternative {"type":"null"}, and the head has none that keeps it');
  // An alternative that only gains a word stays matched with its own.
  passes("an alternative that gains a word", (h) => (schemas(h).Thing.properties.note.anyOf[1].description = "No note."));
});

test("a parameter more passes where it is optional and is refused where it is required", () => {
  passes("an optional parameter", (h) => things(h).get.parameters.push({ name: "after", in: "query", required: false, schema: { type: "string" } }));
  passes("a parameter of components that is optional", (h) => {
    h.components.parameters = { After: { name: "after", in: "query", schema: { type: "string" } } };
    things(h).get.parameters.push({ $ref: "#/components/parameters/After" });
  });
  passes("an optional parameter where the operation had none", (h) => (things(h).post.parameters = [{ name: "dry", in: "query", schema: { type: "boolean" } }]));
  refused("a required parameter", (h) => things(h).get.parameters.push({ name: "after", in: "query", required: true, schema: { type: "string" } }), "/paths/~1v1~1things/get/parameters/2", 'the head adds the parameter "after" in "query", which it requires, and a client of the base does not send it', HOW.request);
  refused("a required parameter where the operation had none", (h) => (things(h).post.parameters = [{ name: "dry", in: "header", required: true, schema: { type: "boolean" } }]), "/paths/~1v1~1things/post/parameters/0", 'the parameter "dry" in "header", which it requires');
  refused("a parameter that is gone", (h) => things(h).get.parameters.shift(), "/paths/~1v1~1things/get/parameters/0", 'the base takes the parameter "limit" in "query", and the head does not');
  refused("a parameter that becomes required", (h) => (things(h).get.parameters[0].required = true), "/paths/~1v1~1things/get/parameters/0/required", "the base has false, and the head has true");
});

test("a body that a route gains is refused where it is required, and a body of the base keeps what it is", () => {
  passes("an optional body", (h) => (things(h).get.requestBody = { content: { "application/json": { schema: { type: "object" } } } }));
  refused("a required body", (h) => (things(h).get.requestBody = { required: true, content: { "application/json": { schema: { type: "object" } } } }), "/paths/~1v1~1things/get/requestBody", "the head adds a body that the route requires", HOW.request);
});

test("a way in more passes, a way in of the base stays, and a route that takes no credential goes on taking none", () => {
  passes("another credential", (h) => h.security.push({ key: [] }));
  passes("an operation that names the credential of the root", (h) => (things(h).get.security = [{ token: [] }]));
  refused("a credential that is gone", (h) => (h.security = [{ key: [] }]), "/security/0", 'the base takes {"token":[]} as a way in, and the head does not', HOW.security);
  refused("a credential where none was asked", (h) => (h.paths["/v1/open"].post.security = [{ token: [] }]), "/paths/~1v1~1open/post/security", 'the base takes a request without a credential, and the head asks for [{"token":[]}]');
  refused("an operation that asks for more than the root", (h) => (things(h).get.security = [{ token: ["admin"] }]), "/paths/~1v1~1things/get/security/0", 'the base takes {"token":[]} as a way in');
  refused("a list of ways in that is no list", (h) => (h.security = { token: [] }), "/security", 'the base has [{"token":[]}], and the head has {"token":[]}', HOW.keep);
  refused("an operation that gains ways in that are no list", (h) => (things(h).get.security = { token: [] }), "/paths/~1v1~1things/get/security", 'the base has [{"token":[]}], and the head has {"token":[]}', HOW.security);
  // A root without `security` takes a request without a credential, so it does not gain one.
  const open = docBase();
  delete open.security;
  const closed = refusals((h) => (h.security = [{ token: [] }]), open);
  assert.equal(closed.length, 1, closed.join("\n"));
  assert.ok(closed[0].startsWith(`${DOCUMENT}, at \`/security\`: the base takes a request without a credential, and the head asks for [{"token":[]}]. ${HOW.security}`), closed[0]);
});

test("an entry more passes in tags, servers, x-hive-codes and x-hive-frames, and an entry of the base stays", () => {
  passes("a tag", (h) => h.tags.push({ name: "boards" }));
  passes("a tag of an operation", (h) => things(h).get.tags.push("boards"));
  passes("a server", (h) => h.servers.push({ url: "http://[::1]:7700" }));
  passes("a frame", (h) => h.paths["/v1/live"].get.responses[200].content["text/event-stream"]["x-hive-frames"].push({ event: "reset", data: { type: "object" } }));
  refused("a tag that is gone", (h) => h.tags.pop(), "/tags/0", 'the base has {"name":"things"}, and the head does not');
  refused("a server that is gone", (h) => (h.servers[0].url = "http://127.0.0.1:7701"), "/servers/0", 'the base has {"url":"http://127.0.0.1:7700"}, and the head does not');
  refused("a code that is gone", (h) => things(h).get.responses[400]["x-hive-codes"].pop(), "/paths/~1v1~1things/get/responses/400/x-hive-codes/0", 'the base has "bad_parameter", and the head does not');
  refused("a frame that is gone", (h) => h.paths["/v1/live"].get.responses[200].content["text/event-stream"]["x-hive-frames"].pop(), "/paths/~1v1~1live/get/responses/200/content/text~1event-stream/x-hive-frames/0", 'the base has {"event":"event"');
});

test("a reserved resource leaves x-hive-reserved only where the head serves its path", () => {
  passes("a resource that is built", (h) => {
    h.paths["/v1/boards"] = { get: { responses: { 200: { description: "The boards." } } } };
    h["x-hive-reserved"] = [];
  });
  passes("a resource that is built below its path", (h) => {
    h.paths["/v1/boards/{board}"] = { get: { responses: { 200: { description: "A board." } } } };
    h["x-hive-reserved"] = [];
  });
  passes("a resource more that is reserved", (h) => h["x-hive-reserved"].push({ name: "search", path: "/v1/search", phase: 5 }));
  refused("a reservation that is dropped", (h) => (h["x-hive-reserved"] = []), "/x-hive-reserved/0", 'the base has {"name":"boards","path":"/v1/boards","phase":2}, and the head does not');
  refused("a route at a path that only starts like it", (h) => {
    h.paths["/v1/boardsx"] = { get: { responses: { 200: { description: "x" } } } };
    h["x-hive-reserved"] = [];
  }, "/x-hive-reserved/0", "and the head does not");
});

test("any other list stays as it is, a list under a word that describes is not held, and under an extension it may grow", () => {
  const base = docBase();
  base.components.schemas.Pair = { prefixItems: [{ type: "string" }, { type: "integer" }], examples: [["a", 1]], "x-hive-note": { seen: ["a"] } };
  const run = (change) => {
    const head = structuredClone(base);
    head.info.version = "1.5.0";
    change(head);
    return documentProblems(base, head).problems;
  };
  assert.deepEqual(run((h) => h.components.schemas.Pair.examples.push(["b", 2])), []);
  assert.deepEqual(run((h) => (h.components.schemas.Pair.examples = [["b", 2]])), []);
  assert.deepEqual(run((h) => h.components.schemas.Pair["x-hive-note"].seen.push("b")), []);
  assert.match(run((h) => (h.components.schemas.Pair["x-hive-note"].seen = ["b"])).join("\n"), /at `\/components\/schemas\/Pair\/x-hive-note\/seen\/0`: the base has "a", and the head has "b"/);
  assert.match(run((h) => h.components.schemas.Pair.prefixItems.push({ type: "string" })).join("\n"), /at `\/components\/schemas\/Pair\/prefixItems\/2`: the head adds \[\{"type":"string"\}\] to a list that the rule does not let grow/);
  assert.match(run((h) => h.components.schemas.Pair.prefixItems.pop()).join("\n"), /at `\/components\/schemas\/Pair\/prefixItems\/1`: the base has \[\{"type":"integer"\}\] at the end of the list, and the head does not/);
});

// ---- the words that only describe

// A document of the test with each word that only describes on both sides: on the root, a tag, an
// operation, a parameter, a body, and schemas of an answer and of a request. Resource is a list of
// values of an answer whose value `boards` is reserved, as the generator writes one.
const wordyDoc = () => {
  const d = docBase();
  d.info.description = "A document of a test.";
  d.tags[0].externalDocs = { url: "https://example.invalid/tags" };
  Object.assign(things(d).get, { summary: "List the things.", externalDocs: { url: "https://example.invalid/things" } });
  Object.assign(things(d).get.parameters[0], { description: "At most so many.", example: 10, examples: { few: { value: 2 } } });
  things(d).post.requestBody.content["application/json"].example = { name: "a" };
  Object.assign(schemas(d).Thing, { title: "Thing", examples: [{ name: "a" }], $comment: "An answer." });
  Object.assign(schemas(d).NewThing, { title: "NewThing", $comment: "A request." });
  schemas(d).Thing.properties.resource = { $ref: "#/components/schemas/Resource" };
  schemas(d).Resource = { oneOf: [{ const: "things", type: "string", description: "The things." }, { const: "boards", type: "string", description: "Reserved: boards (phase 2)." }, { const: "other", type: "string", description: "A resource of a later revision." }] };
  return d;
};

// An event schema of the test with each word of a schema that only describes in its envelope, and
// Source, an open set of names that its description lists.
const wordySchema = () => {
  const s = schemaBase();
  s.description = "An event.";
  s.properties.source = { $ref: "#/$defs/Source" };
  s.$defs.Source = { type: "string", pattern: "^[a-z][a-z0-9_]*$", description: "How Hive learned of an event: `hook` or `hive`. A source is open." };
  s.$defs.EventId.examples = ["0190a5b1-0000-7000-8000-000000000000"];
  s.$defs.KindName.$comment = "Each part is a name.";
  s.$defs.Actor.oneOf[0].title = "A person";
  return s;
};

// For each word that only describes, changes of it alone: one that changes it, one that brings it
// and one that takes it away, in the document and, for a word of a schema, in the envelope.
const WORDS = {
  description: {
    document: [
      ["the description of a schema of both sides changes", (d) => (schemas(d).Name.description = "A short name.")],
      ["the description of a refusal names one more code, as the generator writes it", (d) => {
        schemas(d).ErrorCode.oneOf.splice(1, 0, { const: "bad_body", type: "string" });
        things(d).get.responses[400]["x-hive-codes"].push("bad_body");
        things(d).get.responses[400].description = "Refused, with one of: bad_parameter, bad_body.";
      }],
      ["a resource that is built loses the text Reserved of its value", (d) => {
        d.paths["/v1/boards"] = { get: { responses: { 200: { description: "The boards." } } } };
        d["x-hive-reserved"] = [];
        schemas(d).Resource.oneOf[1].description = "The boards.";
      }],
      ["a description comes on a request", (d) => (schemas(d).NewThing.properties.size.description = "How big.")],
      ["the description of a parameter goes", (d) => delete things(d).get.parameters[0].description],
      ["the description of an answer goes", (d) => delete things(d).post.responses[201].description],
    ],
    envelope: [
      ["the description of a type changes", (s) => (s.$defs.RunId.description = "The id of one run.")],
      ["Source names one more source in its description", (s) => (s.$defs.Source.description = "How Hive learned of an event: `hook`, `hive` or `telemetry`. A source is open.")],
      ["a description comes beside a $ref of the root", (s) => (s.properties.id.description = "The id of the event.")],
      ["the description of the root goes", (s) => delete s.description],
    ],
  },
  title: {
    document: [
      ["the title of the document changes", (d) => (d.info.title = "Another test")],
      ["a title comes on a request", (d) => (schemas(d).Kind.title = "Kind")],
      ["the title of an answer goes", (d) => delete schemas(d).Thing.title],
    ],
    envelope: [
      ["the title of the root changes", (s) => (s.title = "An event of Hive")],
      ["a title comes on a type", (s) => (s.$defs.Version.title = "Version")],
      ["the title of an alternative goes", (s) => delete s.$defs.Actor.oneOf[0].title],
    ],
  },
  examples: {
    document: [
      ["the examples of an answer change", (d) => (schemas(d).Thing.examples = [{ name: "b" }])],
      ["examples come on a request", (d) => (schemas(d).NewThing.examples = [{ name: "a" }])],
      ["the examples of a parameter go", (d) => delete things(d).get.parameters[0].examples],
    ],
    envelope: [
      ["the examples of a type change", (s) => s.$defs.EventId.examples.push("0190a5b1-0000-7000-8000-000000000001")],
      ["examples come on the root", (s) => (s.examples = [{ id: "e" }])],
      ["the examples of a type go", (s) => delete s.$defs.EventId.examples],
    ],
  },
  $comment: {
    document: [
      ["the comment of a request changes", (d) => (schemas(d).NewThing.$comment = "A request, read strictly.")],
      ["a comment comes on a closed list of an answer", (d) => (schemas(d).Shape.$comment = "Closed.")],
      ["the comment of an answer goes", (d) => delete schemas(d).Thing.$comment],
    ],
    envelope: [
      ["the comment of a type changes", (s) => (s.$defs.KindName.$comment = "Each part is a name with a letter first.")],
      ["a comment comes in an alternative", (s) => (s.properties.actor.anyOf[1].$comment = "No actor.")],
      ["the comment of a type goes", (s) => delete s.$defs.KindName.$comment],
    ],
  },
  summary: {
    document: [
      ["the summary of an operation changes", (d) => (things(d).get.summary = "List every thing.")],
      ["a summary comes on an operation", (d) => (things(d).post.summary = "Make a thing.")],
      ["the summary of an operation goes", (d) => delete things(d).get.summary],
    ],
  },
  externalDocs: {
    document: [
      ["a link to more documentation changes", (d) => (things(d).get.externalDocs.url = "https://example.invalid/more")],
      ["a link comes on a request", (d) => (schemas(d).NewThing.externalDocs = { url: "https://example.invalid/new" })],
      ["the link of a tag goes", (d) => delete d.tags[0].externalDocs],
    ],
  },
  example: {
    document: [
      ["the example of a parameter changes", (d) => (things(d).get.parameters[0].example = 20)],
      ["an example comes on a parameter", (d) => (things(d).get.parameters[1].example = "name")],
      ["the example of a body goes", (d) => delete things(d).post.requestBody.content["application/json"].example],
    ],
  },
};

const RAISE = `${DOCUMENT}, at \`/info/version\`: the document differs from the base, and the head keeps the revision of the base, "1.4.0": it is 1.5.0. ${HOW.version}`;

for (const word of DESCRIBING_API) {
  const ofSchema = DESCRIBING.includes(word);
  test(ofSchema ? `the word ${word} only describes: it may change, come or go in the document and in the envelope, and a document that differs in it still raises its revision` : `the word ${word} only describes in the document: it may change, come or go there, a document that differs in it still raises its revision, and the envelope holds it`, () => {
    for (const [what, change] of WORDS[word].document) {
      const base = wordyDoc();
      const head = structuredClone(base);
      change(head);
      assert.notDeepEqual(head, base, what);
      head.info.version = "1.5.0";
      assert.deepEqual(documentProblems(base, head), { problems: [], unjudged: [] }, what);
      head.info.version = "1.4.0";
      assert.deepEqual(documentProblems(base, head).problems, [RAISE], what);
    }
    if (ofSchema) {
      for (const [what, change] of WORDS[word].envelope) {
        const head = wordySchema();
        change(head);
        assert.notDeepEqual(head, wordySchema(), what);
        assert.deepEqual(envelopeProblems(wordySchema(), head), [], what);
      }
    } else {
      // A word that JSON Schema does not have states in a schema, as in the canonical text of hive-core.
      const head = wordySchema();
      head.$defs.RunId[word] = "A run.";
      assert.deepEqual(envelopeProblems(wordySchema(), head), [`${SCHEMA}, the envelope at \`/$defs/RunId/${word}\`: the base has nothing, and the head has "A run.". ${HOW.envelope}`]);
    }
  });
}

test("the words of a schema that only describe are those that hive-core leaves out of the canonical text, and the document adds three of OpenAPI", () => {
  const golden = fs.readFileSync(path.join(here, "..", "..", "crates", "hive-core", "src", "event", "golden.rs"), "utf8");
  const line = /^const DESCRIBING: \[&str; \d+\] = \[([^\]]*)\];$/m.exec(golden);
  assert.ok(line, "crates/hive-core/src/event/golden.rs names the words that only describe in a line `const DESCRIBING`");
  assert.deepEqual([...line[1].matchAll(/"([^"]*)"/g)].map((m) => m[1]), DESCRIBING);
  assert.deepEqual(DESCRIBING_API, [...DESCRIBING, "summary", "externalDocs", "example"]);
});

test("deprecated states, as in the canonical text of hive-core: a value of the base keeps it, and a request may gain it", () => {
  passes("a parameter that is marked", (h) => (things(h).get.parameters[0].deprecated = true));
  passes("a name of a request that is marked", (h) => (schemas(h).NewThing.properties.size.deprecated = true));
  passes("an operation that is marked", (h) => (things(h).get.deprecated = true));
  const marked = docBase();
  things(marked).get.parameters[0].deprecated = true;
  schemas(marked).Thing.properties.size.deprecated = true;
  const unmarked = refusals((h) => (things(h).get.parameters[0].deprecated = false), marked);
  assert.deepEqual(unmarked, [`${DOCUMENT}, at \`/paths/~1v1~1things/get/parameters/0/deprecated\`: the base has true, and the head has false. ${HOW.keep}`]);
  const gone = refusals((h) => delete schemas(h).Thing.properties.size.deprecated, marked);
  assert.deepEqual(gone, [`${DOCUMENT}, at \`/components/schemas/Thing/properties/size/deprecated\`: the base has true, and the head has no such member. ${HOW.keep}`]);
  // And in the envelope it is held as well.
  const head = schemaBase();
  head.$defs.RunId.deprecated = true;
  assert.deepEqual(envelopeProblems(schemaBase(), head), [`${SCHEMA}, the envelope at \`/$defs/RunId/deprecated\`: the base has nothing, and the head has true. ${HOW.envelope}`]);
});

test("a name, or a member of a value, that reads as a word that describes is held, in the document and in the envelope", () => {
  const base = docBase();
  schemas(base).Thing.properties.title = { type: "string" };
  schemas(base).Thing.properties.summary = { const: { description: "a value", example: 1 } };
  schemas(base).NewThing.properties.size.default = { title: "a default" };
  const run = (change) => refusals(change, base).join("\n");
  assert.match(run((h) => delete schemas(h).Thing.properties.title), /at `\/components\/schemas\/Thing\/properties\/title`: the base has \{"type":"string"\}, and the head has no such member/);
  assert.match(run((h) => (schemas(h).Thing.properties.summary.const.description = "another value")), /at `\/components\/schemas\/Thing\/properties\/summary\/const\/description`: the base has "a value", and the head has "another value"/);
  assert.match(run((h) => delete schemas(h).Thing.properties.summary.const.example), /at `\/components\/schemas\/Thing\/properties\/summary\/const\/example`: the base has 1, and the head has no such member/);
  assert.match(run((h) => (schemas(h).NewThing.properties.size.default.title = "another")), /at `\/components\/schemas\/NewThing\/properties\/size\/default\/title`: the base has "a default", and the head has "another"/);
  // In the envelope: a member of every event named title, and a member of a value.
  const schema = schemaBase();
  schema.properties.title = { type: "string" };
  schema.$defs.Version.default = { description: "the first" };
  const head = structuredClone(schema);
  delete head.properties.title;
  head.$defs.Version.default.description = "the second";
  assert.deepEqual(envelopeProblems(schema, head), [
    `${SCHEMA}, the envelope at \`/properties/title\`: the base has {"type":"string"}, and the head has nothing. ${HOW.envelope}`,
    `${SCHEMA}, the envelope at \`/$defs/Version/default/description\`: the base has "the first", and the head has "the second". ${HOW.envelope}`,
  ]);
  assert.deepEqual(bare({ description: "a", properties: { description: { description: "b", type: "string" } }, const: { title: "c" }, $defs: { title: { $comment: "d" } }, items: { examples: [1] } }), { properties: { description: { type: "string" } }, const: { title: "c" }, $defs: { title: {} }, items: {} });
});

test("from git, words that only describe pass in the envelope, and in the document with a raised revision", (t) => {
  const r = repo(t, { [SCHEMA]: json(wordySchema()), [DOCUMENT]: json(wordyDoc()) });
  const schema = wordySchema();
  schema.$defs.Source.description = "How Hive learned of an event: `hook`, `hive` or `telemetry`. A source is open.";
  const doc = wordyDoc();
  schemas(doc).Name.description = "A short name.";
  const kept = r.judge(r.change({ [SCHEMA]: json(schema), [DOCUMENT]: json(doc) }));
  assert.equal(kept.status, 1, kept.text);
  assert.ok(kept.text.includes(RAISE), kept.text);
  assert.match(kept.text, /: 1 refusal\./);
  doc.info.version = "1.5.0";
  const out = r.judge(r.change({ [SCHEMA]: json(schema), [DOCUMENT]: json(doc) }));
  assert.equal(out.status, 0, out.text);
  assert.ok(out.text.includes(`- ${SCHEMA}: the envelope is the same but for words that only describe, 7 types of \`$defs\` with it\n`), out.text);
  assert.ok(out.text.includes(`- ${DOCUMENT}: only adds, from 1.4.0 to 1.5.0`), out.text);
  // Words of a kind are no part of the envelope.
  const kind = wordySchema();
  kind.$defs.Goal.description = "What the run is for.";
  const same = r.judge(r.change({ [SCHEMA]: json(kind) }));
  assert.equal(same.status, 0, same.text);
  assert.ok(same.text.includes(`- ${SCHEMA}: the envelope is the same, 7 types of \`$defs\` with it\n`), same.text);
});

test("the document is judged from git: a change that only adds passes, and one that does not read is refused", (t) => {
  const r = repo(t, { [DOCUMENT]: json(docBase()) });
  const grown = docBase();
  grown.info.version = "1.5.0";
  grown.paths["/v1/more"] = { get: { responses: { 200: { description: "More." } } } };
  const out = r.judge(r.change({ [DOCUMENT]: json(grown) }));
  assert.equal(out.status, 0, out.text);
  assert.match(out.text, /openapi\.json: only adds, from 1\.4\.0 to 1\.5\.0/);
  const broken = r.judge(r.change({ [DOCUMENT]: "[" }));
  assert.equal(broken.status, 1, broken.text);
  assert.match(broken.text, /openapi\.json: the head does not read as JSON/);
  const gone = r.judge(r.change({ [DOCUMENT]: null }));
  assert.equal(gone.status, 1, gone.text);
  assert.ok(gone.text.includes(`${DOCUMENT}: the base holds this file, and the head does not.`), gone.text);
  const bad = repo(t, { [DOCUMENT]: "[" });
  const unread = bad.judge(bad.change({ [DOCUMENT]: json(docBase()) }));
  assert.equal(unread.status, 2, unread.text);
  assert.match(unread.text, /openapi\.json: the base does not read as JSON/);
});

// ---- the formats of the test kit

const [SCENARIO, SCRIPT, VIEWS] = FORMATS;
const rust = (name, version) => `//! A module.\n\n/// The version.\npub const ${name}: u32 = ${version};\n`;
const kitBase = { [SCENARIO.file]: rust("VERSION", 1), [SCRIPT.file]: rust("SCRIPT", 1), [VIEWS.file]: rust("FORMAT", 3) };

test("the version of a format of the test kit is read from the one line that declares it", () => {
  assert.deepEqual(declared(rust("VERSION", 12), "VERSION"), [12]);
  assert.deepEqual(declared(`${rust("VERSION", 1)}pub const VERSION: u32 = 2;\n`, "VERSION"), [1, 2]);
  assert.deepEqual(declared("    pub const VERSION: u32 = 1;\npub const VERSION: u64 = 1;\npub const VERSIONS: u32 = 1;\n", "VERSION"), []);
  assert.deepEqual(declared("pub const VERSION: u32 = 1;\r\n", "VERSION"), [1]);
});

test("a format of the test kit that stays or rises passes", (t) => {
  const r = repo(t, kitBase);
  const out = r.judge(r.change({ [SCENARIO.file]: rust("VERSION", 2), [VIEWS.file]: `${rust("FORMAT", 3)}// A later line.\n` }));
  assert.equal(out.status, 0, out.text);
  assert.ok(out.text.includes(`${SCENARIO.file}: ${SCENARIO.what} is 2, and the base has 1`), out.text);
  assert.ok(out.text.includes(`${VIEWS.file}: ${VIEWS.what} is 3, and the base has 3`), out.text);
  assert.ok(out.text.includes(`- ${SCRIPT.file}: the same`), out.text);
  // A file that the head leaves as it is keeps its version, even where the base declares two. Where
  // the head changes such a file, nothing says which version to hold it to.
  const two = repo(t, { [SCENARIO.file]: `${rust("VERSION", 1)}pub const VERSION: u32 = 2;\n` });
  const kept = two.judge(two.change({ "README.md": "A repository.\n" }));
  assert.equal(kept.status, 0, kept.text);
  const changed = two.judge(two.change({ [SCENARIO.file]: rust("VERSION", 2) }));
  assert.equal(changed.status, 2, changed.text);
  assert.ok(changed.text.includes(`${SCENARIO.file}: the base declares VERSION in 2 lines, so nothing says which of them is ${SCENARIO.what}.`), changed.text);
});

test("a format of the test kit that falls, or that the guard no longer finds, is refused", (t) => {
  const r = repo(t, kitBase);
  const out = r.judge(r.change({ [SCENARIO.file]: rust("VERSION", 0), [SCRIPT.file]: "//! The line moved away.\n", [VIEWS.file]: null }));
  assert.equal(out.status, 1, out.text);
  assert.ok(out.text.includes(`${SCENARIO.file}: the base declares ${SCENARIO.what} as 1, in the line \`pub const VERSION: u32 = 1;\`, and the head as 0, which is lower. ${HOW.format}`), out.text);
  assert.ok(out.text.includes(`${SCRIPT.file}: the base declares ${SCRIPT.what} in the line \`pub const SCRIPT: u32 = 1;\`, and the head has no such line, so the guard no longer finds it. ${HOW.format}`), out.text);
  assert.ok(out.text.includes(`${VIEWS.file}: the base declares ${VIEWS.what} in the line \`pub const FORMAT: u32 = 3;\`, and the head has no such file, so the guard no longer finds it.`), out.text);
  const twice = formatProblems(SCENARIO, rust("VERSION", 1), `${rust("VERSION", 1)}pub const VERSION: u32 = 2;\n`);
  assert.match(twice.problems.join("\n"), /and the head has 2 such lines, so the guard no longer finds it/);
  // A base that declares none holds nothing, and one that declares two says no one version.
  assert.deepEqual(formatProblems(SCENARIO, "//! Nothing yet.\n", null).problems, []);
  assert.match(formatProblems(SCENARIO, `${rust("VERSION", 1)}pub const VERSION: u32 = 2;\n`, rust("VERSION", 2)).unjudged.join("\n"), /the base declares VERSION in 2 lines/);
});

// ---- the commits that the guard holds, and how it runs

test("the guard holds what would land: a change that left the base earlier is merged into the base of today", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES), "README.md": "A repository.\n" });
  // The change starts from the base, and the base then gains a ledger line that the change lacks.
  const head = r.change({ "README.md": "A repository, changed.\n" });
  const today = r.commit({ [LEDGER]: ledgerOf(...LINES, line("agent.finished", 1)) }, "a line of the ledger, merged");
  const out = r.judge(head, today);
  assert.equal(out.status, 0, out.text);
  // A change that does not merge into the base is not judged.
  const conflict = r.change({ [LEDGER]: ledgerOf(...LINES, line("agent.ended", 1)) }, r.base);
  const stuck = r.judge(conflict, today);
  assert.equal(stuck.status, 2, stuck.text);
  assert.match(stuck.text, /The guard cannot judge the change: the change does not merge into [0-9a-f]+ as it stands, so nothing says what would land\. In conflict: crates\/hive-core\/golden\/ledger\.txt\. Bring the change up to date/);
});

test("the guard leaves the repository as it was, without an object of the merge", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES), "README.md": "A repository.\n" });
  const head = r.change({ "README.md": "A repository, changed.\n" });
  const today = r.commit({ [LEDGER]: ledgerOf(...LINES, line("agent.finished", 1)) }, "a line of the ledger, merged");
  const objects = () => r.git("count-objects", "-v");
  const before = objects();
  assert.equal(r.judge(head, today).status, 0);
  assert.equal(objects(), before);
  assert.equal(r.git("status", "--porcelain"), "");
});

test("by hand the guard ends with 0, 1 or 2, and says why", (t) => {
  const r = repo(t, { [LEDGER]: ledgerOf(...LINES) });
  const run = (...args) => spawnSync(process.execPath, [script, ...args], { cwd: r.dir, encoding: "utf8" });
  const holds = r.change({ [LEDGER]: ledgerOf(...LINES, line("agent.finished", 1)) });
  const ok = run("--base", r.base, "--head", holds);
  assert.equal(ok.status, 0, ok.stdout + ok.stderr);
  assert.ok(ok.stdout.startsWith(`The change holds every frozen contract of its base, ${r.base.slice(0, 9)}, in what ${holds.slice(0, 9)} lands:\n`), ok.stdout);
  const dropped = r.change({ [LEDGER]: ledgerOf(LINES[0]) });
  const no = run(`--base=${r.base}`, `--head=${dropped}`);
  assert.equal(no.status, 1, no.stdout + no.stderr);
  assert.match(no.stdout, /2 refusals\. A frozen contract grows only by a contract change that only adds, and docs\/testing\.md says what the guard holds\.\n$/);
  const unknown = run("--base", r.base, "--head", "no-such-commit");
  assert.equal(unknown.status, 2, unknown.stdout);
  assert.match(unknown.stdout, /The guard cannot judge the change: there is no commit no-such-commit for --head\./);
  // Without --head the guard holds HEAD, and without --base the branch main where there is no remote.
  r.git("checkout", "--quiet", "--detach", dropped);
  assert.equal(run().status, 1);
  r.git("checkout", "--quiet", "main");
  assert.equal(run().status, 0);
  for (const args of [["--tip", r.base], ["--base"], ["--head", ""]]) {
    const wrong = run(...args);
    assert.equal(wrong.status, 2, args.join(" "));
    assert.match(wrong.stderr, /^Usage: node tools\/ci\/frozen\.mjs \[--base <rev>\] \[--head <rev>\]/);
  }
  assert.deepEqual(rangeOf(["--base", "a", "--head=b"]), { base: "a", head: "b" });
  // Outside a repository there is nothing to judge.
  const nowhere = spawnSync(process.execPath, [script], { cwd: scratch(t), encoding: "utf8", env: { ...process.env, GIT_CEILING_DIRECTORIES: os.tmpdir() } });
  assert.equal(nowhere.status, 2, nowhere.stdout + nowhere.stderr);
  assert.match(nowhere.stdout, /The guard cannot judge the change: git finds no repository here/);
});

test("a base that holds none of the frozen contracts holds the change to nothing", (t) => {
  const r = repo(t, { "README.md": "A repository.\n" });
  const out = r.judge(r.change({ [LEDGER]: ledgerOf(...LINES), [SCHEMA]: json(schemaBase()), [DOCUMENT]: json(docBase()), ...kitBase }));
  assert.equal(out.status, 0, out.text);
  for (const file of [LEDGER, SCHEMA, DOCUMENT, ...FORMATS.map((f) => f.file)]) assert.ok(out.text.includes(`- ${file}: not in the base, so nothing is frozen there`), `${file}\n${out.text}`);
});

test("the guard prints at most its first refusals and says how many it leaves out", (t) => {
  const many = Array.from({ length: MOST + 3 }, (_, i) => line(`run.k${i}`, 1));
  const r = repo(t, { [LEDGER]: ledgerOf(...many) });
  const out = r.judge(r.change({ [LEDGER]: ledgerOf() }));
  assert.equal(out.status, 1);
  assert.equal(out.text.split("\n\n").filter((p) => p.startsWith(`${LEDGER}, line `)).length, MOST);
  assert.match(out.text, /And 3 more refusals, which this list leaves out\./);
  assert.match(out.text, new RegExp(`: ${MOST + 3} refusals\\.`));
});
