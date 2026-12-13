// The generator of the types of the API. Each rule is held by schemas and routes of the test's
// own against a text that the test states, each form that the generator refuses by the sentence
// of its refusal, and the document as the checkout holds it by what it names.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { type Document, generated } from "../../src/api/generate/document.ts";
import { DOCUMENT, GENERATED } from "../../src/api/generate/paths.ts";
import { about, typeOf as typeAmong } from "../../src/api/generate/schema.ts";

/** The names of the schemas of the document of a test of one schema. */
const NAMES: ReadonlySet<string> = new Set(["A", "B", "Run", "RunView", "X"]);

/** The type text of one schema, of a document whose schemas are of the names of `NAMES`. */
function typeOf(schema: unknown, at = "at hand"): string {
  return typeAmong(schema, at, NAMES);
}

/** The sentence of a refusal at a schema. */
function refusedSchema(at: string, found: string): { name: string; message: string } {
  return { name: "Refusal", message: `the schema ${at} ${found}: teach src/api/generate/schema.ts this form, or keep it out of the document` };
}

/** The sentence of a refusal at a route or a path. */
function refusedRoute(at: string, found: string): { name: string; message: string } {
  return { name: "Refusal", message: `${at} ${found}: teach src/api/generate/document.ts this form, or keep it out of the document` };
}

/** A document of these paths and schemas. */
function documentOf(paths: unknown, schemas: Record<string, unknown> = {}): Document {
  return { info: { version: "1.0.0" }, paths, components: { schemas } } as Document;
}

/** A document of one route `x.get`, GET /v1/x answering a string, with these keywords instead. */
function routeOf(keywords: Record<string, unknown>, path = "/v1/x"): Document {
  const answer = { "200": { content: { "application/json": { schema: { type: "string" } } } } };
  return documentOf({ [path]: { get: { operationId: "x.get", responses: answer, ...keywords } } });
}

test("a reference names the type of the schema that it reaches", () => {
  assert.equal(typeOf({ $ref: "#/components/schemas/RunView" }), "RunView");
  assert.equal(typeOf({ $ref: "#/components/schemas/RunView", description: "The run." }), "RunView");
});

test("a constant is its value, and a list of values is the union of its values", () => {
  assert.equal(typeOf({ const: "idle", type: "string" }), '"idle"');
  assert.equal(typeOf({ const: true, type: "boolean" }), "true");
  assert.equal(typeOf({ const: 3, type: "integer" }), "3");
  assert.equal(typeOf({ const: 1.5, type: "number" }), "1.5");
  assert.equal(typeOf({ const: null }), "null");
  assert.equal(typeOf({ enum: ["a", "b"], type: "string" }), '("a") | ("b")');
  assert.equal(typeOf({ enum: [1, 2], type: "integer" }), "(1) | (2)");
  assert.equal(typeOf({ enum: ["a", null], type: ["string", "null"] }), '("a") | (null)');
  assert.equal(typeOf({ enum: ["a"] }), '"a"');
});

test("alternatives are their union, each once, and a combination is their intersection", () => {
  assert.equal(typeOf({ oneOf: [{ type: "string" }, { type: "integer" }] }), "(string) | (number)");
  assert.equal(typeOf({ anyOf: [{ $ref: "#/components/schemas/X" }, { type: "null" }] }), "(X) | (null)");
  assert.equal(typeOf({ oneOf: [{ const: "a" }, { const: "b" }] }), '("a") | ("b")');
  assert.equal(typeOf({ oneOf: [{ type: "string" }, { type: "string", minLength: 1 }] }), "string");
  assert.equal(typeOf({ allOf: [{ $ref: "#/components/schemas/A" }, { $ref: "#/components/schemas/B" }] }), "(A) & (B)");
  assert.equal(typeOf({ allOf: [{ $ref: "#/components/schemas/A" }] }), "(A)");
});

test("a list is open wherever one of its values is other, as one constant or in a list of several", () => {
  assert.equal(typeOf({ enum: ["a", "other"], type: "string" }), 'Open<("a") | ("other")>');
  assert.equal(typeOf({ oneOf: [{ const: "a" }, { const: "other" }] }), 'Open<("a") | ("other")>');
  assert.equal(
    typeOf({ oneOf: [{ enum: ["paused"], type: "string" }, { const: "starting", type: "string" }, { const: "other", type: "string", description: "A later state." }] }),
    'Open<("paused") | ("starting") | ("other")>',
  );
  assert.equal(typeOf({ anyOf: [{ enum: ["a", "b"] }, { const: "other" }] }), 'Open<("a") | ("b") | ("other")>');
  assert.equal(typeOf({ oneOf: [{ enum: ["a", "other"] }, { const: "b" }] }), 'Open<("a") | ("other") | ("b")>');
});

test("a list of types is the union of the schema under each of its types", () => {
  assert.equal(typeOf({ type: ["integer", "null"], minimum: 0 }), "(number) | (null)");
  assert.equal(typeOf({ type: ["array", "null"], items: { type: "string" } }), "((string)[]) | (null)");
  assert.equal(typeOf({ type: ["string", "null"], maxLength: 3 }), "(string) | (null)");
});

