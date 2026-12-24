// Whether the daemon takes the parameter `empty` on its lists of runs, agents and sessions, by which
// they leave out the empty runs, in which nothing was asked. A daemon of an earlier revision of the
// API refuses the parameter, and a load that sends it there fails whole.

import type { Installation } from "./generated.ts";

/** The first revision of the API whose lists take `empty`: `EMPTY_FROM` of
 * `crates/hive-api/src/contract/query.rs`, which a test holds against this. */
export const EMPTY_FROM = 33;

/** Whether the lists of an installation can leave out the empty runs. */
export function sifts(installation: Pick<Installation, "api">): boolean {
  return installation.api.revision >= EMPTY_FROM;
}
