<!-- The open card of an agent: its name, the link to its conversation where the daemon serves one, and its
tokens by class at its top, then the timeline of
its sessions (`./Timeline.vue`), and what it used and what it was given (`./Lists.vue`), from what
the open card loaded (`../load.ts`) and the tree of the same load. Close, or Esc inside it, closes
the card. Times of day are in the zone of the installation, which the shell gives; a render of the
card outside the shell, as a test of its words, names its zone itself, or reads its times in UTC, as
the words of the shell read a zone that they do not know. -->
<script setup lang="ts">
import { computed, inject } from "vue";

import type { AgentView } from "../../../api/generated.ts";
import { SHELL } from "../../../shell/context.ts";
import Door from "../../../transcript/Door.vue";
import { whoseOfAgent } from "../../../transcript/door.ts";
import type { InsideLoaded, RunLoaded } from "../load.ts";
import { listsOf, timelineOf, tokensOf } from "../model/inside.ts";
import Lists from "./Lists.vue";
import Timeline from "./Timeline.vue";

const props = defineProps<{ loaded: RunLoaded; inside: InsideLoaded; view: AgentView; zone?: string }>();
const emit = defineEmits<{ close: [] }>();
const shell = inject(SHELL, null);

const zone = computed(() => props.zone ?? shell?.installation.value.zone ?? "UTC");
const more = computed(() => props.inside.events.next != null);
const names = computed(() => ({ nodes: props.loaded.nodes.items, accounts: props.loaded.accounts.items }));
const timeline = computed(() =>
  timelineOf(props.loaded.tree.item, props.view.agent.id, props.inside.events.items, more.value, names.value, props.loaded.at, zone.value),
);
/** The generation of each session of the agent, by its id. */
const generations = computed(
  () => new Map(props.loaded.tree.item.sessions.filter((one) => one.session.agent === props.view.agent.id).map((one) => [one.session.id, one.session.generation])),
);
const lists = computed(() =>
  listsOf(
    props.inside.uses.item,
    { items: props.inside.events.items, more: more.value },
    { items: props.inside.given.items, more: props.inside.given.next != null },
    props.loaded.at,
    zone.value,
    generations.value,
    props.view.time.tools_unknown === true,
  ),
);
/** Whose conversation the card opens: that of the agent's last session, or an in-session worker's own. */
const whose = computed(() => whoseOfAgent(props.loaded.tree.item, props.view.agent.id));
const tokens = computed(() => tokensOf(props.view));
</script>

<template>
  <div class="inside-card" :data-id="view.agent.id" @keydown.esc="emit('close')">
    <div class="opening">
      <h3>{{ view.agent.name }}</h3>
      <Door :whose="whose" :of="view.agent.name" />
      <button type="button" @click="emit('close')">Close</button>
    </div>
    <dl class="tokens" aria-label="Tokens by class">
      <div v-for="line in tokens" :key="line.name">
        <dt>{{ line.name }}</dt>
        <dd>{{ line.count }}</dd>
      </div>
    </dl>
    <Timeline :timeline="timeline" :name="view.agent.name" :hosted="view.agent.hosting === 'in_session'" />
    <Lists :lists="lists" />
  </div>
</template>

<style>
.inside-card { background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding: 0.5em 1em; min-width: 0; }
.inside-card .opening { display: flex; align-items: baseline; justify-content: space-between; gap: 1em; }
.inside-card .opening .to-conversation { margin-left: auto; }
.inside-card h3 { font-size: 1.05em; margin: 0.25em 0; min-width: 0; overflow-wrap: anywhere; }
.inside-card h4 { font-size: 1em; margin: 0.75em 0 0.25em; }
.inside-card h5 { font-size: 0.95em; margin: 0.5em 0 0.25em; }
.inside-card p, .inside-card li { margin: 0.25em 0; overflow-wrap: anywhere; }
.inside-card .empty, .inside-card .more { color: var(--muted); }
.inside-card .tokens { display: flex; flex-wrap: wrap; gap: 0 1.5em; margin: 0.25em 0; }
.inside-card .tokens div { display: flex; gap: 0.5em; }
.inside-card .tokens dt { color: var(--muted); }
.inside-card .tokens dd { margin: 0; font-variant-numeric: tabular-nums; }
.inside-card .track { position: relative; height: 1.6em; margin: 0.5em 0; background: var(--surface); border: 1px solid var(--line); }
.inside-card .track .bar { position: absolute; top: 0.2em; bottom: 0.2em; box-sizing: border-box; overflow: hidden; white-space: nowrap; font-size: 0.75em; line-height: 1.6; padding: 0 0.2em; background: var(--surface); border: 1px solid var(--text); }
.inside-card .track .bar.rotated { border-left: 3px solid var(--focus); }
.inside-card .track .bar.bar-live { border-style: dashed; }
.inside-card .track .mark { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: var(--warn-text); }
.inside-card .table { overflow-x: auto; max-width: 100%; }
.inside-card table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
.inside-card caption { text-align: left; font-weight: 600; padding: 0.25em 0; }
.inside-card th, .inside-card td { text-align: left; padding: 0.1em 0.75em 0.1em 0; white-space: nowrap; }
.inside-card tbody th[scope="row"] { font-weight: 400; }
.inside-card .tools th.tool { padding-left: 1em; font-family: var(--mono); }
.inside-card ol, .inside-card ul { padding-left: 1.5em; margin: 0.25em 0; }
</style>