test("null, a boolean, a number and a string are their type, whatever bounds they carry", () => {
  assert.equal(typeOf({ type: "null" }), "null");
  assert.equal(typeOf({ type: "boolean", default: true }), "boolean");
  assert.equal(typeOf({ type: "integer", format: "uint32", minimum: 0, maximum: 4294967295 }), "number");
  assert.equal(typeOf({ type: "number", exclusiveMinimum: 0 }), "number");
  assert.equal(typeOf({ type: "string", format: "uuid", pattern: "^[a-z]+$", minLength: 1, maxLength: 9, not: { pattern: "^con$" } }), "string");
});

test("an object is its properties, those not required optional, or a record", () => {
  assert.equal(
    typeOf({ type: "object", properties: { id: { type: "string" }, note: { type: "string" } }, required: ["id"], additionalProperties: false }),
    "{ id: string; note?: string; }",
  );
  assert.equal(typeOf({ type: "object", properties: { "Last-Event-ID": { type: "string" } } }), '{ "Last-Event-ID"?: string; }');
  assert.equal(typeOf({ type: "object", properties: { toString: { type: "string" } }, required: ["toString"] }), "{ toString: string; }");
  assert.equal(typeOf({ type: "object", additionalProperties: { type: "integer" } }), "{ [key: string]: number }");
  assert.equal(typeOf({ type: "object" }), "{ [key: string]: unknown }");
});

test("an array is an array of its items", () => {
  assert.equal(typeOf({ type: "array", items: { type: "boolean" }, minItems: 1, uniqueItems: true }), "(boolean)[]");
  assert.equal(typeOf({ type: "array", items: { $ref: "#/components/schemas/Run" } }), "(Run)[]");
  assert.equal(typeOf({ type: "array", items: { type: "array", items: { type: "integer" } } }), "((number)[])[]");
});

test("a description gives its first sentence as one line of a doc comment, which it never closes early", () => {
  assert.equal(about("The run. It has steps."), "/** The run. */\n");
  assert.equal(about("A line\nthat wraps."), "/** A line that wraps. */\n");
  assert.equal(about("Ends at */ here. Then more."), "/** Ends at * / here. */\n");
  assert.equal(about(undefined), "");
});

test("a document gives its types and the entries of its routes, of a path, a query, headers, a body and a stream", () => {
  const document = {
    info: { version: "1.2.0" },
    paths: {
      "/v1/runs/{run}": {
        get: {
          operationId: "runs.get",
          summary: "One run.",
          tags: ["runs"],
          security: [],
          "x-hive-credential": "any",
          parameters: [
            { name: "run", in: "path", required: true, description: "The id.", example: "r-1", schema: { type: "string", minLength: 1 } },
            { name: "depth", in: "query", required: false, style: "form", explode: false, schema: { type: "integer", minimum: 0 } },
            { name: "tags", in: "query", required: true, style: "form", explode: false, schema: { type: "array", items: { type: "string" } } },
            { $ref: "#/components/parameters/Hive-Nonce" },
          ],
          responses: {
            "200": { description: "The run.", headers: {}, content: { "application/json": { schema: { $ref: "#/components/schemas/Run" } } } },
            "404": { description: "", content: { "text/plain": {} }, "x-hive-codes": [] },
          },
        },
      },
      "/v1/codes": {
        post: {
          operationId: "codes.make",
          requestBody: { required: true, description: "A request.", content: { "application/json": { schema: { $ref: "#/components/schemas/CodeRequest" } } } },
          responses: { "201": { content: { "application/json": { schema: { $ref: "#/components/schemas/Code" } } } } },
        },
      },
      "/v1/events/live": {
        get: {
          operationId: "events.live",
          parameters: [
            { name: "Last-Event-ID", in: "header", required: false, schema: { type: "string" } },
            { name: "Want", in: "header", required: true, schema: { type: "boolean" } },
          ],
          responses: {
            "200": {
              "x-hive-stream": { retry_ms: 1 },
              content: {
                "text/event-stream": {
                  schema: { type: "string" },
                  "x-hive-frames": [
                    { event: "event", id: true, description: "An event.", data: { $ref: "#/components/schemas/Run" } },
                    { event: "caught_up", id: false, data: { type: "object", properties: { at: { type: "string" } }, required: ["at"] } },
                  ],
                },
              },
            },
          },
        },
      },
    },
    components: {
      schemas: {
        Run: {
          description: "One run. It has steps.",
          type: "object",
          properties: { id: { type: "string" }, state: { oneOf: [{ const: "idle", type: "string" }, { const: "other", type: "string" }] } },
          required: ["id", "state"],
          additionalProperties: false,
        },
        Code: { type: "string", pattern: "^[a-z]{8}$" },
        CodeRequest: { type: "object", properties: { project: { type: ["string", "null"] } } },
        Alpha: { const: "a", type: "string", description: "The first letter. It comes first." },
      },
    },
  };
  const expected = [
    "// Made by src/api/generate from crates/hive-api/openapi.json. Never edited by hand: `just ui`",
    "// makes it again, and git ignores it.",
    "",
    "/** A value of an open list: one that this build knows, or one of a later revision. */",
    "export type Open<Known extends string> = Known | (string & {});",
    "",
    "/** The version of the document that this file was made from. */",
    'export type DocumentVersion = "1.2.0";',
    "",
    "/** The first letter. */",
    'export type Alpha = "a";',
    "",
    "export type Code = string;",
    "",
    "export type CodeRequest = { project?: (string) | (null); };",
    "",
    "/** One run. */",
    'export type Run = { id: string; state: Open<("idle") | ("other")>; };',
    "",
    "/** Every route of the document, by its id. */",
    "export interface Operations {",
    '  "codes.make": { method: "POST"; path: "/v1/codes"; values: {  }; query: {  }; headers: {  }; body: CodeRequest; answer: Code; stream: false; };',
    '  "events.live": { method: "GET"; path: "/v1/events/live"; values: {  }; query: {  }; headers: { "Last-Event-ID"?: string; Want: boolean; }; body: never; answer: ReadableStream<Uint8Array>; stream: true; };',
    '  "runs.get": { method: "GET"; path: "/v1/runs/{run}"; values: { run: string; }; query: { depth?: number; tags: (string)[]; }; headers: {  }; body: never; answer: Run; stream: false; };',
    "}",
    "",
    "/** The data of each frame of the stream, by the name of the frame. */",
    "export interface Frames {",
    "  event: Run;",
    "  caught_up: { at: string; };",
    "}",
    "",
  ].join("\n");
  assert.equal(generated(document as Document), expected);
});

