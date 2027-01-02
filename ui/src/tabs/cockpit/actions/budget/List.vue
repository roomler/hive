<!-- The caps that stand, one row each, with the notes of a row under it, and over them what the router does with a budget now.
Where the panel is narrow the cells of a row stand under each other, each with the word of its column before it. The roles are
said, since an element that is drawn as no table is one to nobody else. -->
<script setup lang="ts">
import { computed, watch } from "vue";

import type { CapPage } from "../../../../api/generated.ts";
import { leaves } from "../focus.ts";
import { beside, commanded, kindsOf, missing, type Names, type Place, routerSays, rowsOf, written } from "./says.ts";

const props = defineProps<{ page: CapPage; names: Names; waits: boolean }>();
const emit = defineEmits<{ opens: [place: Place | null, text: string, takes: boolean] }>();

const rows = computed(() => rowsOf(props.page, props.names));
// Where the row that holds the focus goes, as after its budget was taken away, the next one takes it, or the heading.
watch(rows, () => {
  const row = document.activeElement?.closest<HTMLElement>(".caps tbody") ?? null;
  leaves(row, row?.nextElementSibling?.querySelector<HTMLElement>("th"), row?.closest(".budgets")?.querySelector("h3"));
});

function opens(event: Event, place: Place | null, takes = false): void {
  // A press of the mouse gives a button no focus in WebKit, and the form gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  const stands = place === null ? null : commanded(props.page, place);
  if (!props.waits) emit("opens", place, stands === null || takes ? "" : written(stands.cap), takes);
}
</script>

<template>
  <p v-if="rows.length === 0" class="empty">No budget stands.</p>
  <div v-else class="caps">
    <p v-for="line in routerSays(page.level, kindsOf(page))" :key="line" class="router">{{ line }}</p>
    <table role="table">
      <caption class="hidden">The budgets that stand, with what was spent and what is left</caption>
      <thead role="rowgroup">
        <tr role="row"><th scope="col" role="columnheader">Budget of</th><th scope="col" role="columnheader">Cap</th><th scope="col" role="columnheader">Spent</th><th scope="col" role="columnheader">Left</th></tr>
      </thead>
      <tbody v-for="row in rows" :key="row.key" role="rowgroup">
        <tr role="row">
          <th scope="row" role="rowheader"><bdi>{{ row.name }}</bdi></th>
          <td role="cell" data-of="Cap">{{ row.cap }}</td>
          <td role="cell" data-of="Spent">{{ row.spent }}</td>
          <td role="cell" data-of="Left" :class="{ alarm: row.alarm }">{{ row.left }}</td>
        </tr>
        <tr v-if="row.notes.length > 0 || row.place !== null" role="row">
          <td colspan="4" role="cell" class="more">
            {{ row.notes.join(" ") }}
            <template v-if="row.place !== null">
              <button type="button" aria-haspopup="dialog" :aria-label="`Change the budget of the ${row.name}`" :aria-disabled="waits" @click="opens($event, row.place)">Change</button>
              <button type="button" aria-haspopup="dialog" :aria-label="`Take away the budget of the ${row.name}`" :aria-disabled="waits" @click="opens($event, row.place, true)">Take away</button>
            </template>
          </td>
        </tr>
      </tbody>
    </table>
    <details>
      <summary>What a budget does and does not do</summary>
      <p v-for="line in beside(kindsOf(page))" :key="line">{{ line }}</p>
    </details>
  </div>
  <p v-for="line in missing(page)" :key="line">{{ line }}</p>
  <button type="button" aria-haspopup="dialog" :aria-disabled="waits" @click="opens($event, null)">Set a budget</button>
</template>

<style>
/* A cap breaks between its amount and its time, and no amount breaks. */
.cockpit .budgets :is(thead th, td) { white-space: normal; overflow-wrap: normal; }
.cockpit .budgets .more { overflow-wrap: anywhere; }
.budgets .more button { margin-left: 0.25em; }
/* The widest amounts need some 35 em beside each other. In a narrower panel they stand under each other. The form is no part
of this box, which would take the words beside its button out of their place. */
.caps { container-type: inline-size; }
@container (max-width: 36em) {
  .caps :is(table, tbody, tr, tbody th, td) { display: block; }
  .caps thead { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .caps tbody { margin: 0 0 0.75em; }
  .cockpit .budgets td { overflow-wrap: anywhere; }
  /* The word of the column is drawn alone: whoever has the page read to them has the header of the column. */
  .caps td[data-of]::before { content: attr(data-of) " "; content: attr(data-of) " " / ""; color: var(--muted); }
  .caps .more button { margin: 0.25em 0.5em 0.25em 0; }
}
</style>
