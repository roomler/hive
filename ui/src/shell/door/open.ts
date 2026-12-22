// How the page gets through the door, before anything else runs.
//
// `hive open` opens the page with a one-time code in the fragment of its address,
// `#code=<code>`. The fragment never reaches a server, and the page takes it out of the address
// at once, in the place of the history entry, before its first request: no reload, no bookmark
// and no entry of the history holds the code. The page hands the code in at `POST /v1/open` and
// keeps the credential that it gets ([`./credential.ts`]). Without a code it asks with the
// credential that it keeps. Where neither works, the door is closed, and the page says how to open
// it again: `hive open`, which a page cannot do itself, since only the token of `api.json` makes
// a code. A code that the process of a session hands in is refused as well, since a page answers for
// the person (`docs/concepts/needs-you.md`, Whose an answer is). `hive open` would then lead to the
// same browser and the same refusal, so the page says what the daemon said of it.

import { type Api, Refused } from "../../api/client.ts";
import type { Installation } from "../../api/generated.ts";
import type { Credential } from "./credential.ts";

/** Why the door is closed. */
export type Closed =
  /** The page has no credential and came with no code. */
  | "no_credential"
  /** The code was used already, or is older than its minute, and the page keeps no credential. */
  | "code_refused"
  /** The credential ended: the daemon restarted, or newer pages took its place. */
  | "ended"
  /** The daemon laid the page to a session, and the page keeps no credential. */
  | OfASession;

/** The refusal of a page that the daemon lays to a session. */
export interface OfASession {
  /** The sentence of the daemon, which names the session and its process, and says what helps. */
  said: string;
}

/** What the door decided. */
export type Door = { open: true; installation: Installation } | { open: false; why: Closed };

/** The code in a fragment, `#code=<code>`, as the server made it, or `null`. */
export function codeOf(hash: string): string | null {
  const code = new URLSearchParams(hash.replace(/^#/, "")).get("code");
  return code === null || code === "" ? null : code;
}

/** What the door needs of the page. */
export interface Entry {
  api: Api;
  credential: Credential;
  /** The fragment of the address as the page was opened. */
  hash: string;
  /** Takes the fragment out of the address, in the place of the current entry of the history. */
  clearHash(): void;
}

/** Goes through the door: takes the code out of the address, hands it in, and asks
 * `GET /v1/installation` with the credential, which is the first request that needs one. */
export async function enter(entry: Entry): Promise<Door> {
  const code = codeOf(entry.hash);
  if (code !== null) entry.clearHash();
  let refused: Closed | null = null;
  if (code !== null) {
    try {
      entry.credential.keep(await entry.api.open(code));
    } catch (error) {
      if (!(error instanceof Refused)) throw error;
      refused = error.problem?.error === "origin_refused" ? { said: error.problem.message } : "code_refused";
    }
  }
  const token = entry.credential.token();
  if (token === null) return { open: false, why: refused ?? "no_credential" };
  try {
    return { open: true, installation: await entry.api.get("installation.get") };
  } catch (error) {
    if (error instanceof Refused && error.ended) {
      entry.credential.forget(token);
      return { open: false, why: refused ?? "ended" };
    }
    throw error;
  }
}
