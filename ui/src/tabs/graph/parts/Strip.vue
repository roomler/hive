<!-- The strip of the generations of an agent (`../model/strip.ts`): a bar for the eye, hidden from a
reader, of one segment per generation as wide as its share, the live one marked by its weight, and
beside it the same in words, which a reader hears. The words give way before the segments of the bar
fall under their least width, and the figures among them never (`./Figure.vue`). A segment says its
generation and the cause of its rotation in its title. The class of the live one is `segment-live`,
since the theme's `.live` is the status line of the shell, whose padding and least height would widen
and raise the segment. -->
<script setup lang="ts">
import { AGENT_LINE_HOLDS, tight } from "../model/figure.ts";
import { generationTitle, type Strip } from "../model/strip.ts";
import Figure from "./Figure.vue";

defineProps<{ strip: Strip }>();
</script>

<template>
  <p class="strip">
    <span class="bar" aria-hidden="true">
      <span
        v-for="segment in strip.segments"
        :key="segment.generation"
        class="segment"
        :class="{ 'segment-live': segment.live }"
        :style="{ flexGrow: segment.share }"
        :title="generationTitle(`g${segment.generation}`, segment.rotation)"
      ></span>
    </span>
    <Figure class="said" :said="strip.said" :tight="tight([strip.said], AGENT_LINE_HOLDS)" />
  </p>
</template>

<style scoped>
.strip {
  display: flex;
  align-items: center;
  --gap: 0.5rem;
  gap: var(--gap);
  margin: 0 0 0.125rem;
  white-space: nowrap;
}
.bar {
  display: flex;
  flex: 1 1 auto;
  gap: 1px;
  block-size: 0.375rem;
  min-inline-size: 0;
}
.segment {
  flex-basis: 0;
  min-inline-size: 1px;
  background: var(--muted);
}
.segment-live {
  background: var(--text);
}
.said {
  flex: none;
}
</style>
