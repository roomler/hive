// Whose conversation an address names, and the address of a conversation.

import assert from "node:assert/strict";
import { test } from "node:test";

import { namesOf, whoseOf } from "../../src/transcript/place.ts";

const SESSION = "019af463-8f9b-7004-8203-040506070809";
const WORKER = "019af463-8f9b-7004-8203-04050607080a";

test("an address names the conversation of a session, or of a worker in it, and reads back", () => {
  for (const whose of [{ session: SESSION, agent: null }, { session: SESSION, agent: WORKER }]) assert.deepEqual(whoseOf(namesOf(whose)), whose);
});

test("an address that is no conversation's names none, whichever of its names is wrong", () => {
  for (const names of [[], ["Your daemon is broken"], [SESSION, "worker"], ["x", WORKER], [SESSION, WORKER, WORKER], [`${SESSION}x`]]) assert.equal(whoseOf(names), null, JSON.stringify(names));
});
