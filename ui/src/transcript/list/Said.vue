<!-- One text of the conversation, as text alone, in a box that only Hive draws. The text is an agent's, or
what a tool printed, and either may be made to deceive: it is a node of text, in which markup is letters and
a link opens nothing; a character that hides, that steers a terminal or that turns the text around it
stands as its escape (`../model/readable.ts`); it is a paragraph of its own direction, and what a program
gave or was given goes from left to right; and the box clips
what is drawn over its edge. For a reader of the screen the box is a group that Hive names. White space
stands as it was written.

What a tool was given stands as its fields (`../model/fields.ts`, `./Fields.vue`): each name in a column of its
own, or in a narrow window over its value, which is set in from it. -->
<script setup lang="ts">
import { computed } from "vue";

import { readable } from "../model/readable.ts";
import { many, type Part } from "../model/row.ts";
import { shortPart, wholePart } from "../model/start.ts";
import Fields from "./Fields.vue";

/** `short`: whether it shows its start alone, where it folds and is long. */
const props = defineProps<{ part: Part; short: boolean }>();

const shows = computed(() => (props.short && props.part.folds ? shortPart(props.part).start : null) ?? wholePart(props.part));
</script>

<template>
  <div :class="['text', { mono: part.mono }]" role="group" :aria-label="part.of">
    <p v-if="shows.fields === null" :dir="part.mono ? 'ltr' : 'auto'">{{ readable(shows.text) }}</p>
    <template v-else>
      <Fields :fields="shows.fields" />
      <span v-if="shows.hidden > 0" class="hint" role="note">{{ many(shows.hidden, "field") }} not shown</span>
    </template>
  </div>
</template>
