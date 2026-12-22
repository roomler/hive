<!-- What a line of a card says with a figure in it, as `tasks 4/6` or `$8.22 +3 unpriced`. On a line
that fits every card it is one text. On a `tight` line, which may be too wide, it is drawn in parts
(`../model/figure.ts`): its words are cut with the mark where there is no room, its figures never, and
its title keeps the whole. The parts are items of the line itself, beside those of its neighbours, so
that the words of the whole line give way before any figure of it does. The line is a flex box that
names the room between its items as `--gap`, which the parts of one text take back: the space between
them is in their text. The words marked `late`, by which a line is read, give way after all others. -->
<script setup lang="ts">
import { computed } from "vue";

import { partsOf } from "../model/figure.ts";

const props = withDefaults(defineProps<{ said: string; tight: boolean; late?: boolean }>(), { late: false });
const parts = computed(() => partsOf(props.said));
</script>

<template>
  <span v-if="!tight">{{ said }}</span>
  <span v-else class="figure" :title="said"><span v-for="(part, place) in parts" :key="place" class="part" :class="{ gives: !part.figure, late: !part.figure && late }">{{ part.text }}</span></span>
</template>

<style scoped>
.figure {
  display: contents;
}
.part {
  flex: none;
  white-space: pre;
}
.part + .part {
  margin-inline-start: calc(-1 * var(--gap));
}
/* The weights are so far apart that what gives way later loses no part of a pixel before. */
.gives {
  flex: 0 10000 auto;
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.late {
  flex-shrink: 1;
}
</style>
