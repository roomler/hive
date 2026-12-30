<!-- What a launch from this page became where a budget lowered its tier, over the field of the new session, until the
person puts it away (`../launch/became.ts`). -->
<script setup lang="ts">
import { computed } from "vue";

import { useShell } from "../../../../shell/context.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import { loweredIn } from "../launch/became.ts";

const props = defineProps<TalkGiven>();
const lowered = loweredIn(useShell());
const line = computed(() => (props.whose.agent === null ? (lowered.lines.value.get(props.whose.session) ?? null) : null));
</script>

<template>
  <div class="talk-launched" role="status">
    <p v-if="line !== null"><span class="note">{{ line }}</span>{{ " " }}<button type="button" @click="lowered.putAway(whose.session)">Put away</button></p>
  </div>
</template>

<style>
.talk-launched > p { margin: 0.25em 0 0; overflow-wrap: anywhere; }
</style>
