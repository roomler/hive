<!-- The link from a row of the Cockpit to the conversation of its session (`../../../transcript/Door.vue`),
or of the in-session worker that asks in it, which is drawn where the daemon serves conversations. Its accessible name says whose it is, by the number
and the name of the agent as the row shows them. Beside an agent whose last session ended, it says when. Its root is a `div`, as the panels ask of a part: they read
their own words from the rest of the row. -->
<script setup lang="ts">
import { computed } from "vue";

import { useViews } from "../../../shell/views.ts";
import Door from "../../../transcript/Door.vue";
import { view } from "../../../transcript/view.ts";

/** What a panel gives a part beside a row. The link needs the session, the worker, the name and the end alone. */
const props = defineProps<{ id: string | null; number?: number; name?: string; run?: string; node?: string | null; item?: string | null; worker?: string | null; ended?: string }>();
const views = useViews();

const whose = computed(() => (props.id === null ? null : { session: props.id, agent: props.worker ?? null }));
const of = computed(() => `${props.number === undefined ? "" : `#${props.number} `}${props.name ?? "an agent"}${props.ended === undefined ? "" : `, ended ${props.ended}`}`);
</script>

<template>
  <div class="opens"><Door :whose="whose" :of="of" /><span v-if="ended !== undefined && views?.shows(view.name) === true">, ended {{ ended }}</span></div>
</template>
