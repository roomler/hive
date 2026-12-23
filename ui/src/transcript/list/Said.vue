<!-- One text of the conversation, as text alone, in a box that only Hive draws. The text is an agent's, or
what a tool printed, and either may be made to deceive: it is a node of text, in which markup is letters and
a link opens nothing; a character that hides, that steers a terminal or that turns the text around it
stands as its escape (`../model/readable.ts`); it is a paragraph of its own direction; and the box clips
what is drawn over its edge. For a reader of the screen the box is a group that Hive names. White space
stands as it was written. -->
<script setup lang="ts">
import { computed } from "vue";

import { readable } from "../model/readable.ts";
import { type Part, shortOf } from "../model/row.ts";

/** `short`: whether it shows its start alone, where it folds and is long. */
const props = defineProps<{ part: Part; short: boolean }>();

const shown = computed(() => readable((props.short && props.part.folds ? shortOf(props.part.text.text).start : null) ?? props.part.text.text));
</script>

<template>
  <div :class="['text', { mono: part.mono }]" role="group" :aria-label="part.of">
    <p dir="auto">{{ shown }}</p>
  </div>
</template>
