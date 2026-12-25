<!-- What became of the commands asked for in a panel, at its foot: it outlives the rows, since a stop
that works takes the row away, and so does an answer. It tells a reader of the screen each change, and
shows a command that no row of the panel shows any more, with what it was for, until the person puts it
away or asks another of that session or item. The question of the page (`Ask.vue`) stands here too,
where a row of this panel asked it, and in Needs you the item that the person answers (`Item.vue`). -->
<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount } from "vue";

import { useShell } from "../../../shell/context.ts";
import type { PanelName } from "../parts.ts";
import { answeringOf } from "./answering.ts";
import Ask from "./Ask.vue";
import { commandsOf, wordsOf } from "./commands.ts";
import { leaves } from "./focus.ts";
import { questionOf } from "./question.ts";
import { ALARMS, nameOf, titleOf } from "./steer.ts";

/** It is loaded as the person opens the first item, so that the Cockpit shows without it. */
const Item = defineAsyncComponent(() => import("./Item.vue"));

const props = defineProps<{ panel: PanelName }>();
const shell = useShell();
const commands = commandsOf(shell);
const question = questionOf(shell);
const asked = computed(() => (question.asked.value?.panel === props.panel ? question.asked.value : null));
const answering = answeringOf(shell);
/** Every item of the Cockpit stands in Needs you. */
const item = computed(() => (answering.asked.value?.place === props.panel ? answering.asked.value : null));
const alone = computed(() => commands.alone(props.panel));
const news = computed(() => (commands.news.value?.panel === props.panel ? commands.news.value.text : ""));

// The person left the page, and nothing asks behind it.
onBeforeUnmount(() => {
  if (asked.value !== null) question.keep();
  if (item.value !== null) answering.close();
});

/** Takes what a button is about off the page. The button takes the focus first: a press of the mouse
 * gives it none in WebKit, and the focus then goes to its place. */
function away(event: Event, change: () => void): void {
  const button = event.currentTarget as HTMLElement;
  button.focus();
  // First the change, so that the focus moves after the drawing that the change asks for.
  change();
  leaves(button.parentElement);
}
</script>

<template>
  <div class="became-of">
    <p class="hidden" role="status">{{ news }}</p>
    <ul v-if="alone.length > 0" aria-label="What became of what you asked for">
      <li v-for="[on, held] in alone" :key="on" :data-on="on">
        <p :class="{ alarm: ALARMS.includes(held.stand.at) }">{{ titleOf(held.action) }} <bdi>{{ held.who }}</bdi>: {{ wordsOf(held) }}</p>
        <button v-if="held.stand.at !== 'sending'" type="button" :aria-label="`Put away what became of the ${nameOf(held.action, held.who)}`" @click="(event) => away(event, () => commands.putAway(on))">Put away</button>
      </li>
    </ul>
    <Ask v-if="asked !== null" :asked="asked" :where="question.where.value" :waits="question.waits()" @keep="question.keep()" @confirm="(press) => question.confirm(press)" />
    <Item
      v-if="item !== null"
      :asked="item"
      :stand="answering.stand.value"
      :where="answering.where.value"
      :waits="answering.waits()"
      :draft="answering.draft()"
      @draft="(text) => answering.writes(text)"
      @close="answering.close()"
      @answer="(press, choice) => answering.answer(press, choice)"
      @aside="(press, minutes) => answering.aside(press, minutes)"
    />
  </div>
</template>

<style>
.became-of ul { list-style: none; margin: 0.5em 0; padding: 0; }
.became-of li { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.25em 0.75em; overflow-wrap: anywhere; }
</style>
