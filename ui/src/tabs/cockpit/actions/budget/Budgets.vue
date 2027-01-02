<!-- The budgets at the foot of Spend. All of them but their heading (`Panel.vue`) is loaded after the Cockpit shows. -->
<script setup lang="ts">
import { later } from "./later.ts";

const Panel = later(() => import("./Panel.vue"));
</script>

<template>
  <div class="budgets">
    <h3>Budgets</h3>
    <Panel />
  </div>
</template>

<style>
.budgets { margin: 0.75em 0 0; overflow-wrap: anywhere; }
.budgets h3 { margin: 0 0 0.25em; font-size: 1em; }
.budgets p { margin: 0.25em 0; }
</style>