test("a schema of a form that the generator does not know is refused, with a sentence that names it", () => {
  assert.throws(() => typeOf({ $ref: "#/components/schemas/A", properties: { id: { type: "string" } } }, "Run"), {
    name: "Refusal",
    message: "the schema Run has the keyword properties beside $ref: teach src/api/generate/schema.ts this form, or keep it out of the document",
  });
  const refused: [unknown, string][] = [
    [{ $ref: "#/components/schemas/A", oneOf: [{ type: "string" }] }, "has both $ref and oneOf"],
    [{ oneOf: [{ type: "string" }], properties: { id: { type: "string" } } }, "has the keyword properties beside oneOf"],
    [{ anyOf: [{ type: "string" }], type: "object" }, "has the keyword type beside anyOf"],
    [{ allOf: [{ $ref: "#/components/schemas/A" }], properties: { id: { type: "string" } } }, "has the keyword properties beside allOf"],
    [{ oneOf: [{ type: "string" }], anyOf: [{ type: "integer" }] }, "has both oneOf and anyOf"],
    [{ anyOf: [{ type: "string" }], allOf: [{ type: "string" }] }, "has both anyOf and allOf"],
    [{ oneOf: [] }, "has [] under oneOf, where the generator reads a list of one item or more"],
    [{ type: "object", properties: { id: { type: "string" } }, additionalProperties: { type: "integer" } }, "has properties and additionalProperties of a schema beside them"],
    [{ type: "object", properties: { id: { type: "string" } }, additionalProperties: true }, "has properties and additionalProperties true beside them"],
    [{ type: "object", additionalProperties: false }, "has no properties and additionalProperties false"],
    [{ type: "object", patternProperties: { "^x-": { type: "integer" } } }, "has the keyword patternProperties beside type object"],
    [{ type: "object", properties: {} }, "has {} under properties, where the generator reads one property or more"],
    [{ type: "object", properties: { id: { type: "string" } }, required: ["name"] }, 'requires "name", which is none of its properties'],
    [{ type: "object", properties: { id: { type: "string" } }, required: "id" }, 'has "id" under required, where the generator reads a list of names'],
    [{ type: "object", properties: { id: { type: "string" } }, required: { id: true } }, 'has {"id":true} under required, where the generator reads a list of names'],
    [{ type: "array", prefixItems: [{ type: "integer" }, { type: "string" }] }, "has the keyword prefixItems beside type array"],
    [{ type: "array" }, "is an array that names no items"],
    [{ type: "string", if: { const: "a" }, then: { maxLength: 1 } }, "has the keyword if beside type string"],
    [{ type: "string", nullable: true }, "has the keyword nullable beside type string"],
    [{ type: "integer", items: { type: "string" } }, "has the keyword items beside type integer"],
    [true, "is true, where the generator reads an object of keywords"],
    [false, "is false, where the generator reads an object of keywords"],
    [{ $ref: "#/components/headers/Allow" }, 'refers to "#/components/headers/Allow", which is no schema of the document under #/components/schemas/'],
    [{ $ref: "other.json#/components/schemas/Run" }, 'refers to "other.json#/components/schemas/Run", which is no schema of the document under #/components/schemas/'],
    [{ $ref: "#/components/schemas/Run/properties/id" }, 'is named "Run/properties/id", which TypeScript cannot spell as the name of a type'],
    [{ type: "date" }, 'has the type "date", which is no type of JSON Schema that the generator reads'],
    [{ type: [] }, "has an empty list under type"],
    [{ description: "Anything." }, "has none of $ref, const, enum, oneOf, anyOf, allOf, type"],
    [{ const: { a: 1 } }, 'has the value {"a":1}, which is no string, number, boolean or null'],
    [{ const: "a", type: "integer" }, 'has the value "a", which is not of its type "integer"'],
    [{ enum: [1.5], type: "integer" }, 'has the value 1.5, which is not of its type "integer"'],
    [JSON.parse('{"const": 9007199254740993}'), "has the value 9007199254740992, which a number of JavaScript does not hold exactly"],
    [{ enum: ["a", "other", null] }, 'is an open list, one of whose values is "other", with the value null, which is no string'],
    [{ oneOf: [{ const: 1 }, { const: "other" }] }, 'is an open list, one of whose values is "other", with the value 1, which is no string'],
  ];
  for (const [schema, found] of refused) assert.throws(() => typeOf(schema, "Run"), refusedSchema("Run", found), found);
  // `not` is read where it holds a pattern alone beside the type string alone, and refused otherwise.
  const notRefused: [unknown, string][] = [
    [{ type: ["string", "null"], not: { type: "null" } }, 'has {"type":"null"} under not, where the generator reads a pattern alone'],
    [{ type: "string", not: { type: "string" } }, 'has {"type":"string"} under not, where the generator reads a pattern alone'],
    [{ type: "string", not: { enum: ["x"] } }, 'has {"enum":["x"]} under not, where the generator reads a pattern alone'],
    [{ type: "string", not: { pattern: "^x$", maxLength: 3 } }, 'has {"pattern":"^x$","maxLength":3} under not, where the generator reads a pattern alone'],
    [{ type: "string", not: { pattern: 1 } }, 'has {"pattern":1} under not, where the generator reads a pattern alone'],
    [{ type: "string", not: true }, "has true under not, where the generator reads a pattern alone"],
    [{ type: ["string", "null"], not: { pattern: "^x$" } }, "has the keyword not beside type string, null, where the generator reads it beside the type string alone"],
    [{ type: ["string"], not: { pattern: "^x$" } }, "has the keyword not beside type string, where the generator reads it beside the type string alone"],
    [{ type: "integer", not: { pattern: "^x$" } }, "has the keyword not beside type integer"],
  ];
  for (const [schema, found] of notRefused) assert.throws(() => typeOf(schema, "Run"), refusedSchema("Run", found), found);
  // A required name is one of the own properties, never a name that every object reaches through its prototype.
  for (const name of ["toString", "constructor", "hasOwnProperty", "__proto__"]) {
    const schema = JSON.parse(`{"type":"object","properties":{"id":{"type":"string"}},"required":["id",${JSON.stringify(name)}]}`);
    assert.throws(() => typeOf(schema, "Run"), refusedSchema("Run", `requires ${JSON.stringify(name)}, which is none of its properties`), name);
  }
  assert.throws(() => typeOf({ type: "object", properties: { v: true } }, "Run"), refusedSchema("Run.v", "is true, where the generator reads an object of keywords"));
  assert.throws(() => typeOf({ type: "array", items: false }, "Run"), refusedSchema("Run.items", "is false, where the generator reads an object of keywords"));
  assert.throws(
    () => typeOf({ oneOf: [{ type: "string" }, { const: "other" }] }, "Run"),
    refusedSchema("Run.oneOf[0]", 'is no const and no enum, in an open list, one of whose values is "other"'),
  );
  assert.throws(() => typeOf({ type: "object", additionalProperties: { type: "date" } }, "Run"), refusedSchema("Run.additionalProperties", 'has the type "date", which is no type of JSON Schema that the generator reads'));
});

