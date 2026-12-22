<!-- Limits: each account's windows, whole whatever the choice of projects, with the burn rate, the
reset and when the window is used up, a forecast or a fact, and the share of the chosen projects
beside what the account spent today. A level is said in words beside its bar, never by the
colour alone. -->
<script setup lang="ts">
import type { CockpitPart } from "../parts.ts";
import type { AccountRow, Level } from "../model/rows.ts";

defineProps<{ accounts: AccountRow[]; parts: CockpitPart[] }>();

/** The words of a level beside its bar. */
const LEVELS: Record<Level, string> = { room: "", near: "near the limit", at: "at the limit" };
</script>

<template>
  <section aria-labelledby="limits-title" class="panel limits">
    <h2 id="limits-title">Limits</h2>
    <p v-if="accounts.length === 0" class="empty">No account is known yet.</p>
    <div v-for="account in accounts" :key="account.id" :data-id="account.id" class="account">
      <h3>{{ account.order === null ? "" : `${account.order}. ` }}{{ account.name }}</h3>
      <p>
        <span>today {{ account.today }}</span>
        <template v-if="account.chosen !== null">{{ " " }}<span>chosen projects {{ account.chosen }}</span></template>
        <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'row'" :id="account.id" /></template>
      </p>
      <p v-if="account.windows.length === 0" class="empty">No limit read yet.</p>
      <dl v-else>
        <template v-for="(window, at) in account.windows" :key="at">
          <dt>{{ window.label }}</dt>
          <dd :class="window.level">
            <meter min="0" max="1000000" low="750001" high="950001" optimum="0" :value="window.used" :aria-label="`${window.label} used`">{{ window.percent }}</meter> <span>{{ window.percent }}</span>
            <template v-if="window.level !== 'room'">{{ " " }}<span class="level">{{ LEVELS[window.level] }}</span></template> <span>{{ window.burn }}</span> <span>{{ window.reset }}</span>
            <template v-if="window.usedUp !== null">{{ " " }}<span class="level">{{ window.usedUp }}</span></template>
          </dd>
        </template>
      </dl>
    </div>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
  </section>
</template>
