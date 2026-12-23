<!-- One item of the conversation: Hive's words about it, who said it and when, and its texts, each in a
box of its own (`./Said.vue`). The words of Hive hold nothing of what the file holds (`../model/row.ts`).
A long text that folds shows its start, and the button beside who said it says how long it is, opens it
and folds it again. The words of Hive stay at the top of the window while a long text is read, so the page
always says whose words are in sight, and the button is at hand. Whether the item is open is the list's, so
that it stays so while its row is not drawn. -->
<script setup lang="ts">
import { computed } from "vue";

import type { Shown, TranscriptItem } from "../../api/generated.ts";
import { dayOf, head, timeOfDay } from "../../shell/words.ts";
import { bytesOf, many, rowOf } from "../model/row.ts";
import { shortPart } from "../model/start.ts";
import Said from "./Said.vue";

/** `tool`: the name of the tool whose result it is, where its call is held. `place`: its place among the
 * items held, from 1. `today`: the day that the page shows. */
const props = defineProps<{ item: TranscriptItem; tool: Shown | null; place: number; open: boolean; zone: string; today: string }>();
const emit = defineEmits<{ toggle: [] }>();

const row = computed(() => rowOf(props.item, props.tool));
/** The time of day, with the day where it is not today. */
const when = computed(() => {
  if (props.item.at == null) return null;
  const at = Date.parse(props.item.at);
  return dayOf(at, props.zone) === props.today ? timeOfDay(at, props.zone) : head(at, props.zone);
});
/** What the button opens, and how long it is, or `null` where every text is short. */
const long = computed(() => {
  for (const part of [...row.value.parts, ...(row.value.name === null ? [] : [row.value.name])]) {
    const { start, lines } = shortPart(part);
    if (part.folds && start !== null) return `${part.of}: ${many(lines, "line")}, ${many(bytesOf(part.text.text), "byte")}`;
  }
  return null;
});
const id = computed(() => `item-${props.item.id}`);
</script>

<template>
  <article :class="['row', row.tone]" :data-item="item.id" :aria-labelledby="id" :aria-posinset="place" aria-setsize="-1">
    <header class="by">
      <p :id="id">
        <span class="who">{{ row.who }}</span>
        <template v-if="when !== null">{{ " " }}<time :datetime="item.at ?? undefined">{{ when }}</time></template>
      </p>
      <button v-if="long !== null" type="button" :aria-expanded="open" @click="emit('toggle')">{{ open ? "Show less of" : "Show all of" }} {{ long }}</button>
    </header>
    <Said v-if="row.name !== null" class="name" :part="row.name" :short="!open" />
    <Said v-for="part in row.parts" :key="part.of" :part="part" :short="!open" />
    <p v-for="note in row.notes" :key="note" class="note">{{ note }}</p>
  </article>
</template>