test("a reference to a name that the document holds no schema of is refused, also where TypeScript knows a type of that name", () => {
  const dangling = (name: string) => `refers to "#/components/schemas/${name}", which is no schema of the document under #/components/schemas/`;
  for (const name of ["Date", "Frames", "Operations", "ReadableStream", "DocumentVersion", "Open", "Nope", "constructor"]) {
    assert.throws(
      () => generated(documentOf({}, { Run: { type: "object", properties: { at: { $ref: `#/components/schemas/${name}` } }, required: ["at"] } })),
      refusedSchema("Run.at", dangling(name)),
      name,
    );
  }
  assert.throws(() => generated(documentOf({}, { Run: { $ref: "#/components/schemas/Date" } })), refusedSchema("Run", dangling("Date")));
  assert.throws(() => typeOf({ type: "array", items: { $ref: "#/components/schemas/Date" } }, "Run"), refusedSchema("Run.items", dangling("Date")));
  assert.throws(() => typeOf({ $ref: "#/components/headers/Run" }, "Run"), refusedSchema("Run", 'refers to "#/components/headers/Run", which is no schema of the document under #/components/schemas/'));
  const query = { in: "query", required: false, style: "form", explode: false };
  assert.throws(() => generated(routeOf({ parameters: [{ name: "q", ...query, schema: { $ref: "#/components/schemas/Date" } }] })), refusedSchema("x.get query q", dangling("Date")));
  assert.throws(
    () => generated(routeOf({ responses: { "200": { content: { "application/json": { schema: { $ref: "#/components/schemas/Date" } } } } } })),
    refusedSchema("x.get answer", dangling("Date")),
  );
  assert.equal(
    generated(documentOf({}, { Run: { type: "object", properties: { at: { $ref: "#/components/schemas/Stamp" } }, required: ["at"] }, Stamp: { type: "string" } })).split("\n").filter((line) => line.startsWith("export type R")).join("\n"),
    "export type Run = { at: Stamp; };",
  );
});

