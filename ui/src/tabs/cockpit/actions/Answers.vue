<!-- The buttons of one item of the inbox, which open it to be answered or put aside (`answering.ts`), and
what became of the last command on it. Every button is named after the item that it acts on. What became
of the command is told to a reader of the screen by the place of the panel that outlives this row
(`Became.vue`), so it is no live region here. An answered item has them while its session may wait still.
One that waits no more has neither, and what became of the last command on it stands. The room of the two
stays, so that no button of the session under them moves to where one of them stood. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";

import type { ItemState } from "../../../api/generated.ts";
import { useShell } from "../../../shell/context.ts";
import { takesAnswer, type WentWord } from "../model/went.ts";
import { type ItemDeed, itemSaid } from "./answer.ts";
import { answeringOf } from "./answering.ts";
import { commandsOf, isOver, type Place, wordsOf } from "./commands.ts";
import { leaves } from "./focus.ts";
import { ALARMS, nameOf } from "./steer.ts";

/** The row (`ItemRow`), with the state of its item and how far its answer came. `place`: where it stands,
 * Needs you unless it says another. */
const props = defineProps<{ place?: Place; item: string; state?: ItemState | null; went?: WentWord | null; id: string | null; name?: string; run?: string; node?: string | null }>();
const shell = useShell();
const commands = commandsOf(shell);
const answering = answeringOf(shell);

const root = ref<HTMLElement | null>(null);
const answer = ref<HTMLButtonElement | null>(null);

const became = computed(() => commands.ofItem(props.item));
const sending = computed(() => commands.held.value.get(props.item)?.stand.at === "sending");
/** The number of the item is known once it was read. */
const who = computed(() => itemSaid(props, null, "one"));

/** Whether the item takes an answer. Where it does so no more, its buttons leave, and the focus with them. */
const takes = computed(() => takesAnswer(props.state, props.went));
watch(takes, (still) => {
  if (!still) leaves(root.value);
});
// How far an answer came changes with no event, so the row tells the item that is open where it says something new.
watch([() => props.state, () => props.went], () => answering.hears(props.item));

let leave: (() => void) | null = null;
onMounted(() => (leave = commands.beside(props.place ?? "needs", props.item)));
onBeforeUnmount(() => {
  leaves(root.value);
  leave?.();
  answering.hears(props.item);
});

function open(deed: ItemDeed, event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the dialog gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  const { state: _, went: __, place, ...row } = props;
  answering.open(deed, row, place);
}

/** The focus goes to the answer, or to its place where the item takes none. */
function away(event: Event, on: string): void {
  // The button takes the focus first, since a press of the mouse gives it none in WebKit.
  (answer.value ?? (event.currentTarget as HTMLElement)).focus();
  // First the change, so that the focus moves after the drawing that the change asks for.
  commands.putAway(on);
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
    <template v-for="[on, held] in became" :key="on">
      <p class="became" :class="{ alarm: ALARMS.includes(held.stand.at) }">{{ wordsOf(held) }}</p>
      <button v-if="isOver(held)" type="button" :aria-label="`Put away what became of the ${nameOf(held.action, held.who)}`" @click="(event) => away(event, on)">Put away</button>
    </template>
  </div>
</template>

<style>
.steer .gone { visibility: hidden; }
</style>
