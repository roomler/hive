<!-- Needs you: the sessions that wait for the person, in the order of the API, each with what
waiting costs where its cache will go cold. The list numbers them from 1, as the terminal does.
Where the API cut the list, the count says `+` and the foot says that there are more. -->
<script setup lang="ts">
import type { CockpitPart } from "../parts.ts";
import { MORE_NEEDS, type NeedRow } from "../model/rows.ts";

defineProps<{ rows: NeedRow[]; more: boolean; parts: CockpitPart[] }>();
</script>

<template>
  <section aria-labelledby="needs-title" class="panel needs">
    <h2 id="needs-title">Needs you ({{ rows.length }}{{ more ? "+" : "" }})</h2>
    <p v-if="rows.length === 0" class="empty">Nothing needs you.</p>
    <ol v-else>
      <li v-for="row in rows" :key="row.id" :data-id="row.id">
        <span class="who">{{ row.agent }}</span> <span class="name">{{ row.run }}</span> <span class="alarm">{{ row.what }} {{ row.since }}</span>
        <template v-if="row.cache !== null">{{ " " }}<span>{{ row.cache === "cold" ? "cache cold" : `cold in ${row.cache}` }}</span></template>
        <template v-if="row.coldStart !== null">{{ " " }}<span>cold start {{ row.coldStart }}</span></template>
        <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'row'" :id="row.id" /></template>
      </li>
    </ol>
    <p v-if="more" class="more">{{ MORE_NEEDS }}</p>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
  </section>
</template>
