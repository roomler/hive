<!-- Spend: today and the last seven days, by project, tier and role, the most spent first. A cost
that is unknown is said as unpriced requests beside the money, never as nothing. -->
<script setup lang="ts">
import type { CockpitPart } from "../parts.ts";
import type { SpendPanel, SpendRow } from "../model/rows.ts";

defineProps<{ spend: SpendPanel; parts: CockpitPart[] }>();

const groups = (spend: SpendPanel): [string, SpendRow[]][] => [
  ["By project", spend.byProject],
  ["By tier", spend.byTier],
  ["By role", spend.byRole],
];
</script>

<template>
  <section aria-labelledby="spend-title" class="panel spend">
    <h2 id="spend-title">Spend</h2>
    <table>
      <caption class="hidden">Spend today and in the last seven days</caption>
      <thead>
        <tr><td></td><th scope="col">Today</th><th scope="col">7 days</th></tr>
      </thead>
      <tbody>
        <tr><th scope="row">All</th><td>{{ spend.total.today }}</td><td>{{ spend.total.week }}</td></tr>
      </tbody>
      <tbody v-for="[title, rows] in groups(spend)" :key="title">
        <tr><th scope="rowgroup" colspan="3">{{ title }}</th></tr>
        <tr v-if="rows.length === 0"><td colspan="3" class="empty">Nothing spent in these seven days.</td></tr>
        <tr v-for="row in rows" :key="row.key"><th scope="row">{{ row.key }}</th><td>{{ row.today }}</td><td>{{ row.week }}</td></tr>
      </tbody>
    </table>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
  </section>
</template>