test("a schema of the document is refused where its name is no name of a type or one that the file takes", () => {
  assert.throws(() => generated(documentOf({}, { "Run-View": { type: "string" } })), refusedSchema("Run-View", 'is named "Run-View", which TypeScript cannot spell as the name of a type'));
  for (const name of ["Open", "DocumentVersion", "Operations", "Frames", "ReadableStream", "Uint8Array"]) {
    assert.throws(() => generated(documentOf({}, { [name]: { type: "string" } })), {
      name: "Refusal",
      message: `the schema ${name} takes a name that the generated file gives or uses itself: rename the type in the document`,
    });
  }
  assert.throws(() => generated(documentOf({}, { Run: { type: "object", properties: { id: { type: "date" } } } })), refusedSchema("Run.id", 'has the type "date", which is no type of JSON Schema that the generator reads'));
});

test("a route of a form that the generator does not know is refused, with a sentence that names it", () => {
  const json = (schema: unknown = { type: "string" }) => ({ content: { "application/json": { schema } } });
  const query = { in: "query", required: false, style: "form", explode: false, schema: { type: "string" } };
  const refused: [Document, string, string][] = [
    [routeOf({ parameters: [{ $ref: "#/components/parameters/Project" }] }), "the route x.get", 'has the shared parameter "#/components/parameters/Project", where the generator leaves out #/components/parameters/Hive-Nonce alone and reads no other'],
    [routeOf({ parameters: [{ $ref: "#/components/parameters/Hive-Nonce", description: "Another." }] }), "the route x.get", 'has the shared parameter "#/components/parameters/Hive-Nonce", where the generator leaves out #/components/parameters/Hive-Nonce alone and reads no other'],
    [routeOf({ parameters: [{ name: "q", in: "query", required: true, content: { "application/json": { schema: { type: "integer" } } } }] }), "the route x.get", 'has the parameter "q" without a schema'],
    [routeOf({ parameters: [{ name: "c", in: "cookie", required: true, schema: { type: "string" } }] }), "the route x.get", 'has the parameter "c" in a cookie, which a page does not send'],
    [routeOf({ parameters: [{ name: "b", in: "body", schema: { type: "string" } }] }), "the route x.get", 'has the parameter "b" in "body", where the generator reads one of the path, the query or a header'],
    [routeOf({ parameters: [{ in: "query", schema: { type: "string" } }] }), "the route x.get", 'has the parameter {"in":"query","schema":{"type":"string"}}, which has no name'],
    [routeOf({ parameters: [{ name: "q", ...query, allowEmptyValue: true }] }), "the route x.get", 'has the keyword allowEmptyValue in the parameter "q"'],
    [routeOf({ parameters: [{ name: "h", in: "header", required: false, style: "simple", schema: { type: "string" } }] }), "the route x.get", 'has the keyword style in the parameter "h"'],
    [routeOf({ parameters: [{ name: "q", ...query, style: "deepObject" }] }), "the route x.get", 'has the parameter of the query "q" with the style "deepObject" and explode false, where the generator reads the style "form" and explode false'],
    [routeOf({ parameters: [{ name: "q", in: "query", schema: { type: "string" } }] }), "the route x.get", 'has the parameter of the query "q" with the style undefined and explode undefined, where the generator reads the style "form" and explode false'],
    [routeOf({ parameters: [{ name: "run", in: "path", required: false, schema: { type: "string" } }] }, "/v1/x/{run}"), "the route x.get", 'has the value of the path "run", which is not required'],
    [routeOf({ parameters: [{ name: "run", in: "path", required: true, schema: { type: "string" } }] }), "the route x.get", 'has the value of the path "run", which its path /v1/x does not name'],
    [routeOf({}, "/v1/x/{run}"), "the route x.get", 'has the path /v1/x/{run}, which names the value "run" that no parameter of the path gives'],
    [documentOf({ "/v1/x/{run}": { parameters: [], get: { operationId: "x.get", responses: { "200": json() } } } }), "the path /v1/x/{run}", "has the key parameters, which is no method"],
    [documentOf({ "/v1/x": { summary: "s", get: { operationId: "x.get", responses: { "200": json() } } } }), "the path /v1/x", "has the key summary, which is no method"],
    [documentOf({ "/v1/x": { GET: { operationId: "x.get", responses: { "200": json() } } } }), "the path /v1/x", "has the key GET, which is no method"],
    [documentOf({ "/v1/y": { get: { responses: { "200": json() } } } }), "the route GET /v1/y", "has no operationId, by which its entry is named"],
    [documentOf({ "/v1/x": { get: { operationId: "x.get", responses: { "200": json() } } }, "/v1/y": { post: { operationId: "x.get", responses: { "200": json() } } } }), "the route POST /v1/y", "has the operationId x.get, which the route GET /v1/x has too"],
    [routeOf({ callbacks: {} }), "the route GET /v1/x", "has the keyword callbacks"],
    [routeOf({ requestBody: { required: false, content: { "application/json": { schema: { type: "string" } } } } }), "the route x.get", "has a body that is not required, where its entry makes the body required"],
    [routeOf({ requestBody: { content: { "application/json": { schema: { type: "string" } } } } }), "the route x.get", "has a body that is not required, where its entry makes the body required"],
    [routeOf({ requestBody: { required: true, content: { "text/plain": { schema: { type: "string" } } } } }), "the route x.get", "has a body of text/plain, where the generator reads one of application/json"],
    [routeOf({ requestBody: { required: true, content: { "application/json": {} } } }), "the route x.get", "has a body of application/json without a schema"],
    [routeOf({ requestBody: { $ref: "#/components/requestBodies/Run" } }), "the route x.get", "has the keyword $ref in its body"],
    [routeOf({ responses: { "204": { description: "" } } }), "the route x.get", "answers 204 without a body, and the generator has no type of an answer without one"],
    [routeOf({ responses: { "2XX": json() } }), "the route x.get", "has the answer 2XX, where the generator reads a status of three digits"],
    [routeOf({ responses: { default: json() } }), "the route x.get", "has the answer default, where the generator reads a status of three digits"],
    [routeOf({ responses: { "200": { $ref: "#/components/responses/Run" } } }), "the route x.get", 'answers 200 by the reference "#/components/responses/Run"'],
    [routeOf({ responses: { "404": json() } }), "the route x.get", "has no answer of success, of a status from 200 to 299"],
    [routeOf({ responses: undefined }), "the route x.get", "has no answers"],
    [routeOf({ responses: { "200": json(), "201": json() } }), "the route x.get", "has more than one answer of success: 200, 201, where its entry names one answer"],
    [routeOf({ responses: { "200": { content: { "application/json; charset=utf-8": { schema: { type: "string" } } } } } }), "the route x.get", "answers 200 with application/json; charset=utf-8, where the generator reads application/json or text/event-stream"],
    [routeOf({ responses: { "200": { content: { "application/json": { schema: { type: "string" } }, "text/event-stream": {} } } } }), "the route x.get", "answers 200 with more than one type of content: application/json, text/event-stream"],
    [routeOf({ responses: { "200": { content: { "application/json": {} } } } }), "the route x.get", "answers 200 with application/json without a schema"],
    [routeOf({ responses: { "200": { links: {}, ...json() } } }), "the route x.get", "has the keyword links in its answer 200"],
    [routeOf({ responses: { "200": { content: { "text/event-stream": { schema: { type: "string" } } } } } }), "the route x.get", "answers 200 with a stream of events that names no frames under x-hive-frames"],
    [routeOf({ responses: { "200": { content: { "text/event-stream": { "x-hive-frames": [{ data: { type: "string" } }] } } } } }), "the route x.get", 'has the frame {"data":{"type":"string"}}, which has no name under event'],
  ];
  for (const [document, at, found] of refused) assert.throws(() => generated(document), refusedRoute(at, found), found);
  const stream = (id: string) => ({ get: { operationId: id, responses: { "200": { content: { "text/event-stream": { "x-hive-frames": [{ event: "tick", data: { type: "string" } }] } } } } } });
  assert.throws(() => generated(documentOf({ "/v1/a": stream("a.live"), "/v1/b": stream("b.live") })), refusedRoute("the route b.live", "has the frame tick, which the route a.live names too"));
  assert.throws(
    () => generated(routeOf({ parameters: [{ name: "q", ...query, schema: { type: "date" } }] })),
    refusedSchema("x.get query q", 'has the type "date", which is no type of JSON Schema that the generator reads'),
  );
});

