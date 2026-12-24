// The revision from which the lists take `empty`, held against the contract of the API.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { EMPTY_FROM, sifts } from "../../src/api/empty.ts";
import type { Installation } from "../../src/api/generated.ts";

const QUERY = new URL("../../../crates/hive-api/src/contract/query.rs", import.meta.url);

test("the page sends the parameter from the revision that the contract names", () => {
  const named = /pub const EMPTY_FROM: u32 = (\d+);/.exec(readFileSync(QUERY, "utf8"));
  assert.equal(Number(named?.[1]), EMPTY_FROM, "EMPTY_FROM of ui/src/api/empty.ts and of the contract");
  const of = (revision: number): Pick<Installation, "api"> => ({ api: { major: 1, revision } }) as Pick<Installation, "api">;
  assert.equal(sifts(of(EMPTY_FROM)), true);
  assert.equal(sifts(of(EMPTY_FROM - 1)), false);
});
