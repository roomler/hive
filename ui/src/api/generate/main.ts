// `node src/api/generate/main.ts`, from `ui/`: writes `src/api/generated.ts` from the document of
// the API. With `--check` it writes nothing, and ends with 1 where the file is not what the
// document gives. `just ui` runs it before the type check, so the page is checked against the
// document as the checkout holds it. A form of the document that the generator does not know
// stops it with the sentence of its refusal, and it writes nothing.

import { readFileSync, writeFileSync } from "node:fs";

import { type Document, generated } from "./document.ts";
import { DOCUMENT, GENERATED } from "./paths.ts";
import { Refusal } from "./schema.ts";

let text = "";
try {
  text = generated(JSON.parse(readFileSync(DOCUMENT, "utf8")) as Document);
} catch (error) {
  if (!(error instanceof Refusal)) throw error;
  process.stderr.write(`the types of the API are not made: ${error.message}\n`);
  process.exit(1);
}
if (process.argv.includes("--check")) {
  let held = "";
  try {
    held = readFileSync(GENERATED, "utf8");
  } catch {
    // A file that is not there is not what the document gives.
  }
  if (held !== text) {
    process.stderr.write("src/api/generated.ts is not what the document gives: run node src/api/generate/main.ts\n");
    process.exit(1);
  }
} else {
  writeFileSync(GENERATED, text);
}
