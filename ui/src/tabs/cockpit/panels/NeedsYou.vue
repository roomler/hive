<!-- Needs you: what waits for the person. Where the installation serves the inbox, its items in its
order, each with its number, which `hive answer` takes, and after them each session that waits and
that no item names, with no number, marked as one that cannot be answered here. Else the sessions
that wait, in the order of the API, numbered from 1, as the terminal does. Each says what waiting
costs where a cache will go cold, and an item its words. The words are an agent's, so each text stands
in a box of its own, and what Hive says of them, the number of an option, the recommended one and the
answer in force, stands outside every box. Where words are missing or were cut, the row says so before
the parts, in which the person answers. Where the API cut a list, the
count says `+` and the foot says that there are more. Where the read of the inbox failed, the panel
says so and never that nothing needs the person. While the sanitizer is closed, a line above the rows
says for how long, what the person does, and why, and one below it names the secrets that the person has to
rotate. They are no live region, since the minutes of the first change. Below them a line says how many events of the log
are not known, for as long as any is. An item that waits no more says what became of it, is
no alarm and is left out of the count. An answered item whose session may wait still says how far its answer
came, and is an alarm only where that asks something of the person again. A part beside a row is given the
session, the `id`, and the item with its state and how far its answer came, `went`, each where the row has one, with the agent, the run and the node by which the person
tells the session from another. -->
<script setup lang="ts">
import type { CockpitPart } from "../parts.ts";
import { ELSEWHERE, INBOX_UNREAD, MORE_ITEMS, MORE_NEEDS, type NeedRow, NO_QUESTION, NO_TEXT, NO_THEN } from "../model/rows.ts";
import Words from "./Words.vue";

defineProps<{ rows: NeedRow[]; more: boolean; unread: boolean; sanitizer: string[]; lost: string | null; parts: CockpitPart[] }>();
</script>

<template>
  <section aria-labelledby="needs-title" class="panel needs">
    <h2 id="needs-title">Needs you ({{ rows.filter((row) => row.waits).length }}{{ more ? "+" : "" }})</h2>
    <p v-for="(said, at) in sanitizer" :key="at" class="alarm sanitizer">{{ said }}</p>
    <p v-if="lost !== null" class="alarm lost">{{ lost }}</p>
    <p v-if="unread" class="alarm" role="status">{{ INBOX_UNREAD }}</p>
    <p v-if="rows.length === 0 && !unread" class="empty">Nothing {{ sanitizer.length > 0 || lost !== null ? "else needs" : "needs" }} you.</p>
    <ol v-else-if="rows.length > 0">
      <li v-for="row in rows" :key="row.id" :data-id="row.id" :value="row.item === null ? undefined : (row.number ?? undefined)" :class="row.number === null ? 'unnumbered' : undefined">
        <span class="who">{{ row.agent }}</span> <template v-if="row.run !== ''"><span class="name">{{ row.run }}</span>{{ " " }}</template><span :class="row.waits ? 'alarm' : undefined">{{ row.what }} {{ row.since }}</span>
        <template v-if="row.cache !== null">{{ " " }}<span>{{ row.cache === "cold" ? "cache cold" : `cold in ${row.cache}` }}</span></template>
        <template v-if="row.coldStart !== null">{{ " " }}<span>cold start {{ row.coldStart }}</span></template>
        <template v-for="note in row.notes" :key="note">{{ " " }}<span class="note">{{ note }}</span></template>
        <template v-if="row.elsewhere">{{ " " }}<span class="elsewhere">{{ ELSEWHERE }}</span></template>
        <div v-if="row.said !== null" class="said">
          <Words v-if="row.said.question !== null" :text="row.said.question" of="the question" /><p v-else class="missing">{{ NO_QUESTION }}</p>
          <ol v-if="row.said.options.length > 0" class="options">
            <li v-for="option in row.said.options" :key="option.number">
              <p class="label">{{ option.number }}.{{ option.recommended ? " recommended" : "" }}</p>
              <Words v-if="option.text !== null" :text="option.text" :of="`option ${option.number}`" /><p v-else class="missing">{{ NO_TEXT }}</p>
              <p class="label">then</p>
              <Words v-if="option.then !== null" :text="option.then" :of="`what follows option ${option.number}`" /><p v-else class="missing">{{ NO_THEN }}</p>
            </li>
          </ol>
          <template v-if="row.said.answer !== null"><p class="label">answered</p><Words :text="row.said.answer" of="the answer in force" /></template>
        </div>
        <p v-if="row.unseen.length > 0" class="alarm unseen">{{ row.unseen.join(" ") }}</p>
        <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'row'" :id="row.session" :item="row.item" :state="row.state" :went="row.went" :worker="row.worker" :name="row.agent" :run="row.run" :node="row.node" /></template>
      </li>
    </ol>
    <p v-if="more" class="more">{{ rows.some((row) => row.item !== null) ? MORE_ITEMS : MORE_NEEDS }}</p>
    <template v-for="part in parts" :key="part.name"><component :is="part.component" :data-part="part.name" v-if="part.place === 'foot'" /></template>
  </section>
</template>
