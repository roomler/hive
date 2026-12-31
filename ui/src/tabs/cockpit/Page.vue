<!-- The page of the Cockpit as it is drawn from its rows: the head, and the five panels in the order
of the questions the Cockpit answers (where am I needed, what runs, how much room is left, where the
money went), or one sentence where nothing has run on the installation. It draws what its props
say and keeps nothing, so a test draws it from rows of its own. The parts that other blocks add
stand in the panel that they name. Those at the foot of Runs stand under that sentence too, since the
first session is launched from there. At any width nothing leaves a panel or the page, and a figure is
never cut for a name (B16's D18): a name wraps where it must, in any place, and each figure keeps
its line. Runs, whose cards hold thirteen columns, scrolls sideways in its own panel, and the parts beside an
agent wrap within a column that the narrowest panel holds whole. -->
<script setup lang="ts">
import type { CockpitPage } from "./model/rows.ts";
import type { CockpitPart, PanelName } from "./parts.ts";
import Cache from "./panels/Cache.vue";
import Limits from "./panels/Limits.vue";
import NeedsYou from "./panels/NeedsYou.vue";
import Runs from "./panels/Runs.vue";
import Spend from "./panels/Spend.vue";

/** `cursor`: the cursor of the load that the page was made from. `zone`: the zone that the
 * installation names, where the browser does not know it and the times are written in UTC. */
const props = defineProps<{ page: CockpitPage; parts: CockpitPart[]; cursor: string; zone: string | null }>();
const emit = defineEmits<{ open: [run: string] }>();

const of = (panel: PanelName): CockpitPart[] => props.parts.filter((part) => part.panel === panel);
</script>

<template>
  <div class="cockpit" :data-cursor="cursor">
    <p class="summary">
      <span>{{ page.head.node }}</span> <span>{{ page.head.online }}</span> <span>{{ page.head.projects }}</span> <span class="time">{{ page.head.time }}</span>
      <template v-if="zone !== null">{{ " " }}<span>times in UTC: this browser does not know the zone {{ zone }}</span></template>
    </p>
    <template v-if="page.nothing">
      <p class="nothing">Nothing has run on this installation yet. A session of a harness with the hooks of Hive appears here as it starts.</p>
      <template v-for="part in of('runs')" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
    </template>
    <div v-else class="panels">
      <NeedsYou :rows="page.needs" :more="page.more.needs" :unread="page.inboxUnread" :sanitizer="page.sanitizer" :lost="page.lost" :parts="of('needs')" />
      <Runs :runs="page.runs" :live="page.live" :quiet="page.quiet" :more="page.more" :parts="of('runs')" @open="(run) => emit('open', run)" />
      <Limits :accounts="page.limits" :parts="of('limits')" />
      <Spend :spend="page.spend" :parts="of('spend')" />
      <Cache :rows="page.cache" :today="page.today" :parts="of('cache')" />
    </div>
  </div>
</template>

<style>
.cockpit .summary { display: flex; flex-wrap: wrap; gap: 0 1.5em; color: var(--muted); margin: 0 0 1em; }
.cockpit .summary .time { white-space: pre; }
.cockpit .panels { display: grid; gap: 1em; grid-template-columns: repeat(auto-fit, minmax(min(100%, 32em), 1fr)); }
.cockpit .panel { background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding: 0.5em 1em; min-width: 0; }
.cockpit .panel.runs { grid-column: 1 / -1; overflow-x: auto; }
.cockpit h2 { font-size: 1.05em; margin: 0.25em 0 0.5em; }
.cockpit h3 { font-size: 1em; margin: 0.75em 0 0.25em; }
.cockpit p, .cockpit li, .cockpit dd { margin: 0.25em 0; }
.cockpit p > span + span, .cockpit li > span + span, .cockpit dd > span + span { margin-left: 0.75em; }
.cockpit .empty, .cockpit .more { color: var(--muted); }
.cockpit ol { padding-left: 1.5em; }
.cockpit li.unnumbered { list-style: none; }
.cockpit li .elsewhere { color: var(--muted); }
.cockpit .said { container-type: inline-size; }
.cockpit .said .words { max-width: 72ch; max-height: 16em; overflow: auto; border-left: 3px solid var(--line); background: var(--raised); }
.cockpit .said .words p { position: relative; padding-left: 1.25em; background: inherit; white-space: pre-wrap; tab-size: 4; overflow-wrap: anywhere; margin: 0; }
/* The gutter lies over the text, so nothing of an agent's words is drawn in it, and the marks over it. */
.cockpit .said .words p::before { content: ""; position: absolute; z-index: 1; inset: 0 auto 0 0; width: 1em; background: inherit; }
.cockpit .said .words .line::before { content: "|"; content: "|" / "new line"; position: absolute; z-index: 2; left: 0.4em; color: var(--muted); font-style: normal; }
.cockpit .said .words .line:first-child::before { content: "|"; content: "|" / ""; }
.cockpit .said .box { min-width: 0; margin: 0.25em 0; }
.cockpit .said .options { list-style: none; padding: 0; }
.cockpit .said .options li { display: grid; grid-template-columns: minmax(3em, max-content) minmax(0, 1fr); gap: 0 0.5em; margin: 0.5em 0; }
.cockpit .said .rest, .cockpit .said .cut { color: var(--alarm-text); margin: 0; }
/* Where the words would have a narrow column beside their label, the label stands above them. */
@container (max-width: 28em) { .cockpit .said .options li { grid-template-columns: minmax(0, 1fr); } }
.cockpit .said .missing { color: var(--alarm-text); }
.cockpit .alarm, .cockpit .needs .state, .cockpit .waiting .state, .cockpit dd.at .level { color: var(--alarm-text); font-weight: 600; }
.cockpit dd.near .level { color: var(--warn-text); font-weight: 600; }
.cockpit .run.needs .state { color: var(--alarm-text); font-weight: 600; }
.cockpit .cache .warm .state { font-weight: 600; }
.cockpit .dim .state, .cockpit .run.quiet .state { color: var(--muted); }
.cockpit table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
.cockpit th, .cockpit td { text-align: left; padding: 0.1em 0.75em 0.1em 0; white-space: nowrap; }
.cockpit .spend th[scope="row"] { white-space: normal; }
.cockpit td.parts { white-space: normal; min-width: 14em; }
.cockpit .summary > span, .cockpit h3, .cockpit .who, .cockpit .name, .cockpit .note, .cockpit .spend th[scope="row"] { min-width: 0; overflow-wrap: anywhere; }
.cockpit li > span:not(.who):not(.name):not(.note), .cockpit dd > span, .cockpit .today > span { white-space: nowrap; }
.cockpit .branch { font-family: var(--mono); white-space: pre; color: var(--muted); }
.cockpit tr[data-level] th { font-weight: 400; }
.cockpit dl { display: grid; grid-template-columns: max-content 1fr; gap: 0.25em 0.75em; margin: 0.25em 0; }
.cockpit dt { font-weight: 600; }
.cockpit meter { width: 8em; vertical-align: middle; }
.cockpit .hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
</style>
