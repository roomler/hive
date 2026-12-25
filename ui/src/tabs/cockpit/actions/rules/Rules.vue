<!-- The standing rules at the foot of Needs you: whether any wait for the person's yes, the button that opens
them (`List.vue`), and what became of the last yes. Where no file declares a rule there is nothing here. -->
<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount, onMounted } from "vue";

import { useShell } from "../../../../shell/context.ts";
import { confirmingOf, NOT_YET } from "./confirming.ts";
import { UNSENT } from "./says.ts";

/** It is loaded as the person opens the rules, so that the Cockpit shows without it. */
const List = defineAsyncComponent(() => import("./List.vue"));

const confirming = confirmingOf(useShell());
const { now, open, became, over } = confirming;
onMounted(() => confirming.begins());
onBeforeUnmount(() => confirming.ends());

const shown = computed(() => (now.value.at === "read" ? now.value.shown : null));
const none = computed(() => shown.value?.why === UNSENT.nothing);
/** What the line says of the rules as they stand. */
const says = computed(() => {
  if (now.value.at === "not_yet") return NOT_YET;
  if (now.value.at === "failed") return `${now.value.why} The page asks for them again.`;
  return shown.value?.foot ?? "";
});

function opens(event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the dialog gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  confirming.read();
}
</script>

<template>
  <div class="standing" :hidden="says === '' && became === null" :aria-busy="now.at === 'reading'">
    <p v-if="says !== ''" :class="{ alarm: now.at === 'failed' }">{{ says }}</p>
    <button v-if="shown !== null && !none" type="button" :aria-disabled="became?.at === 'sending'" @click="opens">Read the standing rules</button>
    <p role="status" :class="{ alarm: became?.at === 'wrong' }">{{ became?.words }}</p>
    <List v-if="open !== null" :shown="open" :over="over" :waits="confirming.waits()" @close="confirming.close()" @anew="confirming.read()" @confirm="(press) => void confirming.confirm(press)" />
  </div>
</template>

<style>
.standing { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.25em 0.75em; margin: 0.5em 0; overflow-wrap: anywhere; }
.standing[hidden] { display: none; }
.standing > p { margin: 0; }
</style>
