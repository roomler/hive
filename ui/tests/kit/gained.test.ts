// What the check of the recorded answers lets the contract gain, rule by rule: an invented document
// of a library, a recording of two of its routes, and what a mock answers now. And the document of
// the API itself, over a recording of the Cockpit. No mock runs.

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import type { Document } from "../../src/api/generate/document.ts";
import type { Schema } from "../../src/api/generate/schema.ts";
import { type File, holds, path, text } from "./record.ts";

const word: Schema = { type: "string" };
const ref = (name: string): Schema => ({ $ref: `#/components/schemas/${name}` });
const object = (properties: Record<string, Schema>, required: string[]): Schema => ({ type: "object", properties, required, additionalProperties: false });
const route = (id: string, schema: Schema) => ({ get: { operationId: id, responses: { "200": { content: { "application/json": { schema } } } } } });

/** The document of an invented library. */
const LIBRARY: Document = {
  info: { version: "1.2.0" },
  paths: {
    "/v1/shelves/{shelf}": route("shelves.get", ref("Shelf")),
    "/v1/shelves/newest": route("shelves.newest", ref("Newest")),
    "/v1/shelves": route("shelves.list", object({ items: { type: "array", items: ref("Shelf") }, next: word }, ["items"])),
  },
  components: {
    schemas: {
      Shelf: object(
        {
          name: word,
          room: word,
          lit: { type: "boolean" },
          note: { type: ["string", "null"] },
          first: { anyOf: [ref("Book"), { type: "null" }] },
          owner: ref("Owner"),
          size: { allOf: [ref("Size"), object({ depth: { type: "integer" }, unit: word }, ["unit"])] },
          marks: { type: "object", additionalProperties: ref("Mark") },
          cover: { anyOf: [object({ paint: word, paper: word }, ["paint"]), object({ paint: word, paper: word, cloth: word }, ["paint", "paper", "cloth"])] },
          spine: { anyOf: [object({ paint: word, paper: word }, ["paint"]), object({ paint: word, paper: word }, ["paint", "paper"])] },
        },
        ["name", "room"],
      ),
      Newest: object({ name: word, since: word }, ["name"]),
      Book: object({ title: word, pages: { type: "integer" } }, ["title"]),
      Owner: {
        oneOf: [
          object({ kind: { const: "person" }, name: word, desk: word }, ["kind", "name"]),
          object({ kind: { const: "club" }, name: word, seats: { type: "integer" }, desk: word }, ["kind", "name", "desk"]),
        ],
      },
      Size: object({ width: { type: "integer" }, height: { type: "integer" }, unit: word }, ["width"]),
      Mark: object({ colour: word, by: word }, ["colour"]),
    },
  },
};

type Shelf = Record<string, unknown>;

/** What the mock answered when it was recorded: a list of two shelves, one of them, and the newest. */
function recorded(): File {
  const first = {
    name: "A",
    room: "north",
    first: { title: "One" },
    owner: { kind: "person", name: "Ada" },
    size: { width: 3 as number, unit: "m" },
    marks: { old: { colour: "red" } },
    cover: { paint: "blue" },
    spine: { paint: "blue" },
  };
  const answers = [
    { asked: "/v1/shelves?limit=2", answer: { items: [first, { name: "B", room: "south", note: null, owner: { kind: "club", name: "Chess", desk: "2" } }] } },
    { asked: "/v1/shelves/a", answer: first },
    { asked: "/v1/shelves/newest", answer: { name: "B" } },
  ];
  return JSON.parse(JSON.stringify({ log: "library", after: 1, chosen: null, answers })) as File;
}

/** Each change of what the mock answers, with the fields that the check names, or `null` where it
 * is a fault. `rows` are the shelves of the list, `one` the shelf by its name. */
