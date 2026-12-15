// Loaded before every test of the web UI (`node --import ./tests/kit/setup.ts --test`): a snapshot
// is kept in the folder `snapshots` beside its test, under the name of the test file without
// `.test.ts` or `.ts`, which the check of the fixtures of the test kit knows as a fixture folder (B06).

import { snapshot } from "node:test";
import { basename, dirname, join } from "node:path";

snapshot.setResolveSnapshotPath((test) => {
  if (test === undefined) throw new Error("a snapshot outside a test file");
  return join(dirname(test), "snapshots", `${basename(test).replace(/\.test\.ts$/, "").replace(/\.ts$/, "")}.snapshot`);
});
