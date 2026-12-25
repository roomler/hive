// What the person writes at length and sends to a session: a prompt of one that runs (`talk/prompts.ts`), or the
// brief of a new one (`launch/launching.ts`). It stands apart from both, so that the Cockpit loads neither for the
// other.

import { Refused } from "../../../api/client.ts";
import { nothingDone } from "./steer.ts";

/** The most that such a text takes, in bytes of its JSON: a body of the API is no longer than 16 KiB. */
export const TEXT_MOST = 15 * 1024;

/** Whether a text is short enough to be sent at once. */
export const fits = (text: string): boolean => new TextEncoder().encode(JSON.stringify(text)).length <= TEXT_MOST;

/** Of an error, where a command stands whose words the person may send again. */
export type Failed =
  /** Nothing was sent, as `why` says. */
  | { at: "refused"; why: string }
  /** Whether it was sent is not known, as `why` says. */
  | { at: "unknown"; why: string };

/** Of an error, where the command stands. */
export function standOf(error: unknown): Failed {
  if (!(error instanceof Refused)) return { at: "unknown", why: "The daemon did not answer." };
  const why = error.problem?.message ?? `The daemon answered ${error.status}.`;
  if (nothingDone(error)) return { at: "refused", why };
  return { at: "unknown", why: error.again ? `${why} It was sent before that and brought no answer.` : why };
}
