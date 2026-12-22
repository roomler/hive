// Usage: node tools/nightly/schema/judge.mjs <cases.jsonl> [--out <file>]
//
// The judge of the schema lane of the night: each case that the test of the kit wrote
// (hive_testkit::nightly::schema), its text checked against the exported schema of an event,
// crates/hive-core/schema/event.schema.json, by Ajv (draft 2020-12, strict, with its formats),
// and that answer held to the reader's verdict:
//   read by the reader, refused by the schema          a fault, always
//   taken by the schema, left unread by the reader     explained where the case carries the reason
//                                                      of a rule across fields, which the core gives
//                                                      with the error, or where rules.json lists the
//                                                      words with which the reader's word on the data
//                                                      of a kind begins, under a class that also
//                                                      holds errors of form, a fault otherwise
//   taken by the schema, not an event at all           a fault
//   refused by both, or taken by both                  they agree
// It prints its judgement, and writes it to the file that --out names, for the lane (lane.mjs).
// Ends with 1 where a case is a fault, and with 2 where the cases or the schema do not read. Ajv
// comes from the packages of this folder, installed from its lock.
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { isMain } from "../../ci/main.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "..", "..", "..");

/** The exported schema of an event. */
export const SCHEMA = "crates/hive-core/schema/event.schema.json";

/** The class of an error of the reader: the name of its variant, before its words. */
export const classOf = (error) => /^([A-Za-z0-9]+):/.exec(error ?? "")?.[1] ?? null;

/** What the reader said of the data of a kind, after `Data: the data of <kind>: `, or none. */
export const reasonOf = (error) => /^[A-Za-z0-9]+: the data of [a-z0-9_]+\.[a-z0-9_]+: (.*)$/s.exec(error ?? "")?.[1] ?? null;

/**
 * The rules across fields that the core cannot sort by the error alone: for a class that also holds
 * errors of form, `Data`, the words of each of its errors that a rule across fields explains, by
 * its reason. The core sorts every other error whole, and the case carries its reason.
 * @typedef {Record<string, Record<string, string>>} Rules
 */

/**
 * The judgement of one case.
 * @param {"read"|"unread"|"not_an_event"} verdict what the reader says
 * @param {string|undefined} error the error of an unread case, as `Class: words`
 * @param {string|undefined} across the reason of the error where the core sorts it as a rule across fields
 * @param {boolean} takes whether the schema takes the text
 * @param {Rules} rules the words of a class that a rule across fields explains
 * @returns {{ judged: "agree"|"explained"|"fault", why: string }}
 */
export function judgeOf(verdict, error, across, takes, rules) {
  if (verdict === "read") return takes ? { judged: "agree", why: "taken by both" } : { judged: "fault", why: "read by the reader and refused by the schema" };
  if (!takes) return { judged: "agree", why: "refused by both" };
  if (verdict === "not_an_event") return { judged: "fault", why: "taken by the schema and not an event" };
  if (verdict !== "unread") throw new Error(`no verdict of the reader: ${JSON.stringify(verdict)}`);
  const cls = classOf(error);
  if (cls !== null && across) return { judged: "explained", why: `${cls}: ${across}` };
  const reason = cls !== null && Object.hasOwn(rules, cls) ? reasonOf(error) : null;
  const words = reason === null ? undefined : Object.entries(rules[cls]).find(([w]) => reason.startsWith(w));
  if (words) return { judged: "explained", why: `${cls}: ${words[1]}` };
  return { judged: "fault", why: `taken by the schema and unread by the reader, as ${cls ?? "an error of no class"}, which no rule across fields explains` };
}

/**
 * The differences of the cases: a count of each answer, and the faults, at most `most` of them.
 * @param {Iterable<{ text: string, verdict: string, error?: string, across?: string, kind?: string, path?: string, change?: string, source: string }>} cases
 * @param {(value: unknown) => boolean} validate the schema
 * @param {Rules} rules
 */
