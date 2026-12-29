<!-- One conversation: whose it is, its items, and what Hive says of them. The items are the harness's own
file, read as it grows (`./read/follow.ts`), and are drawn as text alone (`./list/`). What Hive says stands
above and below them, outside every box of a text. The line at the top stays in sight, with the way back
that the view gives it, the run, the agent and where the session stands. In a narrow window it is two lines
high and leaves out the project, and the agent where it is that of the session: the lines under it name both.
The first of these is the title of the session, where it has one, in the box of the session's own words.

What is not shown is said where it is missing: the records of the harness's own that are passed over, the
lines before the first, a line that the harness is still writing, a file that was cut or replaced, and that
there is no conversation to read. The foot stays in sight. It says what runs in the session now, from the
log of events (`./now/`), whether new lines come by themselves, and how many came below the window. For a
reader of the screen only the last is said as it changes, and the rest is there to be read.

What the person does here is drawn by the parts of another block (`./parts.ts`), after the last line and at the
end of the foot. They stand also where there is no conversation to read, as that of a session which has not said
anything yet, and not where the server knows no such session. -->
<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";

import { useShell } from "../shell/context.ts";
import { useViews } from "../shell/views.ts";
import { visible } from "../shell/visible.ts";
import { dayOf, head, since, timeOfDay, zoneOr } from "../shell/words.ts";
import { followed } from "./door.ts";
import List from "./list/List.vue";
import { many } from "./model/row.ts";
import { followSession } from "./now/follow.ts";
import { nowOf, stateOf } from "./now/say.ts";
import { TALK_PARTS, type TalkGiven, type TalkPart } from "./parts.ts";
import { namesOf, type Whose } from "./place.ts";
import { Conversation, type Dropped, PAGE_MS, type StreamState } from "./read/follow.ts";
import { transcriptFrames } from "./read/frames.ts";
import { CONNECTIONS, Sight } from "./read/sight.ts";

/** How many items a page asks for. */
const PAGE = 50;

/** `parts`: what is drawn beside the conversation, which a test gives for itself. */
const props = withDefaults(defineProps<{ whose: Whose; parts?: TalkPart[] }>(), { parts: () => TALK_PARTS });
const shell = useShell();
const views = useViews();

const values = { session: props.whose.session };
const query = props.whose.agent === null ? {} : { agent: props.whose.agent };
const talk = new Conversation(shell.clock, {
  page: (before, signal) => shell.api.get("transcripts.get", { values, query: { ...query, ...(before === null ? {} : { before }), limit: PAGE } }, signal),
  stream: async (after, lastId, signal) => transcriptFrames(await shell.api.stream("transcripts.live", { values, query: { ...query, ...(after === null ? {} : { after }) } }, lastId, signal)),
  ended: () => shell.live.stop(true),
});
const session = followSession(shell, props.whose);
// A page that is hidden holds no connection: its own stream goes on after the last line that it gave.
const sight = new Sight(window.document, window.navigator.locks ?? null, (hidden) => {
  if (hidden) {
    talk.pause();
    session.rests();
  } else {
    talk.resume();
    session.wakes();
  }
});
if (sight.hidden) talk.pause();
talk.start();
onUnmounted(() => {
  sight.stop();
  talk.stop();
  session.stop();
});

const zone = computed(() => zoneOr(shell.installation.value.zone));
const known = session.known;
const title = session.title;
const today = computed(() => (session.now.value === null ? "" : dayOf(session.now.value, zone.value)));

/** Whether the address names a worker that the run does not hold, or not yet: what the page knows is then the
 * session's, and nothing of it is said of the worker. */
const stranger = computed(() => props.whose.agent !== null && known.value !== null && known.value.worker === null);
/** The time of day, with its day where that is not today. */
const dayAnd = (at: number): string => (dayOf(at, zone.value) === today.value ? timeOfDay(at, zone.value) : head(at, zone.value));

/** Whose conversation it is: the run as the Cockpit names it, the agent, its session, where it stands now, and
 * the model that it was started with, where Hive knows it. */
const about = computed(() => {
  if (known.value === null || stranger.value) return null;
  const { tree, session: view, agent, worker } = known.value;
  const name = agent?.agent.name ?? "an agent";
  const state = stateOf(view, worker);
  const at = state?.at == null ? null : Date.parse(state.at);
  const started = worker === null ? view.session.started_at : (worker.started_at ?? null);
  return {
    project: visible(tree.run.project_path),
    run: visible(tree.run.run.name),
    agent: visible(worker?.agent.name ?? name),
    worker: worker !== null,
    what: worker !== null ? "in-session worker" : `session ${view.session.generation}`,
    of: visible(name),
    started: started === null ? null : dayAnd(Date.parse(started)),
    model: worker === null && view.session.placement?.model != null ? visible(view.session.placement.model) : null,
    state: state === null ? null : { words: state.words, at: at === null ? "" : `${state.over ? "at" : "since"} ${dayAnd(at)}` },
  };
});
/** The conversation of the session that a worker runs in. */
const host = computed(() => (props.whose.agent === null || views === null ? null : namesOf({ session: props.whose.session, agent: null })));
function openHost(event: MouseEvent): void {
  if (views === null || host.value === null || !followed(event)) return;
  event.preventDefault();
  views.open("transcript", host.value);
}