test("a document that lacks a part that the generator reads, or holds one of another form, is refused with a sentence and never with a fault", () => {
  const routes = { "/v1/x": { get: { operationId: "x.get", responses: { "200": { content: { "application/json": { schema: { type: "string" } } } } } } } };
  const refused: [unknown, string][] = [
    [null, "is no object of keywords"],
    [[], "is no object of keywords"],
    ["openapi", "is no object of keywords"],
    [{ paths: {}, components: { schemas: {} } }, "has nothing under info.version, where the generator reads a string"],
    [{ info: {}, paths: {}, components: { schemas: {} } }, "has nothing under info.version, where the generator reads a string"],
    [{ info: "1.0.0", paths: {}, components: { schemas: {} } }, "has nothing under info.version, where the generator reads a string"],
    [{ info: { version: 2 }, paths: {}, components: { schemas: {} } }, "has 2 under info.version, where the generator reads a string"],
    [{ info: { version: null }, paths: {}, components: { schemas: {} } }, "has null under info.version, where the generator reads a string"],
    [{ info: { version: "1.0.0" }, components: { schemas: {} } }, "has nothing under paths, where the generator reads an object of paths"],
    [{ info: { version: "1.0.0" }, paths: [], components: { schemas: {} } }, "has [] under paths, where the generator reads an object of paths"],
    [{ info: { version: "1.0.0" }, paths: routes }, "has nothing under components.schemas, where the generator reads an object of schemas"],
    [{ info: { version: "1.0.0" }, paths: routes, components: {} }, "has nothing under components.schemas, where the generator reads an object of schemas"],
    [{ info: { version: "1.0.0" }, paths: routes, components: { schemas: [] } }, "has [] under components.schemas, where the generator reads an object of schemas"],
  ];
  for (const [document, found] of refused) assert.throws(() => generated(document), refusedRoute("the document", found), found);
  assert.throws(() => generated(routeOf({ parameters: { a: 1 } })), refusedRoute("the route x.get", 'has {"a":1} under parameters, where the generator reads a list of parameters'));
  assert.throws(() => generated(routeOf({ parameters: "q" })), refusedRoute("the route x.get", 'has "q" under parameters, where the generator reads a list of parameters'));
  assert.throws(() => generated(documentOf({}, { Run: null })), refusedSchema("Run", "is null, where the generator reads an object of keywords"));
});

