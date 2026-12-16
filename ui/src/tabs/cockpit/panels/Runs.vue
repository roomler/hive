<!-- Runs: each run with its tree of agents, the card numbers and the durations: the live runs,
newest first, the quiet ones after those that run, then those that ended today. A run that ended shows its row, and its tree once the
person opens it with its button. Where a run stands is said in words, and its style marks it
beside them. Where the API cut a list of runs, the foot says that there are more live runs, or
that more runs ended today than are shown, and the count of live runs says `+`. A quiet run, every
session of which ended, is counted apart and says when it went quiet, when it closes and the time
left to its close. Where the list of
the runs that ended today was cut, a panel with no run says only that none is live. -->
<script setup lang="ts">
import { computed } from "vue";

import type { CockpitPart } from "../parts.ts";
import { endedSaid } from "../model/page.ts";
import { MORE_LIVE, type More, type RunBlock } from "../model/rows.ts";

const props = defineProps<{ runs: RunBlock[]; live: number; quiet: number; more: More; parts: CockpitPart[] }>();
const emit = defineEmits<{ open: [run: string] }>();

/** What the panel says of the runs that ended today beside its rows. */
const ended = computed(() => endedSaid(props.runs.length, props.more.ended));
</script>

<template>
  <section aria-labelledby="runs-title" class="panel runs">
    <h2 id="runs-title">Runs ({{ live }}{{ more.live ? "+" : "" }} live{{ quiet > 0 ? `, ${quiet} quiet` : "" }})</h2>
    <p v-if="ended.empty !== null" class="empty">{{ ended.empty }}</p>
    <article v-for="run in runs" :key="run.id" :data-id="run.id" :class="['run', run.tone]">
      <h3>
        <button v-if="run.agents === null" type="button" aria-expanded="false" @click="emit('open', run.id)">{{ run.name }}</button>
        <template v-else>{{ run.name }}</template>
      </h3>
      <p class="figures">
        <span>{{ run.project }}</span> <span>{{ run.duration }}</span> <span>agent time {{ run.agentTime }}</span> <span>{{ run.cost }}</span>
        <template v-if="run.tasks !== null">{{ " " }}<span>tasks {{ run.tasks }}</span></template> <span class="state">{{ run.state }}<template v-if="run.closesIn !== null">, in {{ run.closesIn }}</template></span>
        <template v-for="part in parts" :key="part.name"><component :is="part.component" v-if="part.place === 'row'" :id="run.id" /></template>
      </p>
      <table v-if="run.agents !== null && run.agents.length > 0">
        <caption class="hidden">The agents of {{ run.name }}, in the order of its tree</caption>
        <thead>
          <tr>
            <th scope="col">#</th>
            <th scope="col">Agent</th>
            <th scope="col">Harness</th>
            <th scope="col">Tier</th>
            <th scope="col">Account</th>
            <th scope="col">Node</th>
            <th scope="col">Gen</th>
            <th scope="col">Time</th>
            <th scope="col">Cache</th>
            <th scope="col">Context</th>
            <th scope="col">State</th>
            <th scope="col">Requests</th>
            <th scope="col">Cost</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="agent in run.agents" :key="agent.id" :data-id="agent.id" :data-level="agent.level" v-bind="agent.waiting ? { class: 'waiting' } : agent.dim ? { class: 'dim' } : {}">
            <td>{{ agent.number }}</td>
            <th scope="row"><span class="branch" aria-hidden="true">{{ agent.branch }}</span>{{ agent.name }}</th>
            <td>{{ agent.harness }}</td>
            <td>{{ agent.tier }}</td>
            <td>{{ agent.account }}</td>
            <td>{{ agent.node }}</td>
            <td>{{ agent.generation }}</td>
            <td>{{ agent.duration }}</td>
            <td>{{ agent.cache }}</td>
            <td>{{ agent.context }}</td>
            <td class="state">{{ agent.state }}</td>
            <td>{{ agent.requests }}</td>
            <td>{{ agent.cost }}</td>
          </tr>
        </tbody>
      </table>
      <p v-else-if="run.agents !== null" class="empty">No agent has started in this run yet.</p>
    </article>
    <p v-if="more.live" class="more">{{ MORE_LIVE }}</p>
    <p v-if="ended.foot !== null" class="more">{{ ended.foot }}</p>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" v-if="part.place === 'foot'" /></template>
  </section>
</template>
