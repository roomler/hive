<!-- A card as the canvas draws it until the cards of the run and of an agent are built: its title,
which opens it, and its lines of words. -->
<script setup lang="ts">
defineProps<{ title: string; lines: readonly string[]; open: boolean; onOpen: () => void }>();
</script>

<template>
  <div class="named">
    <button type="button" class="title" tabindex="-1" :aria-pressed="open" @click="onOpen">{{ title }}</button>
    <p v-for="line in lines" :key="line">{{ line }}</p>
  </div>
</template>

<style scoped>
.named {
  padding: 0.5rem;
}
.title {
  max-inline-size: 100%;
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