test("a parameter is a word, a number or a truth value, or in the query a list of those, of a name of its own, and is refused otherwise", () => {
  const query = { in: "query", required: false, style: "form", explode: false };
  const header = { in: "header", required: false };
  const word = { type: "string" };
  const withSchemas = (document: Document, schemas: Record<string, unknown>) => ({ ...document, components: { schemas } }) as Document;
  const reads = "where the generator reads a word, a number or a truth value";
  const readsQuery = `${reads}, or a list of those`;
  const refused: [Document, string][] = [
    [routeOf({ parameters: [{ name: "o", ...query, schema: { type: "object", properties: { a: word } } }] }), `has the parameter "o" of the query, which may be an object, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { type: "object" } }] }), `has the parameter "o" of the query, which may be an object, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { type: "array", items: { type: "array", items: word } } }] }), `has the parameter "o" of the query, which may be a list that may hold a list, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { type: "array", items: { type: "object" } } }] }), `has the parameter "o" of the query, which may be a list that may hold an object, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { type: ["string", "null"] } }] }), `has the parameter "o" of the query, which may be null, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { anyOf: [word, { type: "object" }] } }] }), `has the parameter "o" of the query, which may be an object, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { enum: ["a", null] } }] }), `has the parameter "o" of the query, which may be null, ${readsQuery}`],
    [routeOf({ parameters: [{ name: "o", ...query, schema: { oneOf: [word, { const: null }] } }] }), `has the parameter "o" of the query, which may be null, ${readsQuery}`],
    [
      withSchemas(routeOf({ parameters: [{ name: "o", ...query, schema: { $ref: "#/components/schemas/Pair" } }] }), { Pair: { type: "object", properties: { a: word } } }),
      `has the parameter "o" of the query, which may be an object, ${readsQuery}`,
    ],
    [
      withSchemas(routeOf({ parameters: [{ name: "o", ...query, schema: { type: "array", items: { $ref: "#/components/schemas/Names" } } }] }), { Names: { type: "array", items: word } }),
      `has the parameter "o" of the query, which may be a list that may hold a list, ${readsQuery}`,
    ],
    [
      withSchemas(routeOf({ parameters: [{ name: "o", ...query, schema: { $ref: "#/components/schemas/Tree" } }] }), { Tree: { type: "array", items: { $ref: "#/components/schemas/Tree" } } }),
      `has the parameter "o" of the query, which may be a list that may hold a schema that reaches itself, ${readsQuery}`,
    ],
    [routeOf({ parameters: [{ name: "H", ...header, schema: { type: "array", items: word } }] }), `has the parameter "H" of a header, which may be a list, ${reads}`],
    [routeOf({ parameters: [{ name: "H", ...header, schema: { type: "object" } }] }), `has the parameter "H" of a header, which may be an object, ${reads}`],
    [routeOf({ parameters: [{ name: "r", in: "path", required: true, schema: { type: "object" } }] }, "/v1/x/{r}"), `has the parameter "r" of the path, which may be an object, ${reads}`],
    [routeOf({ parameters: [{ name: "r", in: "path", required: true, schema: { type: "array", items: word } }] }, "/v1/x/{r}"), `has the parameter "r" of the path, which may be a list, ${reads}`],
    [routeOf({ parameters: [{ name: "o", ...query, required: "yes", schema: word }] }), 'has the parameter "o" with "yes" under required, where the generator reads true or false'],
    [routeOf({ parameters: [{ name: "H", ...header, required: null, schema: word }] }), 'has the parameter "H" with null under required, where the generator reads true or false'],
    [routeOf({ parameters: [{ name: "r", in: "path", required: 1, schema: word }] }, "/v1/x/{r}"), 'has the parameter "r" with 1 under required, where the generator reads true or false'],
    [routeOf({ parameters: [{ name: "Want", ...header, schema: word }, { name: "want", ...header, schema: { type: "integer" } }] }), 'has the headers "Want" and "want", which are one header, as the name of a header is read without regard to case'],
    [routeOf({ parameters: [{ name: "Want", ...header, schema: word }, { name: "Want", ...header, schema: word }] }), 'has the headers "Want" and "Want", which are one header, as the name of a header is read without regard to case'],
    [routeOf({ parameters: [{ name: "o", ...query, schema: word }, { name: "o", ...query, schema: { type: "integer" } }] }), 'has the parameter "o" of the query twice'],
  ];
  for (const [document, found] of refused) assert.throws(() => generated(document), refusedRoute("the route x.get", found), found);
  const entry = (document: Document) => generated(document).split("\n").find((line) => line.startsWith('  "x.get": {')) ?? "";
  assert.equal(
    entry(
      withSchemas(
        routeOf({
          parameters: [
            { name: "o", ...query, schema: { type: "array", items: { $ref: "#/components/schemas/State" } } },
            { name: "p", ...query, schema: { anyOf: [{ type: "integer" }, { const: true }] } },
            { name: "want", in: "query", required: true, style: "form", explode: false, schema: word },
            { name: "Want", ...header, schema: { $ref: "#/components/schemas/State" } },
          ],
        }),
        { State: { enum: ["a", "b"], type: "string" } },
      ),
    ),
    '  "x.get": { method: "GET"; path: "/v1/x"; values: {  }; query: { o?: (State)[]; p?: (number) | (true); want: string; }; headers: { Want?: State; }; body: never; answer: string; stream: false; };',
  );
});

