<!-- The timeline of the sessions of one agent (`../model/inside.ts`): a drawing for the eye alone,
one bar for each session with the cause of the rotation that started it and a mark at each
compaction, and beside it a table of the generations and a list of the compactions, which say the
same to a reader and hold the figures. Where the daemon serves conversations, each session of the table
has the link to its own. The class of a live bar is `bar-live`, since the theme's
`.live` is the status line of the shell. -->
<script setup lang="ts">
import { computed } from "vue";

import { useViews } from "../../../shell/views.ts";
import Door from "../../../transcript/Door.vue";
import { view as conversation } from "../../../transcript/view.ts";
import type { Timeline } from "../model/inside.ts";
import { generationTitle } from "../model/strip.ts";

defineProps<{ timeline: Timeline; name: string; hosted: boolean }>();

const views = useViews();
const opens = computed(() => views?.shows(conversation.name) === true);
</script>

<template>
  <section class="timeline" aria-labelledby="inside-sessions">
    <h4 id="inside-sessions">Sessions</h4>
    <p v-if="timeline.bars.length === 0" class="empty">
      {{ hosted ? "This agent runs in its parent's session, and has no session of its own." : "No session of this agent has started yet." }}
    </p>
    <template v-else>
      <div class="track" aria-hidden="true">
        <span
          v-for="bar in timeline.bars"
          :key="bar.session"
          class="bar"
          :class="{ 'bar-live': bar.live, rotated: bar.rotation !== null }"
          :style="{ left: `${bar.left}%`, width: `${bar.width}%` }"
          :title="generationTitle(bar.generation, bar.rotation)"
          >{{ bar.generation }}</span
        >
        <span v-for="mark in timeline.compactions" :key="`${mark.session}-${mark.at}`" class="mark" :style="{ left: `${mark.left}%` }" :title="mark.words" />
      </div>
      <div class="table" role="region" :aria-label="`The generations of ${name}`" tabindex="0">
        <table>
          <caption>
            The generations of
            {{ name }}
          </caption>
          <thead>
            <tr>
              <th scope="col">Generation</th>
              <th scope="col">Started</th>
              <th scope="col">Ended</th>
              <th scope="col">Time</th>
              <th scope="col">Began by</th>
              <th scope="col">Ended by</th>
              <th scope="col">Tier or model</th>
              <th scope="col">Account</th>
              <th scope="col">Node</th>
              <th scope="col">Compactions</th>
              <th scope="col">Context</th>
              <th scope="col">Requests</th>
              <th scope="col">Cost</th>
              <th v-if="opens" scope="col">Conversation</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in timeline.rows" :key="row.id" :data-id="row.id">
              <th scope="row">{{ row.generation }}</th>
              <td>{{ row.started }}</td>
              <td>{{ row.ended }}</td>
              <td>{{ row.duration }}</td>
              <td>{{ row.began }}</td>
              <td>{{ row.cause }}</td>
              <td>{{ row.tier }}</td>
              <td>{{ row.account }}</td>
              <td>{{ row.node }}</td>
              <td>{{ row.compactions }}</td>
              <td>{{ row.context }}</td>
              <td>{{ row.requests }}</td>
              <td>{{ row.cost }}</td>
              <td v-if="opens"><Door :whose="{ session: row.id, agent: null }" :of="`${row.generation} of ${name}`" /></td>
            </tr>
          </tbody>
        </table>
      </div>
      <h5 v-if="timeline.compactions.length > 0">Compactions</h5>
      <ol v-if="timeline.compactions.length > 0" class="compactions">
        <li v-for="mark in timeline.compactions" :key="`${mark.session}-${mark.at}`">{{ mark.generation }} at {{ mark.time }}: {{ mark.words }}</li>
      </ol>
      <p v-if="timeline.more" class="more">More events of this agent happened than one page holds: some compactions are not listed.</p>
    </template>
  </section>
</template>