/** Whether what is shown is of a session or a worker that ended, so that nothing new is promised. */
const over = computed(() => known.value !== null && !stranger.value && stateOf(known.value.session, known.value.worker)?.over === true);

const now = computed(() => {
  if (known.value === null || session.now.value === null || stranger.value) return null;
  const at = session.now.value;
  const said = nowOf(known.value.session, known.value.worker, known.value.running);
  const when = (from: number): string => `since ${dayAnd(from)}, ${since(from, at)}`;
  return {
    words: said.words,
    when: said.since === null ? "" : over.value ? `at ${dayAnd(said.since)}, ${since(said.since, at)} ago` : when(said.since),
    tools: said.tools.map((tool) => ({ name: visible(tool.tool), when: when(tool.at) })),
    more: said.more,
  };
});

const STREAM: Record<StreamState, string> = {
  connecting: "Connecting: new lines come in a moment.",
  live: "New lines come by themselves.",
  retrying: "The connection broke. The page connects again and misses no line.",
  busy: "Hive serves as many conversations at once as it can. New lines come once another is closed.",
  refused: "",
  paused: "Paused while the page is hidden.",
  off: "",
};
/** What the foot says of the stream. Of a conversation that is over it says where the stream is at fault alone. */
const stream = computed(() => (over.value && (talk.stream.value === "live" || talk.stream.value === "connecting") ? "" : STREAM[talk.stream.value]));
const DROPPED: Record<string, string> = {
  cut: "The harness cut the file of this conversation. The page dropped what it held and goes by the file as it is now.",
  replaced: "The file of this conversation is another one now. The page dropped what it held and goes by the new one.",
} satisfies Record<Exclude<Dropped, "other">, string>;
const dropped = computed(() => (talk.dropped.value === null ? null : (DROPPED[talk.dropped.value] ?? "What the page held of this conversation no longer stands. It goes by the file as it is now.")));
/** The same at the foot, for a person who reads far from the top: short, since it stays. */
const droppedShort = computed(() => (dropped.value === null ? null : talk.dropped.value === "cut" ? "The file was cut since it was opened." : "The file was replaced since it was opened."));

/** How many conversations this browser had in sight when a page did not come in time, or `null`. */
const beside = ref<number | null>(null);
watch(talk.late, async (late) => (beside.value = late ? await sight.count() : null));
/** Why a page may not have come in time. */
const late = computed(() => {
  if (!talk.late.value) return null;
  const count = beside.value === null || beside.value < 2 ? "" : ` This browser has ${beside.value} in sight now.`;
  return `No answer came within ${PAGE_MS / 1_000} seconds. The browser may have no connection left: it opens ${CONNECTIONS} to Hive in all its tabs together, and each conversation in sight takes two.${count} Hide or close one of them.`;
});

const top = ref<HTMLElement | null>(null);
/** What the page says where the server has no such conversation, once it is known whether the run holds the
 * worker: a worker that it holds is one of a session before the one that was asked for. */
const missing = computed(() => {
  if (!talk.missing.value) return null;
  if (known.value === null && !session.behind.value) return { words: "Loading", fault: false };
  if (known.value?.worker != null) return { words: "This worker belongs to an earlier session of its host, whose conversation is not shown yet.", fault: false };
  return { words: "Hive holds no such session, or no such worker in it.", fault: true };
});

const given = computed<TalkGiven>(() => ({ whose: props.whose, known: known.value, behind: session.behind.value, talk }));
const after = computed(() => (missing.value === null ? props.parts.filter((part) => part.place === "after") : []));
const inFoot = computed(() => (missing.value === null ? props.parts.filter((part) => part.place === "foot") : []));

const list = ref<InstanceType<typeof List> | null>(null);
const below = ref(0);
const empty = computed(() => {
  void talk.changes.value;
  return talk.held.first === talk.held.end;
});
/** What the page says of the lines before the first that it holds: that there are none, or in the words of the
 * server why it holds them back. */
const start = computed(() => {
  switch (talk.older.value) {
    case "none":
      return talk.heldBack.value !== null ? talk.heldBack.value : empty.value ? null : "The conversation starts here.";
    case "loading":
      return "Loading older lines.";
    case "failed":
      return "The older lines did not come.";
    default:
      return null;
  }
});
</script>

