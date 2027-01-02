// What an answer of the mock gained since it was recorded, by the document of the API. A contract
// after the freeze grows by fields that may be left out, and the mock and the recordings are of two
// blocks, so the check of the recordings (`record.ts --check`) lets such a field be new: one that
// the recording lacks at its place, that the schema of that very place names and does not require,
// and whose value is not `null`, since a field that says nothing is left out.
//
// The place is found from the route that was asked, through `$ref`, `oneOf`, `anyOf`, `allOf`, the
// items of a list and the values of a map, beside the recorded answer. Of the alternatives of a
// place those count whose constants the answer holds and whose required fields it has, and where
// several count, each has to let the field be left out. A place that the document does not describe
// gains nothing. A schema whose form is not read here, or that refers to itself before it says anything,
// is an error that names it.
//
// This takes fields out and judges nothing else: what is left is compared as a text, so a value, a
// row, an order or a field that is gone stays a fault. Nor is the value of a new field held to its
// schema here, but that it is not `null`.

import { readFileSync } from "node:fs";

import type { Document } from "../../src/api/generate/document.ts";
import { DOCUMENT } from "../../src/api/generate/paths.ts";
import { isObject, Refusal, SCHEMAS } from "../../src/api/generate/schema.ts";

/** A schema of the document, with the name of its place: the nearest schema with a name of its own,
 * and the fields from there. */
interface Place {
  at: string;
  schema: unknown;
}

/** What one alternative of a place says of an object or a list. */
interface Form {
  fields: Map<string, Place>;
  required: Set<string>;
  /** The values of a map. */
  values?: Place;
  /** The items of a list. */
  items?: Place;
}

/** A fixture file of any recorder: what was asked and answered, in its order. */
interface Recording {
  answers: { asked: string; answer: unknown }[];
}

/** Whether `written`, the text of a fixture, is the `text` of what the mock answered, but for the
 * fields that the contract gained since, by `document`. Where it is, the name of each goes into
 * `gained`, as `SessionView.run_by_hive`. */
export function same<F extends Recording>(written: string, answered: F, text: (file: F) => string, gained: Set<string>, document?: Document): boolean {
  if (written === text(answered)) return true;
  let recorded: Partial<Recording> | null;
  try {
    recorded = JSON.parse(written) as Partial<Recording> | null;
  } catch {
    return false;
  }
  const contract = document ?? (JSON.parse(readFileSync(DOCUMENT, "utf8")) as Document);
  const found = new Set<string>();
  const answers = answered.answers.map(({ asked, answer }, index) => {
    const schema = answerOf(contract, asked);
    const places = schema === undefined ? [] : [{ at: asked, schema }];
    return { asked, answer: without(contract, places, recorded?.answers?.[index]?.answer, answer, found) };
  });
  if (written !== text({ ...answered, answers })) return false;
  for (const name of found) gained.add(name);
  return true;
}

/** The schema of the answer `200` of the route that a target asks, by its path without the query:
 * the path that the document has as it stands goes before one with values in braces. */
function answerOf(document: Document, asked: string): unknown {
  const parts = asked.split("?")[0]!.split("/");
  const fits = (path: string) => {
    const of = path.split("/");
    return of.length === parts.length && of.every((part, index) => part === parts[index] || /^\{.*\}$/.test(part));
  };
  const paths = Object.keys(document.paths);
  const path = paths.find((one) => one === parts.join("/")) ?? paths.find(fits);
  return path === undefined ? undefined : document.paths[path]!.get?.responses?.["200"]?.content?.["application/json"]?.schema;
}

/** `now` without what it gained since `held`, at a place with these alternatives. */
function without(document: Document, places: Place[], held: unknown, now: unknown, gained: Set<string>): unknown {
  if (Array.isArray(held) && Array.isArray(now)) {
    const items = places.flatMap((place) => forms(document, place, now)).flatMap((form) => form.items ?? []);
    return now.map((one, index) => without(document, items, held[index], one, gained));
  }
  if (!isObject(held) || !isObject(now)) return now;
  const of = places.flatMap((place) => forms(document, place, now));
  return Object.fromEntries(
    Object.entries(now).flatMap(([name, value]) => {
      const inside = of.flatMap((form) => form.fields.get(name) ?? form.values ?? []);
      if (Object.hasOwn(held, name)) return [[name, without(document, inside, held[name], value, gained)]];
      const optional = of.length > 0 && of.every((form) => form.fields.has(name) && !form.required.has(name));
      if (!optional || value === null) return [[name, value]];
      gained.add(inside[0]!.at);
      return [];
    }),
  );
}

/** The alternatives of a place that `value`, an object or a list, can be of. `through` are the schemas whose
 * references led here from the place. */
function forms(document: Document, { at, schema }: Place, value: Record<string, unknown> | unknown[], through: readonly string[] = []): Form[] {
  if (!isObject(schema)) throw new Refusal(`the schema ${at} is ${JSON.stringify(schema) ?? "nothing"}, where an object of keywords is read`);
  if (typeof schema.$ref === "string") {
    const name = schema.$ref.slice(SCHEMAS.length);
    if (!Object.hasOwn(document.components.schemas, name)) throw new Refusal(`the schema ${at} refers to ${schema.$ref}, which is no schema of the document`);
    if (through.includes(name)) throw new Refusal(`the schema ${name} refers to itself before it says anything, by ${[...through, name].join(", ")}`);
    return forms(document, { at: name, schema: document.components.schemas[name] }, value, [...through, name]);
  }
  const either = schema.oneOf ?? schema.anyOf;
  if (Array.isArray(either)) return either.flatMap((one) => forms(document, { at, schema: one }, value, through));
  if (Array.isArray(schema.allOf)) {
    const none: Form = { fields: new Map(), required: new Set() };
    return schema.allOf.reduce<Form[]>(
      (whole, part) => whole.flatMap((one) => forms(document, { at, schema: part }, value, through).map((other) => both(one, other))),
      [none],
    );
  }
  if (schema.type === undefined && !Object.hasOwn(schema, "const") && !Object.hasOwn(schema, "enum")) {
    throw new Refusal(`the schema ${at} has none of $ref, oneOf, anyOf, allOf, const, enum and type: ${JSON.stringify(schema)}`);
  }
  if (![schema.type].flat().includes(Array.isArray(value) ? "array" : "object")) return [];
  if (Array.isArray(value)) return [{ fields: new Map(), required: new Set(), items: { at: `${at}[]`, schema: schema.items } }];
  const fields = Object.entries(isObject(schema.properties) ? schema.properties : {});
  const required = new Set((schema.required ?? []) as string[]);
  if ([...required].some((name) => !Object.hasOwn(value, name))) return [];
  if (fields.some(([name, field]) => isObject(field) && Object.hasOwn(field, "const") && Object.hasOwn(value, name) && value[name] !== field.const)) return [];
  return [
    {
      fields: new Map(fields.map(([name, field]) => [name, { at: `${at}.${name}`, schema: field }])),
      required,
      values: isObject(schema.additionalProperties) ? { at: `${at}{}`, schema: schema.additionalProperties } : undefined,
    },
  ];
}

/** What two parts of an `allOf` say together. */
function both(one: Form, other: Form): Form {
  return {
    fields: new Map([...one.fields, ...other.fields]),
    required: new Set([...one.required, ...other.required]),
    values: one.values ?? other.values,
    items: one.items ?? other.items,
  };
}