export function differencesOf(cases, validate, rules, most = 50) {
  const counts = { agree: 0, explained: 0, fault: 0 };
  const byClass = {};
  const faults = [];
  let count = 0;
  for (const c of cases) {
    count++;
    let value;
    try {
      value = JSON.parse(c.text);
    } catch {
      value = undefined;
    }
    const takes = value !== undefined && validate(value) === true;
    const { judged, why } = judgeOf(c.verdict, c.error, c.across, takes, rules);
    counts[judged]++;
    if (judged === "explained") byClass[classOf(c.error)] = (byClass[classOf(c.error)] ?? 0) + 1;
    if (judged === "fault" && faults.length < most) faults.push({ source: c.source, kind: c.kind ?? null, path: c.path ?? null, change: c.change ?? null, why });
  }
  return { cases: count, counts, byClass, faults };
}

/** The cases of lines of JSON, each line one case, an empty line none. */
export function* casesOf(lines) {
  let n = 0;
  for (const l of typeof lines === "string" ? lines.split("\n") : lines) {
    n++;
    if (!l.trim()) continue;
    try {
      yield JSON.parse(l);
    } catch {
      throw new Error(`line ${n} of the cases is no JSON`);
    }
  }
}

/**
 * The lines of a file, read a piece at a time: the cases of a night are more text than one string
 * of the engine holds.
 * @param {string} file
 */
export function* linesOf(file, piece = 1 << 20) {
  const fd = fs.openSync(file, "r");
  try {
    const buffer = Buffer.alloc(piece);
    let rest = Buffer.alloc(0);
    for (;;) {
      const got = fs.readSync(fd, buffer, 0, piece, null);
      if (!got) break;
      let all = Buffer.concat([rest, buffer.subarray(0, got)]);
      let end;
      while ((end = all.indexOf(10)) >= 0) {
        yield all.subarray(0, end).toString("utf8").replace(/\r$/, "");
        all = all.subarray(end + 1);
      }
      rest = Buffer.from(all);
    }
    if (rest.length) yield rest.toString("utf8").replace(/\r$/, "");
  } finally {
    fs.closeSync(fd);
  }
}

/** The words of a rule across fields, from rules.json beside this file. */
export const readRules = () => JSON.parse(fs.readFileSync(path.join(HERE, "rules.json"), "utf8"));

/** The validator of the exported schema, from the Ajv of this folder. */
export function validatorOf(schema) {
  const require = createRequire(path.join(HERE, "package.json"));
  const Ajv2020 = require("ajv/dist/2020").default;
  const addFormats = require("ajv-formats").default;
  const ajv = new Ajv2020({ strict: true, allErrors: false });
  addFormats(ajv);
  return ajv.compile(schema);
}

/**
 * The command, which ends with the code that it returns. A test gives it a validator, and writers
 * of what it prints and of its errors, of its own.
 * @param {string[]} argv
 */
export function main(argv, { validator = validatorOf, print = (/** @type {string} */ text) => process.stdout.write(text), error = console.error } = {}) {
  if (!(argv.length === 1 || (argv.length === 3 && argv[1] === "--out"))) {
    error("Usage: node tools/nightly/schema/judge.mjs <cases.jsonl> [--out <file>]");
    return 2;
  }
  let result;
  try {
    const validate = validator(JSON.parse(fs.readFileSync(path.join(ROOT, SCHEMA), "utf8")));
    result = differencesOf(casesOf(linesOf(argv[0])), validate, readRules());
  } catch (e) {
    error(`The schema lane could not judge: ${e.message}`);
    return 2;
  }
  const text = `${JSON.stringify(result, null, 2)}\n`;
  if (argv[2] !== undefined) fs.writeFileSync(argv[2], text);
  print(text);
  return result.counts.fault ? 1 : 0;
}

if (isMain(import.meta.url)) process.exitCode = main(process.argv.slice(2));
