<!-- The buttons of a session, which ask (`question.ts`), and what became of the last command on it. The end
of the session's id stands before the buttons, so that the person finds the row that a question or an
outcome names. Every button is named after the session that it acts on. What became of the command is
told to a reader of the screen by the place of the panel that outlives this row (`Became.vue`), so it is
no live region here. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";

import { useShell } from "../../../shell/context.ts";
import { commandsOf } from "./commands.ts";
import { leaves } from "./focus.ts";
import { questionOf } from "./question.ts";
import { type Action, ALARMS, saidOf, shortOf, whoSaid } from "./steer.ts";

/** The row (`Row`). Needs you gives no number. */
const props = defineProps<{ id: string; number?: number; name?: string; run?: string; node?: string | null }>();
const shell = useShell();
const commands = commandsOf(shell);
const question = questionOf(shell);
const panel = props.number === undefined ? "needs" : "runs";

const root = ref<HTMLElement | null>(null);
const stop = ref<HTMLButtonElement | null>(null);

const last = computed(() => commands.held.value.get(props.id));
/** What became of the last command, where it was asked for in this panel. */
const held = computed(() => (last.value?.panel === panel ? last.value : null));
/** Whether one is on its way, from here or from another panel. The buttons are off meanwhile, and the row
 * says why in either panel. */
const sending = computed(() => last.value?.stand.at === "sending");
const who = computed(() => whoSaid(props, "one"));

let leave: (() => void) | null = null;
onMounted(() => (leave = commands.beside(panel, props.id)));
onBeforeUnmount(() => {
  leaves(root.value);
  leave?.();
});

function ask(action: Action, event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the question gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  question.ask(action, { ...props }, panel);
}

function away(): void {
  stop.value?.focus();
  commands.putAway(props.id);
}
</script>

<template>
  <div ref="root" class="steer">
    <span class="id">session {{ shortOf(id) }}</span>
    <button ref="stop" type="button" :aria-label="`Stop ${who}`" :aria-disabled="sending" @click="(event) => ask('stop', event)">Stop</button>
    <button type="button" :aria-label="`Pause ${who}`" :aria-disabled="sending" @click="(event) => ask('pause', event)">Pause</button>
    <template v-if="held !== null">
      <p class="became" :class="{ alarm: ALARMS.includes(held.stand.at) }">{{ saidOf(held.action, held.stand) }}</p>
      <button v-if="held.stand.at !== 'sending'" type="button" :aria-label="`Put away what became of the ${held.action} of ${who}`" @click="away">Put away</button>
    </template>
    <p v-else-if="last !== undefined && sending" class="became">{{ saidOf(last.action, last.stand) }}</p>
  </div>
</template>

<style>
.steer { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25em 0.5em; margin: 0.25em 0; }
.steer .became { flex-basis: 100%; }
.steer .id { color: var(--muted); white-space: nowrap; }
.steer [aria-disabled="true"] { cursor: default; color: var(--muted); }
</style>
