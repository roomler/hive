<!-- The question of the page (`question.ts`), as a dialog over it. It stands outside every list, so that no
move, change or leaving of a row touches it, and its place depends on nothing beside it, so that no
figure that grows moves its answer from under the pointer. It gives each name a line of its own behind
its label, so that no name of an agent or a run reads as words of Hive's. It takes the focus to its
words, on which no key does anything, so that a key which is held down on the button that asked neither
answers it nor closes it, and gives the focus back to that button, or to the heading of the panel where
that went. Its answer is the one control that sends a command (`Send`), which takes no press that began
before the question stood. Where the answer waits, the reason stands before it, on a line that is
always there. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useId, watch } from "vue";

import type { Press } from "../../../api/press.ts";
import Send from "../../../shell/send/Send.vue";
import { back } from "./focus.ts";
import type { Asked } from "./question.ts";
import { aboutOf, namesOf, questionOf, type Where, whoSaid } from "./steer.ts";

/** `where`: what the page knows of the session's node. `waits`: why the answer waits, or `null`. */
const props = defineProps<{ asked: Asked; where: Where; waits: string | null }>();
const emit = defineEmits<{ keep: []; confirm: [press: Press] }>();

const dialog = ref<HTMLDialogElement | null>(null);
const words = ref<HTMLElement | null>(null);
const id = useId();

const stops = computed(() => props.asked.action === "stop");
const names = computed(() => namesOf(props.asked.row, props.where));
const name = computed(() => `${stops.value ? "Stop" : "Pause"} ${whoSaid(props.asked.row, props.where)}?`);

let opener: Element | null = null;
function opens(): void {
  if (dialog.value?.open === false) {
    opener = document.activeElement;
    dialog.value.showModal();
  }
  words.value?.focus();
}
onMounted(opens);
watch(() => props.asked, opens, { flush: "post" });
onBeforeUnmount(() => back(opener, dialog.value));

/** The engine closed the dialog by itself, as on a second Escape. */
function closed(event: Event): void {
  if (event.target === dialog.value) emit("keep");
}
</script>

<template>
  <dialog ref="dialog" class="asks" :aria-label="name" :aria-describedby="`${id} ${id}-names`" @cancel.prevent="emit('keep')" @close="closed">
    <p :id="id" ref="words" tabindex="-1">{{ questionOf(asked.action) }}</p>
    <dl :id="`${id}-names`"><div v-for="[label, of] in names" :key="label"><dt>{{ label }}</dt><dd><bdi>{{ of }}</bdi></dd></div></dl>
    <p class="why" role="status">{{ waits }}</p>
    <button type="button" @click="emit('keep')">Leave it</button>
    <Send :about="aboutOf(asked.action, names)" :waits="waits !== null" :class="{ alarm: stops }" @send="(press) => emit('confirm', press)">{{ stops ? "Stop it" : "Pause it" }}</Send>
  </dialog>
</template>

<style>
/* Its place is counted from the top and its width from the window alone, so that nothing that is said
 * in it, or beside it, moves its buttons. */
.asks { box-sizing: border-box; width: min(34em, calc(100vw - 2em)); max-height: 80vh; margin: 10vh auto auto; padding: 1em; overflow-y: auto; color: var(--text); background: var(--raised); border: 1px solid var(--line); border-radius: 4px; text-align: left; white-space: normal; overflow-wrap: anywhere; }
.asks::backdrop { background: rgb(0 0 0 / 0.45); }
.asks[open] { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 0.25em 0.5em; }
.asks p { flex-basis: 100%; margin: 0 0 0.5em; }
.asks .why { min-height: 3em; margin: 0; }
.cockpit .asks dl { display: block; flex-basis: 100%; margin: 0 0 0.5em; }
.asks dl > div { display: flex; gap: 0.5em; }
.asks dt { flex: 0 0 4em; color: var(--muted); }
.asks dd { min-width: 0; margin: 0; }
.asks [aria-disabled="true"] { cursor: default; color: var(--muted); }
</style>
