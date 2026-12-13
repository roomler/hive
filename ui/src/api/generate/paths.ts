// Where the generator reads the document and writes the types.

import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** The folder `ui/`. */
const ui = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

/** The document of the API, from the root of the checkout. */
export const DOCUMENT = join(ui, "..", "crates", "hive-api", "openapi.json");

/** The file that is made. */
export const GENERATED = join(ui, "src", "api", "generated.ts");
