// The types of TypeScript that the schemas of the document of the API give. One schema gives one
// type, by these rules, and a rule that the document does not use is no rule here:
//
// - `$ref` names the type of the schema that it reaches, which is one of `#/components/schemas/`
//   that the document holds;
// - `const` is its value, and `enum` the union of its values, each a string, a number, a boolean
//   or null, and of its `type` where the schema names one;
// - `oneOf` and `anyOf` are the union of their alternatives, and `allOf` their intersection;
// - an open list is `Open<...>`, the union of its values, so that a value of a later revision is a
//   string that no code takes for one of the values that it knows. A list is open where one of
//   its values is `"other"`: an `enum`, or a `oneOf` or an `anyOf` one of whose alternatives is
//   the constant `"other"` or an `enum` that holds it. Every alternative of an open list is a
//   `const` or an `enum`, and every value of it a string;
// - `type` as a list is the union of the schema under each of its types;
// - `integer` and `number` are `number`;
// - an object with properties is those properties, those not under `required` optional, and
//   `additionalProperties` is nothing or `false` beside them;
// - an object with no properties and a schema of `additionalProperties` is a record of that
//   schema, and one with neither is a record of `unknown`;
// - an array is an array of its `items`, which it names;
// - `pattern`, `format`, the bounds and every word that describes say nothing of the type, and
//   nor does `not` where it holds a pattern alone beside the type string alone, the one form of
//   `not` that the generator reads: beside any other type it would take values out of the type.
//
// Each form carries only the keywords that `WORDS` holds for it and the words that describe, and
// a schema carries one of `$ref`, `const`, `enum`, `oneOf`, `anyOf`, `allOf` and `type`, or
// `type` beside `const` or `enum`. The generator refuses any other form, and never guesses at
// one: it stops with a `Refusal` that names the schema and what it found, so that whoever grows
// the document teaches it the form first. A name is looked up among the own names of an object
// and never through its prototype, so that `required: ["toString"]` names no property.
//
// What is generated is types alone. No value of the document reaches the build of the page.

/** A schema of the document, as far as the generator reads one. */
export interface Schema {
  $ref?: string;
  type?: string | string[];
  const?: unknown;
  enum?: unknown[];
  oneOf?: Schema[];
  anyOf?: Schema[];
  allOf?: Schema[];
  properties?: Record<string, Schema>;
  required?: string[];
  items?: Schema;
  additionalProperties?: boolean | Schema;
  description?: string;
}

/** A form of the document that the generator does not know, with the sentence that says so. */
export class Refusal extends Error {
  constructor(message: string) {
    super(message);
    this.name = "Refusal";
  }
}

/** Stops the generator at a schema, with what it found there. */
function refuse(at: string, found: string): never {
  throw new Refusal(`the schema ${at} ${found}: teach src/api/generate/schema.ts this form, or keep it out of the document`);
}

/** The words that describe, which every form may carry and which say nothing of the type. */
const DESCRIBE = ["description", "title", "default", "examples", "deprecated", "readOnly", "writeOnly", "$comment"];

/** The keywords that name the form of a schema, of which a schema carries one at most. */
const FORMS = ["$ref", "const", "enum", "oneOf", "anyOf", "allOf"] as const;

/** The keywords that each form carries, by its form keyword or by its type. */
const WORDS: Record<string, string[]> = {
  $ref: ["$ref"],
  const: ["const", "type"],
  enum: ["enum", "type"],
  oneOf: ["oneOf"],
  anyOf: ["anyOf"],
  allOf: ["allOf"],
  null: ["type"],
  boolean: ["type"],
  integer: ["type", "format", "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"],
  number: ["type", "format", "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"],
  string: ["type", "format", "pattern", "minLength", "maxLength", "not"],
  array: ["type", "items", "minItems", "maxItems", "uniqueItems"],
  object: ["type", "properties", "required", "additionalProperties"],
};

/** The types of JSON Schema that the generator reads. */
const TYPES = ["null", "boolean", "integer", "number", "string", "array", "object"];

/** The beginning of a reference to a schema of the document. */
export const SCHEMAS = "#/components/schemas/";

/** Whether a value is an object of keywords. */
export function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** A name of a type, which TypeScript can spell. */
export function typeName(name: string, at: string): string {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) refuse(at, `is named ${JSON.stringify(name)}, which TypeScript cannot spell as the name of a type`);
  return name;
}

/** The name that a reference reaches, `#/components/schemas/RunView` is `RunView`, which is one of
 * the names of the schemas of the document. */
