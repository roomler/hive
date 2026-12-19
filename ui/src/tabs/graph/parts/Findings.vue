<!-- The findings of one card, each its detector's sentence over a line of what it is about, its
numbers and what it rests on, newest first, every word `../model/findings.ts`'s. The findings whose
detector is not shown stand apart in a disclosure that the person opens, as `hive detect --all`
shows them, so that a card shows what the ratings of the home show and hides nothing. -->
<script setup lang="ts">
import { computed } from "vue";

import { count } from "../model/card.ts";
import type { FindingWords } from "../model/findings.ts";

const props = defineProps<{ findings: readonly FindingWords[]; more: boolean }>();

const shown = computed(() => props.findings.filter((one) => one.shown));
const hidden = computed(() => props.findings.filter((one) => !one.shown));
</script>

<template>
  <section class="findings" aria-label="Findings">
    <ul v-if="shown.length > 0">
      <li v-for="finding in shown" :key="finding.id" :data-id="finding.id">
        <p class="statement">{{ finding.statement }}</p>
        <p class="line">
          <span class="word">{{ finding.about }}</span>
          <span v-if="finding.subject !== null" class="word" :title="finding.subject">{{ finding.subject }}</span>
          <span v-for="(number, place) in finding.numbers" :key="place" class="figure">{{ number }}</span>
          <span v-if="finding.restsOn !== ''">{{ finding.restsOn }}</span>
        </p>
      </li>
    </ul>
    <p v-else class="empty">No finding is shown for this card.</p>
    <details v-if="hidden.length > 0">
      <summary>{{ count(hidden.length, "finding") }} of detectors that are not shown</summary>
      <ul>
        <li v-for="finding in hidden" :key="finding.id" :data-id="finding.id">
          <p class="statement">{{ finding.statement }}</p>
          <p class="line">
            <span class="word">{{ finding.about }}</span>
            <span v-if="finding.subject !== null" class="word" :title="finding.subject">{{ finding.subject }}</span>
            <span v-for="(number, place) in finding.numbers" :key="place" class="figure">{{ number }}</span>
            <span v-if="finding.restsOn !== ''">{{ finding.restsOn }}</span>
          </p>
        </li>
      </ul>
    </details>
    <p v-if="more" class="more">More findings are about this run than the page asked.</p>
  </section>
</template>

<style scoped>
.findings ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.findings li + li {
  margin-block-start: 0.5rem;
}
.statement {
  margin: 0;
}
.line {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.75rem;
  margin: 0;
  color: var(--muted);
}
.word {
  overflow: hidden;
  max-inline-size: 100%;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.figure {
  flex: none;
  font-variant-numeric: tabular-nums;
}
</style>
