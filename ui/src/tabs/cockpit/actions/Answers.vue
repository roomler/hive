<!-- The buttons of one item of the inbox, which open it to be answered or put aside (`answering.ts`), and
what became of the last command on it. Every button is named after the item that it acts on. What became
of the command is told to a reader of the screen by the place of the panel that outlives this row
(`Became.vue`), so it is no live region here. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";

import { useShell } from "../../../shell/context.ts";
import { type ItemDeed, itemSaid } from "./answer.ts";
import { answeringOf } from "./answering.ts";
import { commandsOf, wordsOf } from "./commands.ts";
import { leaves } from "./focus.ts";
import { ALARMS, nameOf } from "./steer.ts";

/** The row (`ItemRow`). */
const props = defineProps<{ item: string; id: string | null; name?: string; run?: string; node?: string | null }>();
const shell = useShell();
const commands = commandsOf(shell);
const answering = answeringOf(shell);

const root = ref<HTMLElement | null>(null);
const answer = ref<HTMLButtonElement | null>(null);

const held = computed(() => commands.held.value.get(props.item) ?? null);
const sending = computed(() => held.value?.stand.at === "sending");
/** The number of the item is known once it was read. */
const who = computed(() => itemSaid(props, null, "one"));

let leave: (() => void) | null = null;
onMounted(() => (leave = commands.beside("needs", props.item)));
onBeforeUnmount(() => {
  leaves(root.value);
  leave?.();
});

function open(deed: ItemDeed, event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the dialog gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  answering.open(deed, { ...props });
}

function away(): void {
  answer.value?.focus();
  commands.putAway(props.item);
}
</script>

<template>
  <div ref="root" class="steer answer">
    <button ref="answer" type="button" :aria-label="`Answer ${who}`" :aria-disabled="sending" @click="(event) => open('answer', event)">Answer</button>
    <button type="button" :aria-label="`Put aside ${who}`" :aria-disabled="sending" @click="(event) => open('aside', event)">Put aside</button>
    <template v-if="held !== null">
      <p class="became" :class="{ alarm: ALARMS.includes(held.stand.at) }">{{ wordsOf(held) }}</p>
      <button v-if="held.stand.at !== 'sending'" type="button" :aria-label="`Put away what became of the ${nameOf(held.action, held.who)}`" @click="away">Put away</button>
    </template>
  </div>
</template>
