// The text of `src/api/generated.ts` from the document of the API: a type for every schema of its
// components, and one entry of `Operations` for every route, by its id.
//
// An entry names the method and the path of its route as types of one value, its path values, its
// query and its headers by the parameters of the document, its body, and its answer of success,
// the one of a status from 200 to 299. The stream answers frames, whose data `Frames` names by the
// name of each frame (`x-hive-frames`). The header `Hive-Nonce` asks for a proof that only a client
// that read `api.json` can check, so a page never sends it, and it is no parameter of an entry.
//
// The document is an object that holds a string under `info.version`, an object of paths under
// `paths` and an object of schemas under `components.schemas`. A route is read by these rules,
// and the generator refuses any other form of one, or of the document, with a `Refusal` that
// names the route, or the document, and what it found:
//
// - a path holds methods alone, and every route has an `operationId`, which no other route has;
// - a route carries only the keywords of `ROUTE`;
// - the parameters of a route are a list, and a parameter is one of the path, of the query or of
//   a header, with a schema, and its `required` is true or false where it has one; of the shared
//   parameters the generator leaves out the nonce alone, by its reference;
// - a parameter is a word, a number or a truth value, and one of the query may be a list of those;
//   no two parameters of one place share a name, and no two headers have names that differ in
//   case alone, as the name of a header is read without regard to case;
// - a value of the path is required, and the path names each value in braces;
// - a parameter of the query has the style `form` and `explode` false: a list is one value, its
//   items joined with commas;
// - a body is required and of `application/json`, and a route without one has the body `never`;
// - a route has one answer of success, which is not a reference and has a body, of
//   `application/json` or of `text/event-stream` with its frames, each of a name of its own.

import { about, isObject, key, Refusal, SCHEMAS, type Schema, typeName, typeOf } from "./schema.ts";

/** A parameter of a route, as far as the generator reads one. */
interface Parameter {
  $ref?: string;
  name?: string;
  in?: string;
  required?: boolean;
  schema?: Schema;
  style?: string;
  explode?: boolean;
}

/** The content of an answer, by its type, as far as the generator reads it. */
type Content = Record<string, { schema?: Schema; "x-hive-frames"?: Frame[] }>;

/** A route of the document, as far as the generator reads one. */
export interface Operation {
  operationId?: string;
  parameters?: Parameter[];
  requestBody?: { required?: boolean; content?: Record<string, { schema?: Schema }> };
  responses?: Record<string, { content?: Content }>;
}

/** A frame of the stream, as `x-hive-frames` names it. */
interface Frame {
  event: string;
  data: Schema;
}

/** A parameter that an entry names, with the type text of its schema. */
interface Field {
  name: string;
  in: string;
  required: boolean;
  type: string;
}

/** The schemas of the document, by name, and their names. */
interface Known {
  schemas: Record<string, unknown>;
  names: ReadonlySet<string>;
}

/** The document, as far as the generator reads it. */
export interface Document {
  info: { version: string };
  paths: Record<string, Record<string, Operation>>;
  components: { schemas: Record<string, Schema> };
}

/** The methods of a path. */
const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

/** The keywords that a route carries. */
const ROUTE = ["operationId", "summary", "description", "tags", "parameters", "requestBody", "responses", "security", "deprecated", "x-hive-credential"];

/** The keywords that a parameter of the path or of a header carries, and one of the query. */
const PARAMETER = ["name", "in", "required", "schema", "description", "example", "deprecated"];
const QUERY = [...PARAMETER, "style", "explode"];

/** The keywords of a body, of an answer, of the content of each and of a frame. */
const BODY = ["required", "content", "description"];
const ANSWER = ["description", "headers", "content", "x-hive-stream"];
const JSON_CONTENT = ["schema"];
const STREAM_CONTENT = ["schema", "x-hive-frames"];
const FRAME = ["event", "id", "description", "data"];

/** The one shared parameter that an entry leaves out. */
const NONCE = "#/components/parameters/Hive-Nonce";

/** The names that the generated file gives or uses itself, which no schema takes. */
const TAKEN = ["Open", "DocumentVersion", "Operations", "Frames", "ReadableStream", "Uint8Array"];

/** Stops the generator at a route or a path, with what it found there. */
function refuse(at: string, found: string): never {
  throw new Refusal(`${at} ${found}: teach src/api/generate/document.ts this form, or keep it out of the document`);
}

/** Refuses a keyword of a part of a route that the generator does not read there. */
function only(part: unknown, words: string[], what: string, at: string): Record<string, unknown> {
  if (!isObject(part)) refuse(at, `has ${JSON.stringify(part)} as ${what}, where the generator reads an object`);
  for (const word of Object.keys(part)) {
    if (!words.includes(word)) refuse(at, `has the keyword ${word} in ${what}`);
  }
  return part;
}

