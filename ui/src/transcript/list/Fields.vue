<!-- The fields of what a tool was given, each name with its value, as text alone (`./Said.vue`). A value that
has fields of its own holds a list of them, for the eye as for a reader of the screen. No value starts where
the name of any level starts, so none passes itself off as another field. What Hive says of a value stands
after it in letters that no value has, and as a note for a reader of the screen.

Names and values are drawn from left to right: they are code for the most part, and a letter of Hebrew or Arabic
at the start of one would otherwise turn every line of it. Such words still read in their own direction. -->
<script setup lang="ts">
import { readable } from "../model/readable.ts";
import type { Drawn } from "../model/start.ts";

defineProps<{ fields: Drawn[] }>();
</script>

<template>
  <dl>
    <div v-for="(field, place) in fields" :key="place" :class="['field', { nests: field.fields !== null }]">
      <dt v-if="field.name !== null" dir="ltr">{{ readable(field.name) }}</dt>
      <dd>
        <Fields v-if="field.fields !== null" :fields="field.fields" />
        <p v-else-if="field.text !== ''" dir="ltr">{{ readable(field.text) }}</p>
        <span v-if="field.hint !== null" class="hint" role="note">{{ field.hint }}</span>
      </dd>
    </div>
  </dl>
</template>