export function refName(ref: unknown, at: string, names: ReadonlySet<string>): string {
  const found = `refers to ${JSON.stringify(ref)}, which is no schema of the document under ${SCHEMAS}`;
  if (typeof ref !== "string" || !ref.startsWith(SCHEMAS)) refuse(at, found);
  const name = typeName(ref.slice(SCHEMAS.length), at);
  if (!names.has(name)) refuse(at, found);
  return name;
}

/** A name of a property, quoted where it is no identifier. */
export function key(name: string): string {
  return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name) ? name : JSON.stringify(name);
}

/** The union of a list of type texts, each once, in their order. */
function union(parts: string[]): string {
  const once = [...new Set(parts)];
  return once.length === 1 ? once[0]! : once.map((part) => `(${part})`).join(" | ");
}

/** Refuses a keyword of a schema that its form does not carry. */
function only(schema: Record<string, unknown>, words: string[], form: string, at: string): void {
  for (const word of Object.keys(schema)) {
    if (!words.includes(word) && !DESCRIBE.includes(word)) refuse(at, `has the keyword ${word} beside ${form}`);
  }
}

/** The list of schemas under a keyword, which holds one at least. */
function schemas(schema: Record<string, unknown>, word: string, at: string): unknown[] {
  const list = schema[word];
  if (!Array.isArray(list) || list.length === 0) refuse(at, `has ${JSON.stringify(list)} under ${word}, where the generator reads a list of one item or more`);
  return list;
}

/** The types that a schema names under `type`, each one that the generator reads. */
function types(type: unknown, at: string): string[] {
  const list = Array.isArray(type) ? type : [type];
  if (list.length === 0) refuse(at, "has an empty list under type");
  for (const one of list) {
    if (typeof one !== "string" || !TYPES.includes(one)) {
      refuse(at, `has the type ${JSON.stringify(one)}, which is no type of JSON Schema that the generator reads`);
    }
  }
  return list as string[];
}

/** The types of JSON that a value of a `const` or an `enum` is of. */
function typesOfValue(value: unknown, at: string): string[] {
  if (value === null) return ["null"];
  if (typeof value === "boolean") return ["boolean"];
  if (typeof value === "string") return ["string"];
  if (typeof value === "number") {
    if (!Number.isInteger(value)) return ["number"];
    if (!Number.isSafeInteger(value)) refuse(at, `has the value ${value}, which a number of JavaScript does not hold exactly`);
    return ["integer", "number"];
  }
  return refuse(at, `has the value ${JSON.stringify(value)}, which is no string, number, boolean or null`);
}

/** The type text of one value of a `const` or an `enum`, which is of the `type` of its schema. */
function value(value: unknown, type: unknown, at: string): string {
  const of = typesOfValue(value, at);
  if (type !== undefined && !types(type, at).some((one) => of.includes(one))) {
    refuse(at, `has the value ${JSON.stringify(value)}, which is not of its type ${JSON.stringify(type)}`);
  }
  return JSON.stringify(value);
}

/** Whether an alternative of a list is the value `"other"`, or a list of values that holds it. */
function namesOther(alternative: unknown): boolean {
  return isObject(alternative) && (alternative.const === "other" || (Array.isArray(alternative.enum) && alternative.enum.includes("other")));
}

/** The type text of an open list of these values. */
function open(values: unknown[], at: string): string {
  for (const one of values) {
    if (typeof one !== "string") refuse(at, `is an open list, one of whose values is "other", with the value ${JSON.stringify(one)}, which is no string`);
  }
  return `Open<${union(values.map((one) => JSON.stringify(one)))}>`;
}

/** The type text of one schema, at the place that `at` names in the document, whose schemas are of
 * these names. */