/** A value of the document as a sentence names it, or `nothing` where there is none. */
function shown(value: unknown): string {
  return value === undefined ? "nothing" : JSON.stringify(value);
}

/** The document, once it holds each part that the generator reads, of the form that it reads. */
function parts(document: unknown): Document {
  const at = "the document";
  if (!isObject(document)) refuse(at, "is no object of keywords");
  const version = isObject(document.info) ? document.info.version : undefined;
  if (typeof version !== "string") refuse(at, `has ${shown(version)} under info.version, where the generator reads a string`);
  if (!isObject(document.paths)) refuse(at, `has ${shown(document.paths)} under paths, where the generator reads an object of paths`);
  const schemas = isObject(document.components) ? document.components.schemas : undefined;
  if (!isObject(schemas)) refuse(at, `has ${shown(schemas)} under components.schemas, where the generator reads an object of schemas`);
  return document as unknown as Document;
}

/** The text of `generated.ts`, from the document as JSON reads it. */
export function generated(json: unknown): string {
  const document = parts(json);
  const out: string[] = [
    "// Made by src/api/generate from crates/hive-api/openapi.json. Never edited by hand: `just ui`",
    "// makes it again, and git ignores it.",
    "",
    "/** A value of an open list: one that this build knows, or one of a later revision. */",
    "export type Open<Known extends string> = Known | (string & {});",
    "",
    `/** The version of the document that this file was made from. */`,
    `export type DocumentVersion = ${JSON.stringify(document.info.version)};`,
    "",
  ];
  const names: ReadonlySet<string> = new Set(Object.keys(document.components.schemas));
  const known: Known = { schemas: document.components.schemas, names };
  for (const name of Object.keys(document.components.schemas).sort()) {
    const schema = document.components.schemas[name]!;
    if (TAKEN.includes(name)) {
      throw new Refusal(`the schema ${name} takes a name that the generated file gives or uses itself: rename the type in the document`);
    }
    const named = typeName(name, name);
    const type = typeOf(schema, name, names);
    out.push(`${about(schema.description)}export type ${named} = ${type};`, "");
  }
  const routes = read(document);
  out.push(operations(routes, known), frames(routes, names));
  return out.join("\n");
}

/** A route of the document, with its id, its method and its path. */
interface Route {
  id: string;
  method: string;
  path: string;
  operation: Operation;
}

/** Every route of the document, in its order, each with its id. */
function read(document: Document): Route[] {
  const routes: Route[] = [];
  for (const [path, methods] of Object.entries(document.paths)) {
    if (!isObject(methods)) refuse(`the path ${path}`, "is no object of methods");
    for (const [method, operation] of Object.entries(methods)) {
      if (!METHODS.includes(method)) refuse(`the path ${path}`, `has the key ${method}, which is no method`);
      const at = `the route ${method.toUpperCase()} ${path}`;
      if (!isObject(operation)) refuse(at, "is no object of keywords");
      for (const word of Object.keys(operation)) {
        if (!ROUTE.includes(word)) refuse(at, `has the keyword ${word}`);
      }
      const id = operation.operationId;
      if (typeof id !== "string" || id === "") refuse(at, "has no operationId, by which its entry is named");
      const twin = routes.find((route) => route.id === id);
      if (twin !== undefined) refuse(at, `has the operationId ${id}, which the route ${twin.method.toUpperCase()} ${twin.path} has too`);
      routes.push({ id, method, path, operation });
    }
  }
  return routes;
}

/** The entries of `Operations`, by the id of each route, in the order of the ids. */
function operations(routes: Route[], known: Known): string {
  const entries: [string, string][] = routes.map((route) => [route.id, entry(route.method.toUpperCase(), route.path, route.operation, known)]);
  entries.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  const lines = entries.map(([id, text]) => `  ${JSON.stringify(id)}: ${text};`);
  return ["/** Every route of the document, by its id. */", "export interface Operations {", ...lines, "}", ""].join("\n");
}

/** What a value of a schema that `typeOf` has read may be, as a parameter sends it: `a word`, which
 * is a string, a number or a truth value, `null`, `an object`, `a list`, a list that may hold
 * another of these, or a schema that reaches itself. A reference is followed to its schema. */
function kinds(schema: unknown, known: Known, seen: ReadonlySet<string> = new Set()): string[] {
  if (!isObject(schema)) return [];
  if (typeof schema.$ref === "string") {
    const name = schema.$ref.slice(SCHEMAS.length);
    if (seen.has(name)) return ["a schema that reaches itself"];
    return kinds(known.schemas[name], known, new Set([...seen, name]));
  }
  if (Object.hasOwn(schema, "const")) return [schema.const === null ? "null" : "a word"];
  if (Array.isArray(schema.enum)) return schema.enum.map((value) => (value === null ? "null" : "a word"));
  for (const word of ["oneOf", "anyOf", "allOf"]) {
    const parts = schema[word];
    if (Array.isArray(parts)) return parts.flatMap((part) => kinds(part, known, seen));
  }
  return (Array.isArray(schema.type) ? schema.type : [schema.type]).map((type) => {
    if (type === "null") return "null";
    if (type === "object") return "an object";
    if (type !== "array") return "a word";
    const held = kinds(schema.items, known, seen).find((kind) => kind !== "a word");
    return held === undefined ? "a list" : `a list that may hold ${held}`;
  });
}

