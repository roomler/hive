// Who started the session of a conversation, for the field of a prompt (`takes.ts`). It is read from the start of
// the log of the session, once, and only where Hive observed the placement: one that Hive chose is of a launch.

import { onScopeDispose, type ShallowRef, shallowRef, watch } from "vue";

import type { Shell } from "../../../../shell/context.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import { inTime } from "../follow.ts";
import { FIRST_EVENTS, mayBeByHand, type StartedBy, startedBy } from "./takes.ts";

/** What the page knows of the start of the session, as it comes: who started it, or `null` where the page does not
 * know, and `undefined` while it asks. */
export function useStartedBy(shell: Pick<Shell, "api" | "clock">, given: () => TalkGiven): ShallowRef<StartedBy | null | undefined> {
  const by = shallowRef<StartedBy | null | undefined>(undefined);
  let over = false;
  let asked = false;
  onScopeDispose(() => (over = true));
  watch(
    () => given().known?.session ?? null,
    async (view) => {
      if (view === null || by.value !== undefined || asked) return;
      if (!mayBeByHand(view)) {
        by.value = "hive";
        return;
      }
      asked = true;
      let said: StartedBy | null = null;
      try {
        said = startedBy(await inTime(shell.clock, shell.api.get("events.list", { query: { session: view.session.id, limit: FIRST_EVENTS } })));
      } catch {
        // The daemon says it with the refusal of the first prompt.
      }
      if (!over) by.value = said;
    },
    { immediate: true },
  );
  return by;
}