const CHANGES: [string, string[] | null, (rows: Shelf[], one: Shelf, file: File) => void][] = [
  ["nothing", [], () => undefined],
  // What the contract may gain.
  ["an optional field in one row", ["Shelf.lit"], (rows) => (rows[0]!.lit = true)],
  ["the same field at several places is named once", ["Shelf.lit"], (rows, one) => [...rows, one].forEach((shelf) => (shelf.lit = true))],
  ["an optional field that the row before it holds already", ["Shelf.size"], (rows) => (rows[1]!.size = { width: 1, unit: "m" })],
  ["an optional field that stands before the others", ["Shelf.lit"], (rows) => (rows[1] = { lit: false, ...rows[1] })],
  ["an optional field behind anyOf", ["Book.pages"], (rows) => ((rows[0]!.first as Shelf).pages = 7)],
  ["an optional field of the alternative that the value is", ["Owner.desk"], (rows) => ((rows[0]!.owner as Shelf).desk = "4")],
  ["an optional field where another alternative requires one that is not there", ["Shelf.cover.paper"], (_, one) => ((one.cover as Shelf).paper = "fine")],
  ["optional fields of both parts of allOf", ["Size.height", "Shelf.size.depth"], (_, one) => Object.assign(one.size as Shelf, { height: 2, depth: 1 })],
  ["an optional field of a value of a map", ["Mark.by"], (_, one) => ((one.marks as Record<string, Shelf>).old!.by = "Ada")],
  ["an optional field of a route without a value in its path", ["Newest.since"], (_, __, file) => ((file.answers[2]!.answer as Shelf).since = "May")],
  ["an optional field of an answer without a name of its own", ["/v1/shelves?limit=2.next"], (_, __, file) => ((file.answers[0]!.answer as Shelf).next = "p2")],
  // What stays a fault.
  ["another value", null, (rows) => (rows[0]!.room = "east")],
  ["another value beside a new field", null, (rows) => Object.assign(rows[0]!, { lit: true, room: "east" })],
  ["a recorded field that is gone", null, (rows) => delete rows[0]!.first],
  ["a recorded null that is gone", null, (rows) => delete rows[1]!.note],
  ["a null for a field that the recording lacks", null, (rows) => (rows[0]!.note = null)],
  ["a value for a recorded null", null, (rows) => (rows[1]!.note = "dusty")],
  ["a field that the schema does not know", null, (rows) => (rows[0]!.colour = "red")],
  ["a field that another schema knows", null, (rows) => (rows[0]!.pages = 7)],
  ["a field that the other alternative knows", null, (rows) => ((rows[0]!.owner as Shelf).seats = 7)],
  ["a field that the route of a value knows, at the route of its own", null, (_, __, file) => ((file.answers[2]!.answer as Shelf).lit = true)],
  ["a field that one of two alternatives requires, where the value can be of both", null, (_, one) => ((one.spine as Shelf).paper = "fine")],
  ["a new key of a map", null, (_, one) => ((one.marks as Shelf).fresh = { colour: "blue" })],
  ["another order of the rows", null, (rows) => rows.reverse()],
  ["a row more", null, (rows) => rows.push({ name: "C", room: "west" })],
  ["a row fewer", null, (rows) => rows.pop()],
  ["another order of the fields", null, (rows) => (rows[1] = Object.fromEntries(Object.entries(rows[1]!).reverse()))],
  ["another target", null, (_, __, file) => Object.assign(file.answers[1]!, { asked: "/v1/rooms/a" })],
];