test("the generator run on a document that it refuses prints the sentence, ends with 1 and leaves the generated file as it was", () => {
  // A copy of the generator in a folder of its own, beside a document of the test's own, so that
  // the run reads and writes nothing of the checkout.
  const root = mkdtempSync(join(tmpdir(), "hive-ui-generate-"));
  try {
    const generate = join(root, "ui", "src", "api", "generate");
    mkdirSync(generate, { recursive: true });
    for (const file of readdirSync(join(dirname(GENERATED), "generate"))) copyFileSync(join(dirname(GENERATED), "generate", file), join(generate, file));
    writeFileSync(join(root, "ui", "package.json"), '{ "type": "module" }\n');
    mkdirSync(join(root, "crates", "hive-api"), { recursive: true });
    writeFileSync(join(root, "crates", "hive-api", "openapi.json"), JSON.stringify({ info: { version: "1.0.0" }, paths: {}, components: { schemas: { Run: { type: "date" } } } }));
    const made = join(root, "ui", "src", "api", "generated.ts");
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT;
    const run = (...args: string[]) => spawnSync(process.execPath, [join(generate, "main.ts"), ...args], { cwd: join(root, "ui"), encoding: "utf8", env });
    const sentence = 'the types of the API are not made: the schema Run has the type "date", which is no type of JSON Schema that the generator reads: teach src/api/generate/schema.ts this form, or keep it out of the document\n';
    writeFileSync(made, "// as it was\n");
    for (const args of [[], ["--check"]]) {
      const ran = run(...args);
      assert.deepEqual({ status: ran.status, stdout: ran.stdout, stderr: ran.stderr }, { status: 1, stdout: "", stderr: sentence }, args.join(" "));
      assert.equal(readFileSync(made, "utf8"), "// as it was\n");
    }
    rmSync(made);
    const ran = run();
    assert.deepEqual({ status: ran.status, stdout: ran.stdout, stderr: ran.stderr }, { status: 1, stdout: "", stderr: sentence });
    assert.equal(existsSync(made), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("the document as the checkout holds it gives an entry for every route and a type for every schema", () => {
  const document = JSON.parse(readFileSync(DOCUMENT, "utf8")) as Document;
  const text = generated(document);
  let routes = 0;
  for (const [path, methods] of Object.entries(document.paths)) {
    for (const [method, operation] of Object.entries(methods)) {
      routes += 1;
      assert.ok(text.includes(`\n  "${operation.operationId}": { method: "${method.toUpperCase()}"; path: "${path}"; `), operation.operationId);
    }
  }
  assert.ok(routes > 0);
  for (const name of Object.keys(document.components.schemas)) assert.ok(text.includes(`\nexport type ${name} = `), name);
  const entry = (id: string) => text.split("\n").find((line) => line.startsWith(`  "${id}": {`)) ?? "";
  assert.ok(entry("codes.make").endsWith("; answer: CodeView; stream: false; };"));
  assert.equal(entry("runs.tree"), '  "runs.tree": { method: "GET"; path: "/v1/runs/{run}/tree"; values: { run: string; }; query: {  }; headers: {  }; body: never; answer: RunTreeOne; stream: false; };');
  assert.ok(entry("events.live").endsWith('; headers: { "Last-Event-ID"?: Cursor; }; body: never; answer: ReadableStream<Uint8Array>; stream: true; };'));
  assert.ok(text.includes('\nexport type SessionState = Open<("starting") | ("running") | ("idle") | ("waiting") | ("compacting") | ("ended") | ("lost") | ("other")>;\n'));
  assert.ok(!text.includes("Hive-Nonce"));
});