<template>
  <div ref="top" class="top">
    <slot />
    <template v-if="about !== null">
      <h2><span class="project"><bdi>{{ about.project }}</bdi> / </span><bdi>{{ about.run }}</bdi>{{ " " }}<bdi :class="['agent', { worker: about.worker }]">{{ about.agent }}</bdi></h2>
      <span v-if="about.state !== null" class="state">{{ about.state.words }} {{ about.state.at }}</span>
    </template>
    <a v-if="host !== null" class="host" :href="views?.address('transcript', host)" @click="openHost">Its session</a>
  </div>
  <header class="about">
    <p v-if="title !== null" class="titled"><span>{{ title.by }}</span> <bdi class="text">{{ title.words }}</bdi></p>
    <p v-if="about !== null" class="of">
      <span>{{ about.what }} of <bdi>{{ about.of }}</bdi></span> <span>run <bdi>{{ about.project }}/{{ about.run }}</bdi></span> <span v-if="about.started !== null">started {{ about.started }}<template v-if="about.model !== null">{{ " " }}with <bdi>{{ about.model }}</bdi></template></span>
    </p>
    <p v-if="talk.loaded.value && !empty" class="said-of">
      The words stand as the harness wrote them, as text alone.
      <template v-if="talk.passed.value > 0">{{ many(talk.passed.value, "record") }} that the harness keeps for itself {{ talk.passed.value === 1 ? "is" : "are" }} not shown.</template>
    </p>
  </header>
  <p v-if="dropped !== null" class="problem" role="status">{{ dropped }}</p>
  <p v-if="talk.problem.value !== null" class="problem" role="status">{{ talk.problem.value }}<template v-if="late !== null">{{ " " }}{{ late }}</template></p>
  <p v-if="missing !== null" :class="missing.fault ? 'problem' : 'nothing'" role="status">{{ missing.words }}</p>
  <p v-else-if="!talk.loaded.value && talk.problem.value === null" role="status">Loading</p>
  <template v-if="talk.loaded.value">
    <p v-if="!empty || start !== null" class="start">
      <button v-if="talk.older.value !== 'none'" type="button" :aria-disabled="talk.older.value === 'loading'" @click="talk.loadOlder()">Older lines</button>
      {{ " " }}<span v-if="start !== null" role="status">{{ start }}<template v-if="late !== null && talk.older.value === 'failed'">{{ " " }}{{ late }}</template></span>
    </p>
    <List v-if="!empty" ref="list" :of="talk" :zone="zone" :today="today" :over="() => top?.offsetHeight ?? 0" @older="talk.loadOlder()" @below="(count) => (below = count)" />
    <p v-if="talk.unread.value !== null" class="problem unread" role="status">{{ talk.unread.value }}<template v-if="!empty">{{ " " }}What stands above was read before.</template></p>
    <p v-else-if="empty && talk.older.value === 'none'" class="nothing">Nothing was said yet.</p>
    <p v-if="talk.unfinished.value > 0" class="writing">The harness is writing a line: {{ many(talk.unfinished.value, "byte") }} so far. It is shown once it is whole.</p>
  </template>
  <component :is="part.component" v-for="part in after" :key="part.name" v-bind="given" />
  <footer class="foot">
    <p v-if="now !== null" class="now">
      <span>{{ now.words }}<template v-if="now.when !== ''">{{ " " }}{{ now.when }}</template></span>
      <template v-for="(tool, place) in now.tools" :key="place">{{ " " }}<span class="tool"><bdi class="text mono name">{{ tool.name }}</bdi> {{ tool.when }}</span></template>
      <template v-if="now.more > 0">{{ " " }}<span>and {{ now.more }} more</span></template>
      <template v-if="session.behind.value">{{ " " }}<span>as Hive knew it last</span></template>
    </p>
    <p v-if="droppedShort !== null" class="problem again">{{ droppedShort }}</p>
    <p v-if="talk.refused.value !== null" class="problem refused" role="status">The daemon refused to give new lines: {{ talk.refused.value }}. Load the page again to ask once more.</p>
    <p v-else-if="talk.unread.value === null && stream !== ''" class="stream">{{ stream }}</p>
    <p class="below">
      <span role="status">{{ below > 0 ? `${many(below, "new item")} below.` : "" }}</span>
      <button type="button" @click="list?.toEnd()">Go to the end</button>
    </p>
    <div v-if="inFoot.length > 0" class="does"><component :is="part.component" v-for="part in inFoot" :key="part.name" v-bind="given" /></div>
  </footer>
</template>

<style>
/* The list keeps the place of the person itself, and the browser does not move the page beside it. With the root alone
 * Chromium and Firefox still move the page near its end, and with every element they do not. WebKit obeys the root. In
 * a dialog over the page nothing but the browser keeps the place, so it is left out. */
