<!-- Find in a run (`../model/find.ts`): a field of text, the count of the cards it matched, which a
reader hears as it changes, and a button that goes to the next match, which Enter in the field
presses too, since the field stands in a form. No key of its own is handled. -->
<script setup lang="ts">
import type { Found } from "../model/find.ts";

defineProps<{ text: string; found: Found }>();
const emit = defineEmits<{ text: [text: string]; next: [] }>();
</script>

<template>
  <form class="find" role="search" @submit.prevent="emit('next')">
    <label>
      Find
      <input type="search" :value="text" @input="emit('text', ($event.target as HTMLInputElement).value)" />
    </label>
    <span class="said" aria-live="polite">{{ found.said }}</span>
    <button type="submit" :disabled="found.cards.length === 0">Next</button>
  </form>
</template>

<style scoped>
.find {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin: 0 0 0.5rem;
}
.said {
  color: var(--muted);
}
</style>
