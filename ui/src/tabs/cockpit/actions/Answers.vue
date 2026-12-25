<!-- The buttons of one item of the inbox, which open it to be answered or put aside (`answering.ts`), and
what became of the last command on it. Every button is named after the item that it acts on. What became
of the command is told to a reader of the screen by the place of the panel that outlives this row
(`Became.vue`), so it is no live region here. An item that waits no more has neither button, and what
became of the last command on it stands. The room of the two stays, so that no button of the session under
them moves to where one of them stood. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";

import type { ItemState } from "../../../api/generated.ts";
import { useShell } from "../../../shell/context.ts";
import { type ItemDeed, itemSaid, takesOf } from "./answer.ts";
import { answeringOf } from "./answering.ts";
import { commandsOf, type Place, wordsOf } from "./commands.ts";
import { leaves } from "./focus.ts";
import { ALARMS, nameOf } from "./steer.ts";

/** The row (`ItemRow`), with the state of its item. `place`: where it stands, Needs you unless it says another. */
const props = defineProps<{ place?: Place; item: string; state?: ItemState | null; id: string | null; name?: string; run?: string; node?: string | null }>();
const shell = useShell();
const commands = commandsOf(shell);
const answering = answeringOf(shell);

const root = ref<HTMLElement | null>(null);
const answer = ref<HTMLButtonElement | null>(null);

const held = computed(() => commands.held.value.get(props.item) ?? null);
const sending = computed(() => held.value?.stand.at === "sending");
/** The number of the item is known once it was read. */
const who = computed(() => itemSaid(props, null, "one"));

/** Whether the item takes an answer. Where it does so no more, its buttons leave, and the focus with them. */
const takes = computed(() => takesOf(props.state));
watch(takes, (still) => {
  if (!still) leaves(root.value);
});

let leave: (() => void) | null = null;
onMounted(() => (leave = commands.beside(props.place ?? "needs", props.item)));
onBeforeUnmount(() => {
  leaves(root.value);
  leave?.();
});

function open(deed: ItemDeed, event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the dialog gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  const { state: _, place, ...row } = props;
  answering.open(deed, row, place);
}

/** The focus goes to the answer, or to its place where the item takes none. */
function away(event: Event): void {
  // The button takes the focus first, since a press of the mouse gives it none in WebKit.
  (answer.value ?? (event.currentTarget as HTMLElement)).focus();
  // First the change, so that the focus moves after the drawing that the change asks for.
  commands.putAway(props.item);
  if (answer.value === null) leaves(root.value);
}
</script>

<template>
  <div ref="root" class="steer answer">
    <template v-if="takes">
      <button ref="answer" type="button" :aria-label="`Answer ${who}`" :aria-disabled="sending" @click="(event) => open('answer', event)">Answer</button>
      <button type="button" :aria-label="`Put aside ${who}`" :aria-disabled="sending" @click="(event) => open('aside', event)">Put aside</button>
    </template>
    <template v-else>
      <button type="button" class="gone" disabled>Answer</button>
      <button type="button" class="gone" disabled>Put aside</button>
    </template>
    <template v-if="held !== null">
      <p class="became" :class="{ alarm: ALARMS.includes(held.stand.at) }">{{ wordsOf(held) }}</p>
      <button v-if="held.stand.at !== 'sending'" type="button" :aria-label="`Put away what became of the ${nameOf(held.action, held.who)}`" @click="away">Put away</button>
    </template>
  </div>
</template>

<style>
.steer .gone { visibility: hidden; }
</style>
