<!-- The link that opens a conversation, for the places of the tabs where a session stands. It is drawn only
where the view is shown, which is where the daemon says that it serves conversations. It is a link, so a
person opens it in another window as any other, and followed in the page it knows the way back. -->
<script setup lang="ts">
import { computed } from "vue";

import { useViews } from "../shell/views.ts";
import { followed } from "./door.ts";
import { namesOf, type Whose } from "./place.ts";
import { view } from "./view.ts";

/** `of`: whose it is as the page names them beside the link, as `#3 lead`, for a reader of the screen. */
const props = defineProps<{ whose: Whose | null; of: string }>();
const views = useViews();
const within = computed(() => (props.whose !== null && views?.shows(view.name) === true ? namesOf(props.whose) : null));

function open(event: MouseEvent): void {
  if (within.value === null || !followed(event)) return;
  event.preventDefault();
  views?.open(view.name, within.value);
}
</script>

<template>
  <a v-if="within !== null" class="to-conversation" :href="views?.address(view.name, within)" :aria-label="`Conversation of ${of}`" @click="open">Conversation</a>
</template>
