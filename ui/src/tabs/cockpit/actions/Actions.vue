<!-- Stop and pause of one session, given its id and the words by which its row names it (`Steer.vue`). A
row of Needs you with no session that lives, as a plan that waits or a failure, has no such action (`Needs.vue`
draws them beside those of its item). The panel gives a part of its own to each session, so these stand for
one session as long as they stand. -->
<script setup lang="ts">
import Steer from "./Steer.vue";

/** `item`: the item of the inbox of the row, which these actions do not touch. Needs you gives it, and
 * no number. */
defineProps<{ id: string | null; number?: number; name?: string; run?: string; node?: string | null; item?: string | null }>();
</script>

<template>
  <Steer v-if="id !== null" :id="id" :number="number" :name="name" :run="run" :node="node" />
  <div v-else hidden />
</template>