/** The places of a parameter, as a sentence names them. */
const PLACES: Record<string, string> = { path: "the path", query: "the query", header: "a header" };

/** The parameters of a route that an entry names, every one but the nonce, each with its type. */
function parametersOf(path: string, operation: Operation, known: Known): Field[] {
  const at = `the route ${operation.operationId}`;
  if (operation.parameters !== undefined && !Array.isArray(operation.parameters)) {
    refuse(at, `has ${JSON.stringify(operation.parameters)} under parameters, where the generator reads a list of parameters`);
  }
  const parameters: Field[] = [];
  const by = new Map<string, string>();
  for (const parameter of operation.parameters ?? []) {
    if (isObject(parameter) && Object.hasOwn(parameter, "$ref")) {
      if (parameter.$ref === NONCE && Object.keys(parameter).length === 1) continue;
      refuse(at, `has the shared parameter ${JSON.stringify(parameter.$ref)}, where the generator leaves out ${NONCE} alone and reads no other`);
    }
    if (!isObject(parameter) || typeof parameter.name !== "string") refuse(at, `has the parameter ${JSON.stringify(parameter)}, which has no name`);
    const name = JSON.stringify(parameter.name);
    if (parameter.schema === undefined) refuse(at, `has the parameter ${name} without a schema`);
    if (parameter.in === "cookie") refuse(at, `has the parameter ${name} in a cookie, which a page does not send`);
    if (parameter.in !== "path" && parameter.in !== "query" && parameter.in !== "header") {
      refuse(at, `has the parameter ${name} in ${JSON.stringify(parameter.in)}, where the generator reads one of the path, the query or a header`);
    }
    only(parameter, parameter.in === "query" ? QUERY : PARAMETER, `the parameter ${name}`, at);
    if (Object.hasOwn(parameter, "required") && typeof parameter.required !== "boolean") {
      refuse(at, `has the parameter ${name} with ${JSON.stringify(parameter.required)} under required, where the generator reads true or false`);
    }
    if (parameter.in === "path" && parameter.required !== true) refuse(at, `has the value of the path ${name}, which is not required`);
    if (parameter.in === "path" && !path.includes(`{${parameter.name}}`)) refuse(at, `has the value of the path ${name}, which its path ${path} does not name`);
    if (parameter.in === "query" && (parameter.style !== "form" || parameter.explode !== false)) {
      refuse(at, `has the parameter of the query ${name} with the style ${JSON.stringify(parameter.style)} and explode ${JSON.stringify(parameter.explode)}, where the generator reads the style "form" and explode false`);
    }
    const one = `${parameter.in} ${parameter.in === "header" ? parameter.name.toLowerCase() : parameter.name}`;
    const twin = by.get(one);
    if (twin !== undefined) {
      refuse(at, parameter.in === "header" ? `has the headers ${twin} and ${name}, which are one header, as the name of a header is read without regard to case` : `has the parameter ${name} of ${PLACES[parameter.in]} twice`);
    }
    by.set(one, name);
    const type = typeOf(parameter.schema, `${operation.operationId} ${parameter.in} ${parameter.name}`, known.names);
    const found = kinds(parameter.schema, known).find((kind) => kind !== "a word" && (parameter.in !== "query" || kind !== "a list"));
    if (found !== undefined) {
      refuse(at, `has the parameter ${name} of ${PLACES[parameter.in]}, which may be ${found}, where the generator reads a word, a number or a truth value${parameter.in === "query" ? ", or a list of those" : ""}`);
    }
    parameters.push({ name: parameter.name, in: parameter.in, required: parameter.required === true, type });
  }
  for (const [, name] of path.matchAll(/\{([^}]*)\}/g)) {
    if (!parameters.some((parameter) => parameter.in === "path" && parameter.name === name)) {
      refuse(at, `has the path ${path}, which names the value ${JSON.stringify(name)} that no parameter of the path gives`);
    }
  }
  return parameters;
}