export function typeOf(schema: unknown, at: string, names: ReadonlySet<string>): string {
  if (!isObject(schema)) refuse(at, `is ${JSON.stringify(schema)}, where the generator reads an object of keywords`);
  const forms = FORMS.filter((form) => Object.hasOwn(schema, form));
  if (forms.length > 1) refuse(at, `has both ${forms[0]} and ${forms[1]}`);
  const form = forms[0];
  if (form === undefined) return typed(schema, at, names);
  only(schema, WORDS[form]!, form, at);
  switch (form) {
    case "$ref":
      return refName(schema.$ref, at, names);
    case "const":
      return value(schema.const, schema.type, at);
    case "enum": {
      const values = schemas(schema, "enum", at);
      const texts = values.map((one) => value(one, schema.type, at));
      return values.includes("other") ? open(values, at) : union(texts);
    }
    case "oneOf":
    case "anyOf": {
      const alternatives = schemas(schema, form, at);
      const texts = alternatives.map((alternative, index) => typeOf(alternative, `${at}.${form}[${index}]`, names));
      if (!alternatives.some(namesOther)) return union(texts);
      const values = alternatives.flatMap((alternative, index) => {
        if (isObject(alternative) && Object.hasOwn(alternative, "const")) return [alternative.const];
        if (isObject(alternative) && Array.isArray(alternative.enum)) return alternative.enum;
        return refuse(`${at}.${form}[${index}]`, `is no const and no enum, in an open list, one of whose values is "other"`);
      });
      return open(values, at);
    }
    case "allOf":
      return schemas(schema, "allOf", at)
        .map((part, index) => `(${typeOf(part, `${at}.allOf[${index}]`, names)})`)
        .join(" & ");
  }
}

/** The type text of a schema of a `type`, or of a list of types. */
function typed(schema: Record<string, unknown>, at: string, names: ReadonlySet<string>): string {
  if (schema.type === undefined) refuse(at, `has none of ${[...FORMS, "type"].join(", ")}`);
  const list = types(schema.type, at);
  only(schema, [...new Set(list.flatMap((type) => WORDS[type]!))], `type ${list.join(", ")}`, at);
  if (Object.hasOwn(schema, "not")) {
    const not = schema.not;
    if (!isObject(not) || Object.keys(not).join() !== "pattern" || typeof not.pattern !== "string") {
      refuse(at, `has ${JSON.stringify(not)} under not, where the generator reads a pattern alone`);
    }
    if (schema.type !== "string") refuse(at, `has the keyword not beside type ${list.join(", ")}, where the generator reads it beside the type string alone`);
  }
  return Array.isArray(schema.type) ? union(list.map((type) => one(type, schema, at, names))) : one(list[0]!, schema, at, names);
}

/** The type text of a schema under one of its types. */
function one(type: string, schema: Record<string, unknown>, at: string, names: ReadonlySet<string>): string {
  switch (type) {
    case "null":
      return "null";
    case "boolean":
      return "boolean";
    case "integer":
    case "number":
      return "number";
    case "string":
      return "string";
    case "array":
      if (schema.items === undefined) refuse(at, "is an array that names no items");
      return `(${typeOf(schema.items, `${at}.items`, names)})[]`;
    default:
      return objectOf(schema, at, names);
  }
}

/** The type text of an object schema. */
function objectOf(schema: Record<string, unknown>, at: string, names: ReadonlySet<string>): string {
  const properties = schema.properties;
  const rest = schema.additionalProperties;
  const named = schema.required ?? [];
  if (!Array.isArray(named)) refuse(at, `has ${JSON.stringify(named)} under required, where the generator reads a list of names`);
  for (const name of named) {
    if (!isObject(properties) || typeof name !== "string" || !Object.hasOwn(properties, name)) {
      refuse(at, `requires ${JSON.stringify(name)}, which is none of its properties`);
    }
  }
  if (properties === undefined) {
    if (rest === undefined) return "{ [key: string]: unknown }";
    if (!isObject(rest)) refuse(at, `has no properties and additionalProperties ${JSON.stringify(rest)}`);
    return `{ [key: string]: ${typeOf(rest, `${at}.additionalProperties`, names)} }`;
  }
  if (!isObject(properties) || Object.keys(properties).length === 0) {
    refuse(at, `has ${JSON.stringify(properties)} under properties, where the generator reads one property or more`);
  }
  if (rest !== undefined && rest !== false) {
    refuse(at, `has properties and additionalProperties ${isObject(rest) ? "of a schema" : JSON.stringify(rest)} beside them`);
  }
  const required = new Set(named);
  const fields = Object.entries(properties).map(
    ([name, field]) => `${key(name)}${required.has(name) ? "" : "?"}: ${typeOf(field, `${at}.${name}`, names)};`,
  );
  return `{ ${fields.join(" ")} }`;
}

/** The first sentence of a description, as one line of a doc comment, or nothing. */
export function about(description: unknown): string {
  if (typeof description !== "string") return "";
  const first = description.split(/(?<=\.)\s/)[0]!.replace(/\s+/g, " ").replace(/\*\//g, "* /");
  return `/** ${first} */\n`;
}