/** What the check says of `now` over the fixture `held`: the fields that it names, or `null`. */
function checked(held: string, now: File, document: Document): string[] | null {
  const folder = mkdtempSync(join(tmpdir(), "hive-gained-test-"));
  try {
    const file = join(folder, "whole.json");
    writeFileSync(file, held);
    const gained = new Set<string>();
    const same = holds(file, now, gained, document);
    if (!same) assert.deepEqual([...gained], [], "a fixture that is wrong names no field");
    return same ? [...gained] : null;
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

for (const [what, expected, change] of CHANGES) {
  test(`${what}: ${expected === null ? "a fault" : `no fault, ${expected.join(" and ") || "nothing"} named`}`, () => {
    const now = recorded();
    change((now.answers[0]!.answer as { items: Shelf[] }).items, now.answers[1]!.answer as Shelf, now);
    assert.deepEqual(checked(text(recorded()), now, LIBRARY), expected);
  });
}

test("a field that the document requires is a fault where the recording lacks it", () => {
  for (const [at, lacks] of [
    ["a field of a schema", (file: File) => delete (file.answers[1]!.answer as Shelf).room],
    ["a field that one alternative requires and another does not", (file: File) => delete ((file.answers[0]!.answer as { items: Shelf[] }).items[1]!.owner as Shelf).desk],
    ["a field that one part of allOf requires and another does not", (file: File) => delete ((file.answers[1]!.answer as Shelf).size as Shelf).unit],
  ] as const) {
    const held = recorded();
    lacks(held);
    assert.equal(checked(text(held), recorded(), LIBRARY), null, at);
  }
});

test("an answer of a target that the document does not know gains nothing", () => {
  const rooms = (answer: Shelf): File => ({ ...recorded(), answers: [{ asked: "/v1/rooms/a", answer }] });
  assert.equal(checked(text(rooms({ name: "A" })), rooms({ name: "A", lit: true }), LIBRARY), null);
});

test("a schema that cannot be read is an error that names it", () => {
  const library = (schema: Schema, more: Record<string, Schema> = {}): Document => ({ ...LIBRARY, components: { schemas: { ...LIBRARY.components.schemas, ...more, Mark: schema } } });
  const now = recorded();
  (((now.answers[1]!.answer as Shelf).marks as Record<string, Shelf>).old as Shelf).by = "Ada";
  const mark = LIBRARY.components.schemas.Mark!;
  for (const [document, said] of [
    [library(ref("Mark")), /^the schema Mark refers to itself before it says anything, by Mark, Mark$/],
    [library({ anyOf: [mark, ref("Sign")] }, { Sign: { allOf: [ref("Mark")] } }), /^the schema Mark refers to itself before it says anything, by Mark, Sign, Mark$/],
    [library({ anyOf: [mark, ref("Gone")] }), /^the schema Mark refers to #\/components\/schemas\/Gone, which is no schema of the document$/],
    [library({ anyOf: [mark, { description: "a mark" }] }), /^the schema Mark has none of .* and type: \{"description":"a mark"\}$/],
    [library({ oneOf: [mark, null as unknown as Schema] }), /^the schema Mark is null, where an object of keywords is read$/],
  ] as const) {
    assert.throws(() => checked(text(recorded()), now, document), { name: "Refusal", message: said });
  }
  // A schema that holds itself in a field is none of these, and nor is an alternative that is a word.
  const nested = object({ colour: word, by: word, under: ref("Mark") }, ["colour"]);
  assert.deepEqual(checked(text(recorded()), now, library({ anyOf: [{ const: "none" }, { enum: ["some"] }, nested] })), ["Mark.by"]);
});

test("a fixture that is no JSON, or no recording, is a fault", () => {
  for (const held of ["", "<<<<<<<", "null\n", "{}\n"]) assert.equal(checked(held, recorded(), LIBRARY), null, held);
});

test("the document of the API lets a view of the Cockpit gain a field that it does not require, and no other", () => {
  const file = path("export-214", 4332, false);
  /** What a mock answers that gives the page of the sessions, and its first session, these fields. */
  const given = (page: Shelf, view: Shelf): File => {
    const now = JSON.parse(readFileSync(file, "utf8")) as File;
    const sessions = now.answers.find((one) => one.asked.startsWith("/v1/sessions"))!.answer as { items: Shelf[] };
    Object.assign(sessions, page);
    Object.assign(sessions.items[0]!, view);
    return now;
  };
  const gained = new Set<string>();
  assert.ok(holds(file, given({ left_out: 3 }, {}), gained));
  assert.deepEqual([...gained], ["SessionViewPage.left_out"]);
  assert.equal(holds(file, given({}, { left_out: 3 })), false, "the field of the page in a view of it");
});
