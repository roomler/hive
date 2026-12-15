<!-- The project filter: a button that names the choice and opens a list of the project tree, a
fieldset with a box for each project. A parent holds its subtree, so the boxes below a chosen
parent are ticked, cannot be changed, and say that their parent holds them. Esc closes the list and
gives the focus back to the button. The list is a disclosure: closed, it is hidden from the eye, the
reader and the focus alike. -->
<script setup lang="ts">
import { computed, ref } from "vue";

import type { ProjectId, ProjectView } from "../../api/generated.ts";
import { expand, toggle, words } from "./filter.ts";

const props = defineProps<{ tree: ProjectView[]; chosen: ProjectId[] | null }>();
const emit = defineEmits<{ choose: [chosen: ProjectId[] | null] }>();

const open = ref(false);
const button = ref<HTMLButtonElement | null>(null);
const held = computed(() => expand(props.chosen ?? [], props.tree));
const named = computed(() => words(props.chosen, props.tree));

/** Whether a project is held by a chosen parent and not chosen itself. */
function byParent(id: ProjectId): boolean {
  return held.value.has(id) && !(props.chosen ?? []).includes(id);
}

function choose(id: ProjectId): void {
  emit("choose", toggle(props.chosen, id, props.tree));
}

function close(): void {
  if (!open.value) return;
  open.value = false;
  button.value?.focus();
}
</script>

<template>
  <div class="filter" @keydown.esc="close">
    <button ref="button" type="button" class="named" :aria-expanded="open ? 'true' : 'false'" aria-controls="filter-list" @click="open = !open">
      {{ named }}
    </button>
    <fieldset id="filter-list" class="list" :hidden="!open">
      <legend>Projects shown</legend>
      <button type="button" :disabled="chosen === null" @click="emit('choose', null)">All projects</button>
      <p v-if="tree.length === 0">This installation holds no project yet.</p>
      <label v-for="view in tree" :key="view.project.id" :data-id="view.project.id">
        <input type="checkbox" :checked="held.has(view.project.id)" :disabled="byParent(view.project.id)" @change="choose(view.project.id)" />
        {{ view.path }}<span v-if="byParent(view.project.id)" class="held">, with its parent</span>
      </label>
    </fieldset>
  </div>
</template>

<style scoped>
.filter { position: relative; }
.list { position: absolute; z-index: 2; top: calc(100% + 4px); left: 0; display: flex; flex-direction: column; gap: 6px; min-width: 16rem; max-width: calc(100vw - 32px); max-height: 70vh; overflow: auto; margin: 0; padding: 8px 12px 12px; background: var(--surface); color: var(--text); border: 1px solid var(--line); border-radius: 4px; }
.list[hidden] { display: none; }
.list legend { padding: 0 4px; font-weight: 700; }
.list label { display: flex; gap: 8px; align-items: baseline; }
.list button { align-self: flex-start; }
.held { color: var(--muted); }
</style>
