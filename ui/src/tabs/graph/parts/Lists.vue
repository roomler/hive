<!-- What one agent used and what it was given (`../model/inside.ts`): its tools by class with
the sums of each class, the MCP servers that it called, and the skills that it loaded. What each
session was given is said from the reports `session.given` on its start, and a session of no report
is named; where no session has one it is said as not recorded, and never as an empty list. Where the
page of the starts and the reports was cut, it says that a session may have been given more, and
never that what the agent was given is not recorded. Where the time of the agent's tools is not known,
nobody saw its calls, so an empty list says that it is not known and never that there was none. -->
<script setup lang="ts">
import { GIVEN_NOT_RECORDED, type Lists } from "../model/inside.ts";

defineProps<{ lists: Lists }>();
</script>

<template>
  <section class="used" aria-labelledby="inside-used">
    <h4 id="inside-used">What it used</h4>
    <p v-if="lists.classes.length === 0" class="empty">{{ lists.unknown ? "Which tools it called is not known: the log holds no call of it." : "It called no tool." }}</p>
    <div v-else class="table" role="region" aria-label="Tools by class" tabindex="0">
      <table class="tools">
        <caption>
          Tools by class
        </caption>
        <thead>
          <tr>
            <th scope="col">Tool</th>
            <th scope="col">Calls</th>
            <th scope="col">Failures</th>
            <th scope="col">Time</th>
          </tr>
        </thead>
        <tbody v-for="block in lists.classes" :key="block.name" :data-class="block.name">
          <tr class="class">
            <th scope="rowgroup">{{ block.name }}</th>
            <td>{{ block.calls }}</td>
            <td>{{ block.failures }}</td>
            <td>{{ block.time }}</td>
          </tr>
          <tr v-for="line in block.tools" :key="line.tool">
            <th scope="row" class="tool">{{ line.tool }}</th>
            <td>{{ line.calls }}</td>
            <td>{{ line.failures }}</td>
            <td>{{ line.time }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <h5>MCP servers</h5>
    <ul v-if="lists.servers.length > 0" class="servers">
      <li v-for="line in lists.servers" :key="line.server">{{ line.server }}: {{ line.called }}</li>
    </ul>
    <p v-else class="empty">{{ lists.unknown ? "Which tools of MCP servers it called is not known." : "It called no tool of an MCP server." }}</p>
    <h5>Skills</h5>
    <ul v-if="lists.skills.length > 0" class="skills">
      <li v-for="line in lists.skills" :key="line.skill">{{ line.skill }}: first at {{ line.first }}, {{ line.loads }}</li>
    </ul>
    <p v-else-if="lists.unknown" class="empty">Which skills it loaded is not known.</p>
    <p v-else class="empty">It loaded no skill{{ lists.moreSkills ? " in the events read" : "" }}.</p>
    <p v-if="lists.moreSkills" class="more">More events of this agent happened than one page holds: it may have loaded more skills.</p>
  </section>
  <section class="given" aria-labelledby="inside-given">
    <h4 id="inside-given">What it was given</h4>
    <ul v-if="lists.given !== null" class="given-lines">
      <li v-for="(line, place) in lists.given" :key="place">
        {{ line.session }}, reported at {{ line.at }}: tools {{ line.tools }}; MCP servers {{ line.servers }}; skills {{ line.skills }}; permission mode {{ line.mode }}
      </li>
    </ul>
    <p v-else-if="!lists.moreGiven" class="not-recorded">{{ GIVEN_NOT_RECORDED }}</p>
    <p v-if="lists.given !== null && lists.unreported.length > 0" class="unreported">
      No report says what {{ lists.unreported.join(", ") }} {{ lists.unreported.length === 1 ? "was" : "were" }} given{{ lists.moreGiven ? " in the events read" : "" }}.
    </p>
    <p v-if="lists.moreGiven" class="more">More starts and reports of this agent's sessions happened than one page holds: {{ lists.given === null ? "no report among those read says what a session was given" : "a session may have been given more than this says" }}.</p>
  </section>
</template>
