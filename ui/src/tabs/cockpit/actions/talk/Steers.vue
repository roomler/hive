<!-- Interrupt and stop of the session, beside the button that sends a prompt. An interrupt asks nothing before it:
the person has the turn in sight that it ends. A stop cannot be undone, so it opens the question of the page
(`Dialogs.vue`). The two keep their place in every state of the session, and the one that would do nothing now waits:
an interrupt where no turn runs, and both while a command of the session is on its way. What became of a command is
said over the field (`Field.vue`). -->
<script setup lang="ts">
import { computed } from "vue";

import type { Press } from "../../../../api/press.ts";
import { useShell } from "../../../../shell/context.ts";
import Send from "../../../../shell/send/Send.vue";
import type { Known } from "../../../../transcript/now/follow.ts";
import { commandsOf } from "../commands.ts";
import { questionOf } from "../question.ts";
import { type Row, whoSaid } from "../steer.ts";
import { rowOf } from "./row.ts";
import { inTurn } from "./takes.ts";

/** `busy`: whether a command of the session is on its way. */
const props = defineProps<{ known: Known; busy: boolean }>();
const shell = useShell();
const commands = commandsOf(shell);
const question = questionOf(shell);

const row = computed<Row>(() => rowOf(props.known));
const who = computed(() => whoSaid(row.value, "one"));
const turn = computed(() => inTurn(props.known.session));

const interrupt = (press: Press): void => void commands.send(press, { action: "interrupt", on: row.value.id }, { who: who.value, panel: "conversation" });
function stop(event: Event): void {
  if (props.busy) return;
  // A press of the mouse gives a button no focus in WebKit, and the question gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  question.ask("stop", row.value, "conversation");
}
</script>

<template>
  <span class="steers">
    <Send data-does="interrupt" :about="`the interrupt of ${who}`" :aria-label="`Interrupt ${who}`" :waits="!turn || busy" @send="interrupt">Interrupt</Send>
    <button type="button" :aria-label="`Stop ${who}`" :aria-disabled="busy" @click="stop">Stop</button>
  </span>
</template>

<style>
.steers { display: inline-flex; flex-wrap: wrap; gap: 0.25em 0.5em; }
</style>
