// What other blocks add to the conversation of a session, found by its folder as the Cockpit finds its
// parts: B38 writes `ui/src/tabs/cockpit/actions/talk/part.ts`, and no file of the view names it. A build
// without that folder shows the conversation alone.
//
// The view reads a conversation and sends nothing. A part draws what the person does in it: the field for a
// prompt, and what waits for them. It is told whose conversation it is, what Hive knows of the session, and
// the items that the page holds, and it changes none of the three. What a part says is Hive's, so it stands
// outside every box of a text of the conversation.

import type { Component } from "vue";

import type { Known } from "./now/follow.ts";
import type { Whose } from "./place.ts";
import type { Conversation } from "./read/follow.ts";

/** Where a part is drawn. */
export type TalkPlace =
  /** After the last line of the conversation, as what follows on it. */
  | "after"
  /** In the foot of the view, which stays in sight. */
  | "foot";

/** What a part tells the view. */
export interface TalkPart {
  /** The name of its folder, a `/` and a name of its own, as `talk/field`. */
  name: string;
  place: TalkPlace;
  /** What is drawn, given what `TalkGiven` holds. */
  component: Component;
}

/** What the view gives each part. */
export interface TalkGiven {
  whose: Whose;
  /** What Hive knows of the session, or `null` until it is read. Where the address names a worker that the run
   * does not hold, its `worker` is `null`. */
  known: Known | null;
  /** Whether that is what Hive knew last, as its last answer did not come. */
  behind: boolean;
  /** The conversation as the page holds it: `held` has its items, and `changes` tells that they changed. */
  talk: Pick<Conversation, "held" | "changes">;
}

/** What `part.ts` of a folder gives. */
export interface TalkModule {
  parts: TalkPart[];
}

/** The parts of the modules that a glob import found, in the order in which each gives them. A part that is
 * not named after its folder, and two of one name, are mistakes of a build. */
export function collectParts(modules: Record<string, TalkModule>): TalkPart[] {
  const names = new Set<string>();
  return Object.entries(modules)
    .sort(([a], [b]) => (a < b ? -1 : 1))
    .flatMap(([path, { parts }]) => {
      const folder = path.split("/").at(-2) ?? "";
      for (const { name } of parts) {
        if (!name.startsWith(`${folder}/`) || name.length === folder.length + 1) throw new Error(`a part of ${path} is named ${name}`);
        if (names.has(name)) throw new Error(`two parts of a conversation are named ${name}`);
        names.add(name);
      }
      return parts;
    });
}

/** Every part that is built. */
export const TALK_PARTS: TalkPart[] = collectParts(import.meta.glob<TalkModule>("../tabs/cockpit/*/talk/part.ts", { eager: true }));