:root:has(.conversation), :root:has(.conversation) :not(dialog, dialog *) { overflow-anchor: none; }
:root:has(.conversation) { scroll-padding: 4em 0 5em; }
.conversation { --top: 2.25em; max-width: 72rem; }
/* One line that stays in sight: the way back, and whose words these are. */
.conversation .top { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 0 1em; height: var(--top); background: var(--surface); border-bottom: 1px solid var(--line); white-space: nowrap; }
.conversation h2 { display: flex; gap: 0 0.3em; min-width: 0; font-size: 1.05em; margin: 0; }
.conversation h2 > * { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.conversation h2 .project, .conversation h2 .agent { font-weight: 400; }
.conversation h2 .agent { margin-left: 0.5em; }
.conversation .top a, .conversation .top .state { flex: none; }
.conversation .top .state { color: var(--muted); font-variant-numeric: tabular-nums; }
.conversation .top .host { margin-left: auto; }
.conversation p { margin: 0.25em 0; }
.conversation .of { display: flex; flex-wrap: wrap; gap: 0 1.5em; }
.conversation .titled { display: flex; align-items: baseline; gap: 0 0.5em; white-space: nowrap; }
.conversation .titled .text { margin: 0; text-overflow: ellipsis; }
.conversation .titled > span, .conversation .of, .conversation .said-of, .conversation .start, .conversation .nothing, .conversation .writing, .conversation .stream { color: var(--muted); }
.conversation .problem { color: var(--alarm-text); }

/* A row: Hive's words, then each text in a box. The room between two rows is inside them, so that their
   heights add up. */
.conversation .row { padding-bottom: 1em; min-width: 0; }
.conversation .by { position: sticky; top: var(--top); z-index: 1; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 1em; padding: 0.25em 0; background: var(--surface); }
.conversation .by p { margin: 0; }
.conversation .by time { color: var(--muted); font-variant-numeric: tabular-nums; }
.conversation .who { font-weight: 600; }
.conversation .by button { min-width: 0; text-align: left; padding: 0 0.5em; font-size: 0.9em; }
.conversation .note { color: var(--muted); }
.conversation .unsure .who { font-weight: 400; font-style: italic; }

/* A text of the conversation. Nothing in it is drawn outside its box. */
.conversation .text { overflow: hidden; border-left: 3px solid var(--line); padding: 0 0 0 0.75em; margin: 0.25em 0; max-width: 100%; contain: paint; }
.conversation .text p, .conversation .text dt { margin: 0; white-space: pre-wrap; tab-size: 4; overflow-wrap: anywhere; unicode-bidi: isolate; }
.conversation .text dl, .conversation .text dd { margin: 0; }
.conversation .field { display: grid; grid-template-columns: 11em minmax(0, 1fr); gap: 0 1em; }
.conversation .field.nests { display: block; }
.conversation .field dt { color: var(--muted); font-weight: 600; }
.conversation .field dd:first-child { grid-column: 1 / -1; }
.conversation .text dl dl { border-left: 1px solid var(--line); padding-left: 1em; }
.conversation .hint { color: var(--muted); font-family: var(--font); font-style: italic; }
@media (max-width: 40rem) {
  .conversation .field { display: block; }
  /* Half a step further in than any name of any level. */
  .conversation .field:not(.nests) > dt + dd { margin-left: 1.5em; }
}
.conversation .mono { font-family: var(--mono); font-size: 0.9em; }
.conversation .person .text { border-left-color: var(--focus); border-left-width: 6px; background: var(--raised); }
.conversation .caller .text { border-left-style: double; border-left-width: 6px; }
.conversation .name { font-weight: 600; }

@media (max-width: 40rem) {
  :root:has(.conversation) { scroll-padding-top: 6em; }
  .conversation { --top: 3.75em; }
  .conversation .top { flex-wrap: wrap; align-content: center; }
  .conversation .top::after { content: ""; order: 1; flex-basis: 100%; }
  .conversation h2, .conversation .top .state { order: 2; }
  .conversation h2 { flex: 1 1 0; }
  .conversation h2 .project, .conversation h2 .agent:not(.worker) { display: none; }
}

/* The foot stays in sight, over the last lines. */
.conversation .foot { position: sticky; bottom: 0; z-index: 2; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 1.5em; padding: 0.25em 0; background: var(--surface); border-top: 1px solid var(--line); }
.conversation .foot .text { display: inline-block; vertical-align: bottom; max-width: 24em; max-height: 1.6em; white-space: nowrap; text-overflow: ellipsis; margin: 0; padding-left: 0.4em; }
/* What the person does here has the whole width, under what the foot says. */
.conversation .foot .does { flex: 1 0 100%; min-width: 0; }
.conversation .foot .below { display: flex; align-items: baseline; gap: 0.75em; margin-left: auto; }
</style>
