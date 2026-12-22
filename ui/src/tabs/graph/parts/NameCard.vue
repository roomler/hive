<!-- The card of another kind (`../kinds.ts`): its first word as its title, which opens it, and under
it the kind's own component with `{ card }`, or, where the kind gives none, its other words as its
lines. A title or a line cut for room keeps its whole in its `title`. -->
<script setup lang="ts">
import type { Component } from "vue";

import type { OtherCard } from "../kinds.ts";

withDefaults(
  defineProps<{ title: string; lines: readonly string[]; body?: Component | null; card?: OtherCard | null; open: boolean; onOpen: () => void }>(),
  { body: null, card: null },
);
</script>

<template>
  <div class="named">
    <button type="button" class="opener" tabindex="-1" :aria-pressed="open" :title="title" @click="onOpen">{{ title }}</button>
    <component :is="body" v-if="body !== null && card !== null" :card="card" />
    <template v-else>
      <p v-for="(line, place) in lines" :key="place" :title="line">{{ line }}</p>
    </template>
  </div>
</template>

<style scoped>
.named {
  padding: 0.5rem;
}
.opener {
  max-inline-size: calc(100% - var(--fold-room, 0px));
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
}
p {
  margin: 0.25rem 0 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
