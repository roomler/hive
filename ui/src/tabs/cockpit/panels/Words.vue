<!-- One text of an agent, as text alone, in a box that only Hive draws: nothing in the words begins a
line outside it, and nothing of Hive's is written in it. For a reader of the screen the box is a group
that Hive names, by what the text is. White space stands as it was written. The box has a bounded
height and clips what is drawn over its edge.

Each line of the text has a mark in a gutter beside it, and a row that goes on with the line above it,
as the browser breaks it, has none, so that a long command never looks like two. The style draws the
mark and the gutter over the text, which reaches neither. The mark is no part of the text: a copy of
it holds none, and a reader of the screen hears `new line` in its place, but for the first line.

What Hive says of the text stands under the box: that the API cut it, and that a part of it is out of
sight, where the box then takes the focus, so that the keys scroll it. Whether one is out of sight is
measured on the box and the text themselves, whose sizes change with the window, the fonts and the
words, and is said as well where it was not measured. -->
<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";

import { cutHere, GOES_ON, MAY_GO_ON, type Text } from "../model/rows.ts";

/** `of`: what the text is, as `the question` or `option 1`. */
defineProps<{ text: Text; of: string }>();

const box = ref<HTMLElement | null>(null);
const inner = ref<HTMLElement | null>(null);
/** Whether a part is out of sight, or `null` where it was not measured. */
const hides = ref<boolean | null>(null);

let observer: ResizeObserver | null = null;
onMounted(() => {
  const [outer, text] = [box.value, inner.value];
  if (outer === null || text === null) return;
  const measure = (): void => {
    hides.value = outer.scrollHeight > outer.clientHeight + 1 || outer.scrollWidth > outer.clientWidth + 1;
  };
  measure();
  observer = new ResizeObserver(measure);
  observer.observe(outer);
  observer.observe(text);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
  <div class="box">
    <div ref="box" class="words" role="group" :aria-label="`The agent's words: ${of}`" :tabindex="hides === false ? undefined : 0"><p ref="inner" dir="auto"><template v-for="(line, at) in text.words.split('\n')" :key="at">{{ at > 0 ? "\n" : "" }}<i class="line" />{{ line }}</template></p></div>
    <p v-if="text.cut" class="cut">{{ cutHere(of) }}</p>
    <p v-if="hides !== false" class="rest">{{ hides ? GOES_ON : MAY_GO_ON }}</p>
  </div>
</template>