/** The schema of the body of a route, or nothing for a route without one. */
function bodyOf(operation: Operation): Schema | undefined {
  const at = `the route ${operation.operationId}`;
  if (operation.requestBody === undefined) return undefined;
  const body = only(operation.requestBody, BODY, "its body", at);
  if (body.required !== true) refuse(at, "has a body that is not required, where its entry makes the body required");
  const types = isObject(body.content) ? Object.keys(body.content) : [];
  if (types.length !== 1 || types[0] !== "application/json") {
    refuse(at, `has a body of ${types.length === 0 ? "no content" : types.join(", ")}, where the generator reads one of application/json`);
  }
  const content = only((body.content as Record<string, unknown>)["application/json"], JSON_CONTENT, "the content of its body", at);
  if (content.schema === undefined) refuse(at, "has a body of application/json without a schema");
  return content.schema as Schema;
}

/** One entry of `Operations`. */
function entry(method: string, path: string, operation: Operation, known: Known): string {
  const id = operation.operationId!;
  const names = known.names;
  const parameters = parametersOf(path, operation, known);
  const part = (place: string) => {
    const fields = parameters
      .filter((parameter) => parameter.in === place)
      .map((p) => `${key(p.name)}${p.required === true ? "" : "?"}: ${p.type};`);
    return `{ ${fields.join(" ")} }`;
  };
  const body = bodyOf(operation);
  const ok = success(operation);
  const json = ok["application/json"]?.schema;
  const stream = ok["text/event-stream"] !== undefined;
  return [
    `{ method: ${JSON.stringify(method)};`,
    `path: ${JSON.stringify(path)};`,
    `values: ${part("path")};`,
    `query: ${part("query")};`,
    `headers: ${part("header")};`,
    `body: ${body === undefined ? "never" : typeOf(body, `${id} body`, names)};`,
    `answer: ${stream ? "ReadableStream<Uint8Array>" : typeOf(json, `${id} answer`, names)};`,
    `stream: ${stream}; }`,
  ].join(" ");
}

/** The content of the answer of success of a route: its one answer of a status from 200 to 299,
 * as `201` for a route that makes something, which has a body of JSON or a stream of events. */
function success(operation: Operation): Content {
  const at = `the route ${operation.operationId}`;
  const responses = operation.responses;
  if (!isObject(responses)) refuse(at, "has no answers");
  for (const status of Object.keys(responses)) {
    if (!/^\d\d\d$/.test(status)) refuse(at, `has the answer ${status}, where the generator reads a status of three digits`);
  }
  const statuses = Object.keys(responses).filter((status) => /^2\d\d$/.test(status));
  if (statuses.length === 0) refuse(at, "has no answer of success, of a status from 200 to 299");
  if (statuses.length > 1) refuse(at, `has more than one answer of success: ${statuses.join(", ")}, where its entry names one answer`);
  const status = statuses[0]!;
  const answer: unknown = responses[status];
  if (isObject(answer) && Object.hasOwn(answer, "$ref")) refuse(at, `answers ${status} by the reference ${JSON.stringify(answer.$ref)}`);
  const content = only(answer, ANSWER, `its answer ${status}`, at).content;
  const types = isObject(content) ? Object.keys(content) : [];
  if (types.length === 0) refuse(at, `answers ${status} without a body, and the generator has no type of an answer without one`);
  if (types.length > 1) refuse(at, `answers ${status} with more than one type of content: ${types.join(", ")}`);
  const type = types[0]!;
  const of = (content as Record<string, unknown>)[type];
  if (type === "application/json") {
    if (only(of, JSON_CONTENT, `its answer ${status}`, at).schema === undefined) refuse(at, `answers ${status} with application/json without a schema`);
  } else if (type === "text/event-stream") {
    const frames = only(of, STREAM_CONTENT, `its answer ${status}`, at)["x-hive-frames"];
    if (!Array.isArray(frames) || frames.length === 0) refuse(at, `answers ${status} with a stream of events that names no frames under x-hive-frames`);
    for (const frame of frames) {
      if (typeof only(frame, FRAME, "a frame", at).event !== "string") refuse(at, `has the frame ${JSON.stringify(frame)}, which has no name under event`);
    }
  } else {
    refuse(at, `answers ${status} with ${type}, where the generator reads application/json or text/event-stream`);
  }
  return content as Content;
}

/** `Frames`: the data of each frame of the stream, by its name. */
function frames(routes: Route[], names: ReadonlySet<string>): string {
  const named: string[] = [];
  const by = new Map<string, string>();
  for (const { id, operation } of routes) {
    for (const frame of success(operation)["text/event-stream"]?.["x-hive-frames"] ?? []) {
      const twin = by.get(frame.event);
      if (twin !== undefined) refuse(`the route ${id}`, `has the frame ${frame.event}, which the route ${twin} names too`);
      by.set(frame.event, id);
      named.push(`  ${key(frame.event)}: ${typeOf(frame.data, `${id} frame ${frame.event}`, names)};`);
    }
  }
  return ["/** The data of each frame of the stream, by the name of the frame. */", "export interface Frames {", ...named, "}", ""].join("\n");
}
