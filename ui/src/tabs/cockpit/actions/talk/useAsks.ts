// The items that a conversation shows, for a component that draws them (`asks.ts`), from the moment at which the
// run of the session is known until the component goes.

import { computed, type ComputedRef, onScopeDispose, shallowRef, watch } from "vue";

import type { InboxItemView } from "../../../../api/generated.ts";
import type { Shell } from "../../../../shell/context.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import { asksOfRun, isOf, type RunAsks } from "./asks.ts";

export function useAsks(shell: Shell, given: () => Pick<TalkGiven, "whose" | "known">): { items: ComputedRef<readonly InboxItemView[]>; unread: ComputedRef<boolean> } {
  const asks = shallowRef<RunAsks | null>(null);
  let leave: (() => void) | null = null;
  watch(
    () => given().known?.session.run ?? null,
    (run) => {
      leave?.();
      asks.value = run === null ? null : asksOfRun(shell, run);
      leave = asks.value?.uses() ?? null;
    },
    { immediate: true },
  );
  onScopeDispose(() => leave?.());
  return {
    items: computed(() => (asks.value?.items.value ?? []).filter((item) => isOf(item, given().whose))),
    unread: computed(() => asks.value?.unread.value === true),
  };
}
