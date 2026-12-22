// The id of a command: a UUID of version 7, in its lower-case hyphenated text, which the client
// makes once for each command and sends in the header `Hive-Command`
// (`crates/hive-api/src/contract/command.rs`). The daemon keeps the answer of each id, so a command
// sent again under its id is done once.
//
// The time in the id is that of the wall clock of the system and the rest is random. Nothing reads
// the time back out of it: an id that two pages make at one time differs by its random part.

import { browserClock } from "../shell/clock.ts";

/** The header that names a command. */
export const COMMAND = "Hive-Command";

/** How many random bytes an id takes. */
export const RANDOM_BYTES = 10;

/** The id of a command made at `wall`, in milliseconds since 1970, with these random bytes. */
export function commandId(wall: number, random: Uint8Array): string {
  const time = Math.max(0, Math.trunc(wall)).toString(16).padStart(12, "0").slice(-12);
  const bytes = [...random.subarray(0, RANDOM_BYTES)];
  if (bytes.length < RANDOM_BYTES) throw new Error(`the id of a command takes ${RANDOM_BYTES} random bytes`);
  bytes[0] = 0x70 | (bytes[0]! & 0x0f);
  bytes[2] = 0x80 | (bytes[2]! & 0x3f);
  const rest = bytes.map((byte) => byte.toString(16).padStart(2, "0")).join("");
  return [time.slice(0, 8), time.slice(8), rest.slice(0, 4), rest.slice(4, 8), rest.slice(8)].join("-");
}

/** A new id, from the clock and the randomness of the browser. */
export function browserId(): string {
  return commandId(browserClock.wall(), crypto.getRandomValues(new Uint8Array(RANDOM_BYTES)));
}
