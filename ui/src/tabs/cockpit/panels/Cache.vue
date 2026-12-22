<!-- Cache: the live sessions whose cache goes cold first, then those gone cold, and what a cold
start will cost each; and the cache of today at its head. Whether a cache is warm is said in
words, and its style marks it beside them. -->
<script setup lang="ts">
import type { CockpitPart } from "../parts.ts";
import type { CacheRow, TodayCache } from "../model/rows.ts";

defineProps<{ rows: CacheRow[]; today: TodayCache; parts: CockpitPart[] }>();
</script>

<template>
  <section aria-labelledby="cache-title" class="panel cache">
    <h2 id="cache-title">Cache</h2>
    <p class="today">
      <span>today:</span>
      <template v-if="today.hit !== null">{{ " " }}<span>cache hit {{ today.hit }}</span></template> <span>cold starts {{ today.coldStarts }} {{ today.coldStartCost }}</span>
    </p>
    <p v-if="rows.length === 0" class="empty">No live session holds a cache.</p>
    <ol v-else>
      <li v-for="row in rows" :key="row.id" :data-id="row.id" :class="{ warm: row.warm }">
        <span class="who">{{ row.agent }}</span> <span class="name">{{ row.run }}</span> <span class="state">{{ row.warm ? `cold in ${row.state}` : "cold" }}</span> <span>lifetime {{ row.lifetime }}</span> <span>cold start {{ row.coldStart }}</span>
        <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'row'" :id="row.id" /></template>
      </li>
    </ol>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
  </section>
</template>
