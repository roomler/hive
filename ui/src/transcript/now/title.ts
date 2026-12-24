// The title of the session whose conversation the page shows, as its harness keeps it in the transcript: a
// name that the session was given, or a title that the harness made. It is words of the session, so the page
// draws it in the box of such words, as text and on one line.
//
// The daemon reads the end of a file for it, and it changes as the session goes on. So it is asked for once
// the page knows the session, and again when a turn of it begins or ends, never with each event. A title that
// came stays until another comes, since an answer without one says only that the end of the file holds none.
// Nothing is said of an answer that does not come: the head names the session by its run and its agent.

import { shallowRef } from "vue";

import type { SessionView, TitledBy } from "../../api/generated.ts";
import type { Shell } from "../../shell/context.ts";
import { visible } from "../../shell/visible.ts";

/** A title as the page writes it, after the words that say who gave it. */
export interface Titled {
  by: string;
  words: string;
}

const BY: Record<TitledBy, string> = { given: "Named", harness: "Titled by the harness", other: "Titled" };

/** The turn that the session is in, or the rest that it is at: another one where a turn began or ended. */
function turnOf(session: SessionView): string {
  if (session.session.end != null || session.state === "ended") return "ended";
  return session.state === "idle" ? `idle since ${session.since}` : "in a turn";
}

export class Title {
  /** The title, or `null` until one came. */
  readonly now = shallowRef<Titled | null>(null);
  readonly #shell: Shell;
  #turn: string | null = null;
  #asked: AbortController | null = null;

  constructor(shell: Shell) {
    this.#shell = shell;
  }

  /** Asks for the title of `session` where its turn is another one than when it was asked for last. */
  follows(session: SessionView): void {
    const turn = turnOf(session);
    if (turn === this.#turn || !this.#shell.installation.value.serves.includes("titles")) return;
    this.#turn = turn;
    this.stop();
    const asked = new AbortController();
    this.#asked = asked;
    this.#shell.api.get("titles.list", { query: { session: [session.session.id] } }, asked.signal).then(
      ({ items: [one] }) => {
        if (one !== undefined && !asked.signal.aborted) this.now.value = { by: BY[one.by] ?? BY.other, words: visible(one.title.text) };
      },
      () => {},
    );
  }

  /** Lets go of the question that has no answer yet. */
  stop(): void {
    this.#asked?.abort();
  }
}
