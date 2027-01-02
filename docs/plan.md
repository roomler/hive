# Build plan

How Hive gets built: in blocks of work, each one a ticket with its own estimate, with as many of them side by side as their dependencies allow.

The plan is written in Hive's own terms, as if Hive were building Hive. A block is a ticket that starts a [run](concepts/run.md). The ticket holds a [plan](concepts/planner.md): a brief, a shape, steps, needs, an estimate and open points. A [swarm](concepts/swarm.md) delivers it, a [workflow](concepts/workflow.md) carries it from the trigger label to the merge, [routes](concepts/router.md) choose the tier of each agent, and a [checklist](concepts/task-and-checklist.md) says who may call it done. Through the first three phases the person's existing tooling does the running, in the same shape. From phase 4 on, Hive does.

Nothing is built yet, and every number on this page is an estimate. [Section 5](#5-estimates) says where the numbers come from and how far to trust them. They are replaced by measured ones as soon as phase 1 can measure.

<!-- generated:facts -->
- **55 blocks** in 4 phases, 9 waves. Another 16 blocks, of the phases 4 and 5, are [postponed](#postponed-phases) and in none of these figures. Size 489 units, of which 57 are fixes that daily use is expected to turn up.
- **978 agent-hours**, with a range of 651 to 1,639.
- **$9,760 in API-equivalent money** with tiers chosen by route, range $6,500 to $16,360. With every hour at `max`, as the work is done today: $13,690.
- **13.8 build days** with 24 agents at work while phase 1 is built and 10 after it, 19.7 with 10 throughout. On 10.0 of those days a phase is in use and waits for its acceptance.
- **60.5 h of the person's time**: gates, answers, sign-ins, and the acceptance of each phase.
<!-- /generated:facts -->

- [1. What a block is](#1-what-a-block-is)
- [2. Hive builds Hive](#2-hive-builds-hive)
- [3. The blocks](#3-the-blocks)
- [4. Waves and phases](#4-waves-and-phases)
- [5. Estimates](#5-estimates)
- [6. What the person does](#6-what-the-person-does)
- [7. Tests](#7-tests)
- [8. Decisions and open points](#8-decisions-and-open-points)
- [9. Keeping the plan](#9-keeping-the-plan)

## 1. What a block is

A block is the amount of work that one coordinator with a few workers finishes in about a day. It is one ticket and one run, and it ends in one merged change or a short series of them. It owns paths in the repository, and no block that is built beside it changes those paths.

| Part of the ticket | Holds |
|---|---|
| **brief** | the goal in one sentence, what is not in the block, the constraints, the checklist, and the references into these docs |
| **shape** | the swarm that delivers it, how many workers it can keep busy at once, the tiers, the paths it owns |
| **steps** | the work, cut into steps of reviewable size, each with a size |
| **tests** | the tests the block has to bring, by layer, and what differs on the three operating systems |
| **needs** | the tickets that have to be merged first, the ones it is joined with later, and what only the person can provide |
| **estimate** | size, agent-hours, cost, wall clock and the person's time, with a range |
| **open points** | questions, each with a recommendation. The recommendation is taken when the block starts, unless the person answered otherwise |

A checklist line names who may tick it, as on the [task and checklist](concepts/task-and-checklist.md) page. A script line that has to run on a real machine is written `node`.

| Checker | Means |
|---|---|
| `script` | a command decides, in CI or where the work runs |
| `verifier` | a reviewer in a fresh session decides, given the diff and the brief and never the conversation |
| `node` | a script decides on a real node of the test landscape. See [Testing](testing.md#real-machines) |
| `person` | only the person can say so |

<!-- generated:checkers -->
| Phase | a script | a verifier | a node | the person |
|---|---|---|---|---|
| **0 · Foundations** | 15 | 1 | 0 | 6 |
| **1 · See** | 53 | 4 | 4 | 14 |
| **2 · Steer** | 48 | 2 | 2 | 9 |
| **3 · Launch** | 60 | 1 | 3 | 8 |
| **4 · Spread** | 25 | 0 | 9 | 6 |
| **5 · Know** | 17 | 1 | 1 | 4 |
| **All** | **218** | **9** | **19** | **47** |
<!-- /generated:checkers -->

Each phase ends with its **acceptance**, the block that is done last whatever its number. Its checklist is the "Done when" cell of the [phase table](architecture.md#12-phases), and it is closed by use, not by tests. It also carries the budget for the fixes that daily use turns up, set at 15 % of the phase's size.

What [Later](later.md) describes is not in the plan: use by several people, teleport, remote control, and answering from outside the home. One part of it is: B71 attaches to a session of this node.

## 2. Hive builds Hive

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    T(["a ticket gets the label<br/>ready-for-agent"]) --> P["PLAN · code only<br/>dependencies merged? paths owned?<br/>open points answered?"]
    P --> S["SWARM block-delivery<br/>coordinator · developers in worktrees ·<br/>tester · review on developer.done"]
    S --> C{"script:<br/>checks green on<br/>the three systems?"}
    C -- no --> S
    C -- yes --> R["agent: review of the<br/>whole change,<br/>in a fresh session"]
    R --> N["script: checks on real nodes,<br/>where the block has them"]
    N --> G{"gate:<br/>merge?"}
    G -- "the person, or a<br/>standing rule" --> M["script: merge"]
    M --> U["script: label the tickets<br/>this block unblocked"]
```

Six of the eight steps call no model: a template that is one script, four scripts and a gate. That is the rule [code before models](architecture.md#2-principles), applied to Hive's own building.

### The definitions

They are sketches until [B11](#3-the-blocks) has fixed the formats. Block B51 turns them into this repository's `.hive/` folder.

```toml
# .hive/project.toml
name = "hive"

[tracker]
kind = "github"
repo = "roomler/hive"
trigger_label = "ready-for-agent"

[defaults]
swarm = "block-delivery"

[limits]
budget_per_run_usd = 700
```

```toml
# .hive/routes.toml

# Pins: where a wrong answer leaks a secret, loses a run or breaks an update on every node.
[[route]]
match = { paths = ["crates/hive-rules/src/sanitizer/**", "crates/hive-vault/**", "crates/hive-mcp/src/gateway/**", "crates/hive-orch/src/workflow/**", "crates/hive-router/src/accounts/**", "crates/hive/src/update/**"] }
tier  = "max"
why   = "secrets, durable state, logins and self-update: a mistake here is paid on every node"

# Contracts: every other block compiles against them.
[[route]]
match = { paths = ["crates/hive-core/**", "crates/*/src/contract/**"] }
tier  = "deep"
why   = "a contract that is wrong is wrong in forty blocks"

[[route]]
match = { role = "coordinator" }
tier  = "deep"

[[route]]
match = { role = "reviewer" }
tier  = "deep"
harness = "other-family"        # from phase 4 on, when a second harness is there

[[route]]
match = { role = "researcher" }
tier  = "standard"

[[route]]
match = { kind = "mechanical" }
tier  = "fast"

[[route]]
match = { kind = "bulk-read" }
tier  = "bulk"

[default]
tier = "standard"

[accounts]
allow = ["tag:hive"]
```

```yaml
# .hive/swarms/block-delivery.yaml
name: block-delivery
coordinator: { role: coordinator }
workers:
  - { role: developer,  max: 4, hosting: own-session, isolation: worktree }
  - { role: tester,     max: 1, hosting: own-session, isolation: worktree }
  - { role: researcher, max: 2, hosting: in-session }
verify:
  - { role: reviewer, on: developer.done }
limits: { depth: 2, concurrent: 5, budget_usd: 700, wall_clock: 12h }
```

```yaml
# .hive/workflows/block.yaml   (syntax not final)
name: block
trigger: { ticket: { label: ready-for-agent } }
inputs: [block]
steps:
  - id: ready
    template: { use: block-preflight }          # one script, no model
  - id: build
    swarm: { use: block-delivery, goal: "{{block.goal}} Tick every script line of the checklist." }
  - id: checks
    script: "just ci --wait {{build.branch}}"   # Windows, macOS and Linux
  - id: review
    agent: { role: reviewer, inputs: [build.diff, build.brief] }
  - id: nodes
    script: "just nodes-check {{block.id}}"     # passes at once for a block without the label
  - id: merge
    gate: { ask: "Merge {{block.id}}?", show: [review.findings, checks.result, nodes.report, build.cost] }
  - id: land
    script: "just land {{build.branch}}"
  - id: next
    script: "node plan/next.mjs {{block.id}}"   # labels the tickets this block unblocked
```

```yaml
# .hive/templates/block-preflight.yaml   (syntax not final)
# Before a block starts: are its dependencies merged, are its paths free, are its open points answered?
name: block-preflight
at: run.before_start
takes: [plan]
gives: [verdict]
ladder:
  - script: "just ready {{block.id}}"
limits: { timeout: 60s, on_fail: needs-you }
```

```yaml
# .hive/workflows/acceptance.yaml   (syntax not final)
name: acceptance
inputs: [phase, use_until]
steps:
  - id: built
    script: "node plan/next.mjs --phase-built {{phase}}"
  - id: use
    wait: { until: "{{use_until}}" }            # the phase in daily use
  - id: cells
    script: "just nodes-check --phase {{phase}}"
  - id: read
    agent: { role: analyst, brief: "Read the phase's runs against their tickets: cost and time against the estimates, findings still open." }
  - id: accept
    gate: { ask: "Is phase {{phase}} in daily use?", show: [read.report, cells.report] }
  - id: rebase
    script: "node plan/render.mjs"              # measured figures replace the plan's constants
```

The merge gate has no default. Merging is one of the things a person is always asked, unless they wrote a [standing rule](concepts/needs-you.md#standing-rules) for it. Block B51 proposes one: the merge of a block whose checklist has no person line, after green checks and a review with no severe finding.

### The roles

| Role | Tier | Does | Hosting |
|---|---|---|---|
| `coordinator` | `deep` | reads the ticket, turns its steps into tasks, starts workers, keeps the checklist | its own session |
| `developer` | `standard` | one step, in a worktree of its own, with its unit tests | its own session |
| `tester` | `standard` | the integration and end-to-end tests of the block, written from the brief and not from the code | its own session |
| `reviewer` | `deep` | a change it did not write, from the diff and the brief | its own session. Another harness family from phase 4 on |
| `researcher` | `standard` | reads a harness's or a library's documentation, and reports | inside the coordinator's session |
| `planner` | `deep` | asks what only the person can answer, when a brief has gaps | its own session, started by Hive |
| `analyst` | `deep` | reads a phase's runs against their tickets, at the acceptance | its own session |

A route can raise the tier of any of them. A developer who touches a pinned path runs at `max`.

### Who runs the work

Hive cannot run its own blocks before it exists. The shape is the same from the first block on. What changes is who holds it.

| While this is built | In use is | So the blocks are run by |
|---|---|---|
| Foundations and phase 1 | nothing yet | the person's existing tooling: a coordinator session with workers in worktrees |
| phase 2 | phase 1, as it is accepted | the same tooling. Hive observes: every block's cost, cache and waiting time is measured, and this plan is re-based on the figures |
| phase 3 | phases 1 and 2, as each is accepted | the same tooling at first, and, as the parts of phase 2 come into use, the same sessions, steered through Hive, with the old tooling switched off: placement by the routes above, rotation, budgets |
| phase 4 | phase 3, as it is accepted | Hive. The trigger label starts the `block` workflow. The first ticket that goes from label to merge is the acceptance of phase 3 |
| phase 5 | phase 4, as it is accepted | Hive, with workers on more than one node and a second harness for the review |

Each phase is therefore accepted on the building of the next one. While phase 4 is [postponed](#postponed-phases), phase 3 is the exception: it is accepted on the fixes and small changes that its days of use turn up. That is real work of the kind Hive was designed for: [an engineering programme](examples/engineering-program.md) with waves, gates and checks in the field. It follows from building ahead of the acceptances, which [section 4](#one-phase-ahead) describes. Under the stricter order a phase would be accepted while nothing of Hive is being built.

## 3. The blocks

Each block is a ticket in the tracker, in the milestone of its phase. The tables are generated from the plan's source.

| Column | Means |
|---|---|
| **Wave** | blocks of one wave can run side by side. See [section 4](#4-waves-and-phases) |
| **Starts after** | the blocks that have to be merged before this one begins |
| **Not before** | the gate of the block's phase: the contract freeze, or the acceptance of the phase two before its own. For phase 3 it is the freeze, [by a decision of the person](#phase-3-is-built-before-phase-1-is-accepted) |
| **Joins with** | the blocks this one is built against by contract and joined with when they are merged |
| **Size** | in units. One unit is a change of reviewable size and two agent-hours. See [section 5](#5-estimates) |
| **Cost** | API-equivalent money with tiers chosen by route, and its range |
| **Workers** | how many steps the block can keep busy at once |
| **Class** | how much of the block is unknown: A, B or C |

<!-- generated:blocks -->
### 0 · Foundations

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B01](https://github.com/roomler/hive/issues/1) | Workspace skeleton and path ownership | 0 | nothing |  |  | 3 | 6 | $66 ($46 to $86) | 2 | A |
| [B02](https://github.com/roomler/hive/issues/2) | CI on three systems | 1 | B01 |  |  | 6 | 12 | $125 ($86 to $195) | 3 | B |
| [B03](https://github.com/roomler/hive/issues/3) | Core types and events (hive-core) | 1 | B01 |  |  | 7 | 14 | $155 ($110 to $200) | 2 | A |
| [B04](https://github.com/roomler/hive/issues/4) | Interfaces: store, adapter, rule list, router | 2 | B03 |  |  | 5 | 10 | $110 ($77 to $145) | 2 | A |
| [B05](https://github.com/roomler/hive/issues/5) | API contract: resources, live stream, token | 2 | B03 |  |  | 4.5 | 9 | $99 ($69 to $130) | 2 | A |
| [B06](https://github.com/roomler/hive/issues/6) | Test kit: fake harness, golden logs, scenario runner (hive-testkit) | 2 | B03 |  | B04, B05 | 10 | 20 | $195 ($135 to $310) | 4 | B |
| [B07](https://github.com/roomler/hive/issues/7) | Walking skeleton and the contract freeze | 3 | B02, B04, B05, B06 |  |  | 5 | 10 | $110 ($77 to $175) | 2 | B |

7 blocks, size 40.5, 81 agent-hours, $855.

### 1 · See

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B08](https://github.com/roomler/hive/issues/8) | Event store on SQLite (hive-store) | 4 | B04 | B07 |  | 9 | 18 | $175 ($120 to $280) | 3 | B |
| [B09](https://github.com/roomler/hive/issues/9) | Ingest and the run tree | 4 | B04 | B07 | B08 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B10](https://github.com/roomler/hive/issues/10) | Projections: cost, cache, limits and time | 4 | B04 | B07 | B08, B09 | 10 | 20 | $195 ($135 to $250) | 3 | A |
| [B11](https://github.com/roomler/hive/issues/11) | Registry: definition files, versions and `hive check` (hive-registry) | 4 | B03 | B07 |  | 8 | 16 | $155 ($110 to $200) | 3 | A |
| [B12](https://github.com/roomler/hive/issues/12) | Claude Code adapter: hooks and status line | 4 | B06 | B07 | B09, B14, B15 | 11 | 22 | $225 ($135 to $450) | 4 | C |
| [B13](https://github.com/roomler/hive/issues/13) | Claude Code adapter: telemetry receiver and transcript importer | 4 | B06 | B07 | B09 | 9 | 18 | $185 ($110 to $370) | 3 | C |
| [B14](https://github.com/roomler/hive/issues/14) | Daemon and API server | 4 | B05 | B07 | B08, B09, B10 | 9 | 18 | $185 ($130 to $295) | 3 | B |
| [B15](https://github.com/roomler/hive/issues/15) | Command line | 4 | B05 | B07 | B14 | 6.5 | 13 | $125 ($88 to $165) | 3 | A |
| [B16](https://github.com/roomler/hive/issues/16) | Terminal cockpit | 4 | B05 | B07 | B14 | 8 | 16 | $145 ($100 to $235) | 3 | B |
| [B17](https://github.com/roomler/hive/issues/17) | Web shell and the Cockpit tab | 4 | B05 | B07 | B14 | 10 | 20 | $185 ($130 to $290) | 4 | B |
| [B18](https://github.com/roomler/hive/issues/18) | Execution graph tab | 4 | B05 | B07 | B14, B17 | 10 | 20 | $185 ($130 to $290) | 4 | B |
| [B19](https://github.com/roomler/hive/issues/19) | Router in shadow mode (hive-router) | 4 | B04 | B07 | B10, B11 | 7 | 14 | $135 ($95 to $175) | 2 | A |
| [B20](https://github.com/roomler/hive/issues/20) | Analyser: detectors and findings (hive-analyse) | 4 | B06 | B07 | B09, B10, B19 | 8 | 16 | $155 ($110 to $200) | 3 | A |
| [B21](https://github.com/roomler/hive/issues/21) | Telemetry out, as a standard | 4 | B04 | B07 | B09 | 4 | 8 | $77 ($54 to $125) | 2 | B |
| [B22](https://github.com/roomler/hive/issues/22) | Release v0: builds, per-user install, `hive doctor` | 4 | B02 | B07 | B12, B14, B15, B16, B17 | 7.5 | 15 | $155 ($92 to $310) | 3 | C |
| [B23](https://github.com/roomler/hive/issues/23) | Nightly lanes: soak, budgets, mutation, fuzzing, the coverage ledger | 4 | B02, B06 | B07 | B22, B25 | 7 | 14 | $135 ($95 to $215) | 3 | B |
| [B24](https://github.com/roomler/hive/issues/24) | Harness canary and live smoke | 5 | B12, B13 | B07 |  | 6 | 12 | $115 ($68 to $225) | 2 | C |
| [B25](https://github.com/roomler/hive/issues/25) | Test landscape and `hive-selftest` on real nodes | 4 | B06 | B07 | B22 | 8 | 16 | $165 ($99 to $330) | 3 | C |
| [B26](https://github.com/roomler/hive/issues/26) | Accept phase 1 · See | 5 | every block of phase 1 but B23, B24 |  |  | 26.5 | 53 | $540 ($325 to $1,080) |  | C |

19 blocks, size 172.5, 345 agent-hours, $3,380.

### 2 · Steer

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B27](https://github.com/roomler/hive/issues/27) | Project tree, seals and the project filter | 5 | B11 | B07 |  | 6 | 12 | $115 ($81 to $150) | 2 | A |
| [B28](https://github.com/roomler/hive/issues/28) | Interceptor: one handler, one ordered rule list (hive-rules) | 4 | B04 | B07 | B12, B14 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B29](https://github.com/roomler/hive/issues/29) | Vault: handles, backends and the matcher for known values (hive-vault) | 4 | B03 | B07 |  | 8 | 16 | $185 ($130 to $300) | 3 | B |
| [B30](https://github.com/roomler/hive/issues/30) | Sanitizer at the doors Hive owns | 5 | B04, B29 | B07 | B08, B12, B28 | 10 | 20 | $235 ($165 to $375) | 4 | B |
| [B31](https://github.com/roomler/hive/issues/31) | Accounts: profiles, the person's order, limits | 5 | B11 | B07 | B10, B12 | 8 | 16 | $185 ($130 to $300) | 3 | B |
| [B32](https://github.com/roomler/hive/issues/32) | Claude Code adapter: launch, steer, carry over | 4 | B06 | B07 | B12, B14 | 11 | 22 | $225 ($135 to $450) | 4 | C |
| [B33](https://github.com/roomler/hive/issues/33) | Inbox: needs-you items, ranking, answers, standing rules | 4 | B04 | B07 | B14, B28, B32 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B34](https://github.com/roomler/hive/issues/34) | Scheduler core: durable timers and Hive's own jobs | 4 | B04 | B07 | B08 | 6 | 12 | $115 ($81 to $150) | 2 | A |
| [B35](https://github.com/roomler/hive/issues/35) | Rotation: handoffs, packs and policy | 5 | B13, B32 | B07 | B28, B30, B31, B33, B34 | 10 | 20 | $195 ($115 to $385) | 4 | C |
| [B36](https://github.com/roomler/hive/issues/36) | Router: enforcement for workers, budgets, escalation | 5 | B19 | B07 | B27, B28, B31, B32 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B37](https://github.com/roomler/hive/issues/37) | Optimizer and proposals | 5 | B11 | B07 | B20, B27, B30, B32 | 9 | 18 | $170 ($120 to $270) | 3 | B |
| [B38](https://github.com/roomler/hive/issues/38) | Cockpit for steering | 5 | B15, B16, B17 | B07 | B31, B33, B35, B36, B37 | 10 | 20 | $185 ($130 to $290) | 4 | B |
| [B39](https://github.com/roomler/hive/issues/39) | Import and switch-off of the patch-work | 6 | B35 | B07 | B30, B38 | 6 | 12 | $115 ($69 to $230) | 2 | C |
| [B40](https://github.com/roomler/hive/issues/40) | Accept phase 2 · Steer | 7 | every block of phase 2, and B23, B24 of phase 1 | B26 |  | 21.5 | 43 | $435 ($260 to $875) |  | C |
| [B69](https://github.com/roomler/hive/issues/1025) | The conversation of a session, read live | 5 | B13, B15, B16, B17 | B07 | B14, B18, B29 | 9.5 | 19 | $195 ($135 to $310) | 3 | B |

15 blocks, size 139, 278 agent-hours, $2,820.

### 3 · Launch

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B41](https://github.com/roomler/hive/issues/41) | Toolbelt over MCP (hive-mcp) | 4 | nothing | B07 | B14, B32, B33, B42, B43 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B42](https://github.com/roomler/hive/issues/42) | Tasks, checklists and messages | 5 | B08 | B07 | B14, B33 | 6.5 | 13 | $125 ($88 to $165) | 3 | A |
| [B43](https://github.com/roomler/hive/issues/43) | Orchestrator: runs, swarms, worktrees (hive-orch) | 4 | nothing | B07 | B32, B36, B42, B46 | 12 | 24 | $230 ($160 to $370) | 4 | B |
| [B44](https://github.com/roomler/hive/issues/44) | Workflow engine | 5 | B11, B34 | B07 | B33, B43, B46 | 12 | 24 | $280 ($195 to $365) | 4 | A |
| [B45](https://github.com/roomler/hive/issues/45) | Planner | 5 | B11 | B07 | B31, B33, B43, B44, B46 | 10 | 20 | $195 ($135 to $310) | 3 | B |
| [B46](https://github.com/roomler/hive/issues/46) | Templates and the verifier | 5 | B11, B28 | B07 | B32 | 8 | 16 | $155 ($110 to $200) | 3 | A |
| [B47](https://github.com/roomler/hive/issues/47) | Schedules and loops | 5 | B34 | B07 | B31, B44, B45 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B48](https://github.com/roomler/hive/issues/48) | Tracker: tickets as triggers, publishing to a ticket (GitHub first) | 4 | nothing | B07 | B29, B30, B42, B44, B45 | 8 | 16 | $155 ($93 to $310) | 3 | C |
| [B49](https://github.com/roomler/hive/issues/49) | Analyser: diagnosis and proposals | 5 | B20 | B07 | B37, B44, B45, B46 | 8 | 16 | $150 ($105 to $240) | 3 | B |
| [B50](https://github.com/roomler/hive/issues/50) | Cockpit for launching | 4 | nothing | B07 | B38, B43, B44, B45, B46, B47, B49 | 10 | 20 | $185 ($130 to $290) | 4 | B |
| [B51](https://github.com/roomler/hive/issues/51) | Hive's own definitions: Hive builds Hive | 5 | B11 | B07 | B23, B43, B44, B45, B46, B48 | 5 | 10 | $110 ($77 to $175) | 2 | B |
| [B52](https://github.com/roomler/hive/issues/52) | Accept phase 3 · Launch | 8 | every block of phase 3 but B70, B71, and all that B40 starts after |  | B40 | 21.5 | 43 | $435 ($260 to $875) |  | C |
| [B70](https://github.com/roomler/hive/issues/1588) | Prompts, commands and keys in the conversation of a session | 6 | B69 | B07 | B14, B27, B28, B30, B32, B33, B36, B38 | 12.5 | 25 | $230 ($135 to $455) | 3 | C |
| [B71](https://github.com/roomler/hive/issues/1589) | Attach: the harness's own screen in the web UI | 6 | B69 | B07 | B14, B28, B30, B32, B33, B36, B38 | 7.5 | 15 | $155 ($92 to $310) | 2 | C |

14 blocks, size 137, 274 agent-hours, $2,710.

### 4 · Spread

Postponed on 2026-12-24, by a decision of the person. None of these blocks starts until the person takes the phase up again.

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B53](https://github.com/roomler/hive/issues/53) | Node agent: dial out, queue, forward | 8 | B14, B30, B32 | B40 |  | 12 | 24 | $245 ($150 to $495) | 4 | C |
| [B54](https://github.com/roomler/hive/issues/54) | Landscapes and routes | 8 | B11, B27 | B40 | B45, B53 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B55](https://github.com/roomler/hive/issues/55) | Connectors: tools that run where the system is reachable | 9 | B29, B41, B53 | B40 | B54 | 8 | 16 | $155 ($110 to $245) | 3 | B |
| [B56](https://github.com/roomler/hive/issues/56) | Generic ACP adapter (hive-acp) | 8 | B32 | B40 | B43 | 10 | 20 | $190 ($115 to $375) | 3 | C |
| [B57](https://github.com/roomler/hive/issues/57) | oh-my-pi adapter (hive-omp) | 9 | B56 | B40 |  | 7 | 14 | $130 ($79 to $265) | 2 | C |
| [B58](https://github.com/roomler/hive/issues/58) | Roomler as a landscape provider and a route kind | 9 | B53, B54 | B40 |  | 6 | 12 | $115 ($69 to $230) | 2 | C |
| [B59](https://github.com/roomler/hive/issues/59) | Landscape tab and `hive nodes` | 8 | B17 | B40 | B53, B54, B55 | 8 | 16 | $145 ($100 to $235) | 3 | B |
| [B60](https://github.com/roomler/hive/issues/60) | Packages, service modes, signing and self-update | 8 | B22 | B40 | B53 | 15 | 30 | $350 ($210 to $700) | 4 | C |
| [B61](https://github.com/roomler/hive/issues/61) | Placement across nodes and harnesses | 9 | B36, B53 | B40 | B54, B56 | 6 | 12 | $115 ($81 to $185) | 2 | B |
| [B62](https://github.com/roomler/hive/issues/62) | Accept phase 4 · Spread | 10 | every block of phase 4, and B70, B71 of phase 3 | B52 |  | 18 | 36 | $365 ($220 to $730) |  | C |

10 blocks, size 98, 196 agent-hours, $1,970.

### 5 · Know

Postponed on 2026-12-24, by a decision of the person. None of these blocks starts until the person takes the phase up again.

| # | Block | Wave | Starts after | Not before | Joins with | Size | Agent-hours | Cost (range) | Workers | Class |
|---|---|---|---|---|---|---|---|---|---|---|
| [B63](https://github.com/roomler/hive/issues/63) | Knowledge base: entries, index and the navigator (hive-kb) | 9 | B27, B30, B41 | B52 | B35 | 10 | 20 | $195 ($135 to $310) | 3 | B |
| [B64](https://github.com/roomler/hive/issues/64) | Relations and the knowledge graph | 10 | B63 | B52 | B54, B55 | 8 | 16 | $155 ($110 to $200) | 3 | A |
| [B65](https://github.com/roomler/hive/issues/65) | Memory: bounded, frozen, proposed and accepted | 10 | B37, B63 | B52 |  | 5 | 10 | $97 ($68 to $125) | 2 | A |
| [B66](https://github.com/roomler/hive/issues/66) | Brokered connections and the tool gateway | 10 | B29, B30, B41, B55 | B52 |  | 10 | 20 | $235 ($165 to $375) | 4 | B |
| [B67](https://github.com/roomler/hive/issues/67) | Knowledge tab and the secrets view | 9 | B18 | B52 | B63, B64, B66 | 9 | 18 | $165 ($115 to $265) | 3 | B |
| [B68](https://github.com/roomler/hive/issues/68) | Accept phase 5 · Know | 11 | every block of phase 5 | B62 |  | 9.5 | 19 | $195 ($115 to $385) |  | C |

6 blocks, size 51.5, 103 agent-hours, $1,030.
<!-- /generated:blocks -->

Two labels mark what [decisions D23 and D24](architecture.md#13-decisions) ask for:

<!-- generated:labelled -->
| Label | Means | Blocks | Which |
|---|---|---|---|
| `platform` | the block has work or tests that differ on Windows, macOS and Linux | 22 | [B02](https://github.com/roomler/hive/issues/2) [B06](https://github.com/roomler/hive/issues/6) [B07](https://github.com/roomler/hive/issues/7) [B08](https://github.com/roomler/hive/issues/8) [B09](https://github.com/roomler/hive/issues/9) [B12](https://github.com/roomler/hive/issues/12) [B13](https://github.com/roomler/hive/issues/13) [B14](https://github.com/roomler/hive/issues/14) [B16](https://github.com/roomler/hive/issues/16) [B22](https://github.com/roomler/hive/issues/22) [B25](https://github.com/roomler/hive/issues/25) [B29](https://github.com/roomler/hive/issues/29) [B32](https://github.com/roomler/hive/issues/32) [B43](https://github.com/roomler/hive/issues/43) [B46](https://github.com/roomler/hive/issues/46) [B47](https://github.com/roomler/hive/issues/47) [B53](https://github.com/roomler/hive/issues/53) [B56](https://github.com/roomler/hive/issues/56) [B60](https://github.com/roomler/hive/issues/60) [B69](https://github.com/roomler/hive/issues/1025) [B70](https://github.com/roomler/hive/issues/1588) [B71](https://github.com/roomler/hive/issues/1589) |
| `nodes` | a line of its checklist is ticked by a script on a real node | 15 | [B12](https://github.com/roomler/hive/issues/12) [B22](https://github.com/roomler/hive/issues/22) [B25](https://github.com/roomler/hive/issues/25) [B26](https://github.com/roomler/hive/issues/26) [B32](https://github.com/roomler/hive/issues/32) [B40](https://github.com/roomler/hive/issues/40) [B47](https://github.com/roomler/hive/issues/47) [B52](https://github.com/roomler/hive/issues/52) [B53](https://github.com/roomler/hive/issues/53) [B54](https://github.com/roomler/hive/issues/54) [B55](https://github.com/roomler/hive/issues/55) [B58](https://github.com/roomler/hive/issues/58) [B60](https://github.com/roomler/hive/issues/60) [B62](https://github.com/roomler/hive/issues/62) [B68](https://github.com/roomler/hive/issues/68) |
<!-- /generated:labelled -->

## 4. Waves and phases

### Contracts first

The plan starts narrow. Seven blocks build what every other block compiles against: the workspace with a folder for every later block, CI on the three systems, the core types and the one event shape, four interfaces, the API contract, and the test kit. The seventh joins them in one thin path from a hook to a printed tree, running on Windows, macOS and Linux, and then declares the **contract freeze**.

After the freeze a path under `contract/` changes only through a ticket of its own that the person approves. That is the price of the wide waves: a contract that moves under forty blocks stops all of them.

### Lanes and ownership

Every block owns paths, written down in one file, and a script fails a change that touches a path its block does not own. This is what lets blocks run side by side: two blocks that run at the same time meet only in the paths that the map shares, each under a rule of its own. A path that blocks hold in turn is worked on by one of them at a time. Inside a block the same holds one level down: each worker has a worktree and a step of its own.

The file is [`plan/owners.toml`](../plan/owners.toml), the ownership map. A ticket shows its block's part of it.

| A path | May be changed by |
|---|---|
| of one block | that block |
| held in turn by two blocks or more | each of them, one after the other and never side by side. The plan has to put one of them first: the later block starts after the earlier one, or it joins the earlier one and leaves the path alone until that one is merged. The map is refused where the plan does neither |
| shared among all, such as a page of these docs, a lock file, the snapshot of a log of the test kit or the list of the sketches of the docs | any block, under the rule the map gives for it |
| shared within a crate: its manifest, and the files that name the modules of a folder which several blocks fill | the blocks that own a path in that crate, under the rule the map gives for it, and B01 for what holds for every crate |
| that nobody owns, under a folder the map opens for new ground | the block that adds it to its own list in the map, as a part of its own change. It has to own a path in that crate already, or under `ui/` for a path of the web UI. New ground is a folder with a plain name, or a file of source code. A settings file is asked for |
| where the map has a folder, or under a file of the map | nobody. The map says what is a file and what is a folder, and a change does not make one of the other |
| under the name `node_modules`, wherever it stands | nobody. That folder is filled by an install, and the tools take their packages from the nearest one |
| of the plan: `plan/`, with the map and the scripts of the checks | B01, on a decision of the person. One script there is another block's: `plan/next.mjs` of B51, which the checks do not load |

A module that a block fills is a folder, and the file that names it is shared or belongs to the same block. The map is refused where that does not hold, because a block could then not plug its module in without a file of another block. A file beside a folder of its name is one module with that folder. Where a pattern of the map names the folder, the file goes with it and not with the block around the two.

What several blocks build on changes through a contract-change ticket and a change of its own: a contract after the freeze, a dependency of the workspace, a new crate, a command of the `justfile` for a block that does not hold that file in turn, and the map itself where a change is more than new ground for one block. Such a change is made in the name of the block that owns the path. For the workspace manifest, the `justfile`, the plan and the map that is B01. [`CONTRIBUTING.md`](../CONTRIBUTING.md) has the rules.

A command of the binary is a folder under `crates/hive/src/cli/`, and it belongs to the block whose task builds it. Five commands are written by one block and completed by another, and their folders are held in turn: `run`, `plan`, `nodes`, `search` and `secrets`. The block that builds what the command does writes it, and a cockpit block completes it. The commands of phase 1 are B15's, in a folder that B07 holds before it for the first of them, `tree`. Two of them, `accounts` and `inbox`, show more from phase 2 on, and the tasks of B31 and B33 name them. B38 makes that change to the commands and asks for the folders with a contract change when it starts. The open points of B31, B33 and B38 say so.

What a change touches is what merging it does to the branch that it is to be merged into, as that branch stands now. Git works that merge out without touching the checkout. Who owns a path is decided by the map of that branch, and not by the map as the change has it. A change can therefore not give itself the path of another block. A change that left the branch a while ago is held against the branch of today, and a change that takes back what another block merged is seen to touch those paths. B01 is the exception. It holds the map, so a change in its name is held against the map as that change wrote it, and its guard is the person, who approves every change that names B01.

The check runs the scripts of the checkout it is started in, so a change could pass by changing the check. CI therefore runs it from a checkout of the main branch, and on a pull request in a workflow that is itself taken from the main branch. The check answers for a change that lands as one merge, as a merge commit or as one commit with the same result. In the merge queue it runs once more, on the commit that is about to land against the commit that it lands on, and so catches what changed ahead of it in the queue. There GitHub runs the workflow file of the commit that lands, which is the change's own. For a change that edits the check or its workflow, the answer that counts is therefore the run on the pull request. Block B02 built both. [Testing](testing.md#the-workflows) says how they run, and what the required check of the queue does not prove.

A block's **workers** figure is the number of steps it can keep busy at once. It is a property of the work, not a wish.

### Starting after, and joining with

A block has two kinds of needs.

| Need | Means | Example |
|---|---|---|
| **starts after** | the other block is merged before this one begins | the SQLite store starts after the store interface |
| **joins with** | this block is built against the contract, with the in-memory or mock implementation, and is joined with the real one when that is merged. It may start before it and cannot finish before it | the command line is built against the mock API server and joined with the real daemon |

One acceptance joins another: B52 starts after all that B40 starts after, and is not closed before it. See [Days of use that overlap](#days-of-use-that-overlap).

Joins are what make a wave wide. They also move risk to the moment of joining, so each join ends with the block's end-to-end tests running against the real parts.

### One phase ahead

The phases of the [architecture](architecture.md#12-phases) stay as they are: each is useful alone, and each is switched on only when the one before it is in daily use. Phase 3 is the one exception: it may be switched on [while phase 2 has its days of use](#days-of-use-that-overlap). Building runs ahead of switching on, by one phase. A block is built once the phase two before its own is accepted. Two decisions made exceptions: the blocks of phase 3 [are built from the freeze on](#phase-3-is-built-before-phase-1-is-accepted), and B70 and B71 [wait for no phase](#two-blocks-that-wait-for-no-phase) to be used either.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    F["Foundations"] --> Z{{"contract freeze"}}
    Z --> B1["build 1 · See"] --> A1{{"accept 1"}}
    Z --> B2["build 2 · Steer"] --> A2{{"accept 2"}}
    A1 --> A2
    Z --> B3["build 3 · Launch"] --> A3{{"accept 3"}}
    A2 -. "closed first" .-> A3
    A2 --> B4["build 4 · Spread<br/>postponed"] --> A4{{"accept 4"}}
    A3 --> A4
    A3 --> B5["build 5 · Know<br/>postponed"] --> A5{{"accept 5"}}
    A4 --> A5
```

This is decision D25. It was the plan's proposal, and it was confirmed on 2026-12-05 with the instruction to put parallel work and speed first. The calendar below holds two alternatives for comparison: every phase built one ahead, which was the order until 2027-01-02, and one phase at a time.

Speed first did not move the gate by itself. Without it a block of phase 3 may start as soon as what it starts after is merged, and the calendar gains next to nothing by that. The days of use are what the calendar is made of, and no order of building shortens them. Building everything at once is also how the first Hive came to have a knowledge graph before it could show what a session cost.

What speed first does change is the width. The calendar below recommends a wide start, and says what still more width would buy.

### Postponed phases

On 2026-12-24 the person postponed the phases 4 and 5, which are B53 to B68: several machines, other agent programs and the knowledge base. They are postponed and not dropped. Their blocks keep their ids, their paths and their tickets, and the person takes a phase up again by a decision of their own.

The mark `postponed` on the phase in [`plan/rates.mjs`](../plan/rates.mjs) says so, and it is the only place that does so for the scripts. The figures at the top of this page, the waves, the calendar and the longest chain leave a postponed phase out, and `just ready` lets none of its blocks start. The other tables still list its blocks, and their totals count them. Taking a phase up again takes the mark off.

### Days of use that overlap

On the same day the person decided that the three days of use of phase 3 count within the week of phase 2. B52 may start as soon as every block of phase 3 but B70 and B71, and all that B40 starts after, is merged, so its three days may run inside the seven of B40. It still needs phase 2 accepted before it closes, and it is not closed before B40. Where phase 3 is built late in that week, the days that are left run on after it.

The price is that a problem in those days is harder to trace to one phase, because two are new at once. The exception holds for phase 3 alone. Phase 2 is still switched on only when phase 1 is in daily use.

### Two blocks that wait for no phase

On 2026-12-25 the person decided that the conversation with a live session comes before the rest of phases 2 and 3. So B70 and B71 wait for the acceptance of no phase, neither to be built nor to be used, though they stand in phase 3. The mark `noPhaseGate` on a block, with the day of the decision, says so for the scripts: its gate is the contract freeze. The acceptances wait for the same blocks as before.

The two need the simple conversation, which is a part of B32, B38 and B69, and not the whole of B32 and B38. So they start after B69 and join the other two: they are built against the contract, and joined as the parts land. The checklist line of B70 on a reached budget is ticked once budgets refuse.

### Phase 3 is built before phase 1 is accepted

On 2027-01-02 the person decided: "phase 3 work can start before accepted phase 1". Until then B41 to B51 waited for B26, the acceptance of phase 1. Now their gate is the contract freeze. What each of them starts after has to be merged first, as before.

Five of them started after blocks of phase 2 that were still open. Asked on the same day whether those five may be built meanwhile, the person answered: "yes to the five blocks and test repo, keep pushing through". So they now [join](#starting-after-and-joining-with) those blocks: B43 joins B32 and B36, B45 joins B31, B48 joins B29 and B30, B49 joins B37, and B50 joins B38. Each is built against the contract, and is finished only when what it joins is merged.

B41, the tools for agents, started after B14, the daemon, whose ticket was still open. Asked whether it may be built meanwhile as well, the person answered on the same day: "yes to the tools for agents, keep pushing through". So B41 joins B14 in the same way.

These decisions are about building alone. Phase 2 is still switched on only when phase 1 is in daily use, and phase 3 only after that, [in the days of use of phase 2](#days-of-use-that-overlap) at the earliest. The acceptances B26, B40 and B52 wait for the same blocks as before. B70 and B71 keep the wider exception above: they wait for no phase to be used either.

The mark `builtFromFreeze` on the phase in [`plan/rates.mjs`](../plan/rates.mjs), with the day of the decision, says so for the scripts. The [dates held to](#the-dates-held-to) are not moved by it. The price is that agents who build phase 3 are not at work on what the acceptance of phase 1 or 2 waits for.

### The waves

A wave is the set of blocks that can start at the same step: everything they start after, and their gate, is in an earlier wave. Blocks of one wave can run side by side. B52 stands in the wave after B40, because it closes after it.

<!-- generated:waves -->
| Wave | Blocks | Which | Agent-hours |
|---|---|---|---|
| 0 | 1 | [B01](https://github.com/roomler/hive/issues/1) | 6 |
| 1 | 2 | [B02](https://github.com/roomler/hive/issues/2) [B03](https://github.com/roomler/hive/issues/3) | 26 |
| 2 | 3 | [B04](https://github.com/roomler/hive/issues/4) [B05](https://github.com/roomler/hive/issues/5) [B06](https://github.com/roomler/hive/issues/6) | 39 |
| 3 | 1 | [B07](https://github.com/roomler/hive/issues/7) | 10 |
| 4 | 26 | [B08](https://github.com/roomler/hive/issues/8) [B09](https://github.com/roomler/hive/issues/9) [B10](https://github.com/roomler/hive/issues/10) [B11](https://github.com/roomler/hive/issues/11) [B12](https://github.com/roomler/hive/issues/12) [B13](https://github.com/roomler/hive/issues/13) [B14](https://github.com/roomler/hive/issues/14) [B15](https://github.com/roomler/hive/issues/15) [B16](https://github.com/roomler/hive/issues/16) [B17](https://github.com/roomler/hive/issues/17) [B18](https://github.com/roomler/hive/issues/18) [B19](https://github.com/roomler/hive/issues/19) [B20](https://github.com/roomler/hive/issues/20) [B21](https://github.com/roomler/hive/issues/21) [B22](https://github.com/roomler/hive/issues/22) [B23](https://github.com/roomler/hive/issues/23) [B25](https://github.com/roomler/hive/issues/25) [B28](https://github.com/roomler/hive/issues/28) [B29](https://github.com/roomler/hive/issues/29) [B32](https://github.com/roomler/hive/issues/32) [B33](https://github.com/roomler/hive/issues/33) [B34](https://github.com/roomler/hive/issues/34) [B41](https://github.com/roomler/hive/issues/41) [B43](https://github.com/roomler/hive/issues/43) [B48](https://github.com/roomler/hive/issues/48) [B50](https://github.com/roomler/hive/issues/50) | 438 |
| 5 | 17 | [B24](https://github.com/roomler/hive/issues/24) [B26](https://github.com/roomler/hive/issues/26) [B27](https://github.com/roomler/hive/issues/27) [B30](https://github.com/roomler/hive/issues/30) [B31](https://github.com/roomler/hive/issues/31) [B35](https://github.com/roomler/hive/issues/35) [B36](https://github.com/roomler/hive/issues/36) [B37](https://github.com/roomler/hive/issues/37) [B38](https://github.com/roomler/hive/issues/38) [B42](https://github.com/roomler/hive/issues/42) [B44](https://github.com/roomler/hive/issues/44) [B45](https://github.com/roomler/hive/issues/45) [B46](https://github.com/roomler/hive/issues/46) [B47](https://github.com/roomler/hive/issues/47) [B49](https://github.com/roomler/hive/issues/49) [B51](https://github.com/roomler/hive/issues/51) [B69](https://github.com/roomler/hive/issues/1025) | 321 |
| 6 | 3 | [B39](https://github.com/roomler/hive/issues/39) [B70](https://github.com/roomler/hive/issues/1588) [B71](https://github.com/roomler/hive/issues/1589) | 52 |
| 7 | 1 | [B40](https://github.com/roomler/hive/issues/40) | 43 |
| 8 | 1 | [B52](https://github.com/roomler/hive/issues/52) | 43 |
| none, postponed | 16 | [B53](https://github.com/roomler/hive/issues/53) [B54](https://github.com/roomler/hive/issues/54) [B55](https://github.com/roomler/hive/issues/55) [B56](https://github.com/roomler/hive/issues/56) [B57](https://github.com/roomler/hive/issues/57) [B58](https://github.com/roomler/hive/issues/58) [B59](https://github.com/roomler/hive/issues/59) [B60](https://github.com/roomler/hive/issues/60) [B61](https://github.com/roomler/hive/issues/61) [B62](https://github.com/roomler/hive/issues/62) [B63](https://github.com/roomler/hive/issues/63) [B64](https://github.com/roomler/hive/issues/64) [B65](https://github.com/roomler/hive/issues/65) [B66](https://github.com/roomler/hive/issues/66) [B67](https://github.com/roomler/hive/issues/67) [B68](https://github.com/roomler/hive/issues/68) | 299 |
<!-- /generated:waves -->

### The calendar

A build day is twelve hours in which agents run and the person is within reach. The calendar is computed, not drawn: a block takes a fixed hour and a half for its plan, its last review and its gate, plus its steps spread over its workers, and an acceptance takes at least the days of use its phase asks for. A day in which two phases are in use counts once. When more blocks are ready than there are agents, the block with the longest chain of work behind it goes first.

The first column of figures is the order that was decided. The two after it are the alternatives: every phase one ahead, with phase 3 behind the acceptance of phase 1, and one phase at a time. The last column is the share of the width that is occupied over the whole calendar, the days of use included. The row in bold is the calendar the plan recommends.

<!-- generated:calendar -->
| Agents at work at once | Build days, as decided (D25) | Every phase one ahead | One phase at a time | Agent slots in use |
|---|---|---|---|---|
| 6 throughout | 31.3 | 31.0 | 36.9 | 74 % |
| 10 throughout | 19.7 | 18.8 | 26.6 | 71 % |
| 16 throughout | 14.8 | 14.7 | 22.0 | 59 % |
| 24 throughout | 13.8 | 13.8 | 19.9 | 42 % |
| 16 while phase 1 is built, then 10 | 15.3 | 14.9 | 24.7 | 72 % |
| **24 while phase 1 is built, then 10** | **13.8** | 13.9 | 23.8 | 65 % |
| no limit | 13.9 | 13.9 | 19.8 | at most 107 at once |
<!-- /generated:calendar -->

<!-- generated:phaseDays -->
With 24 while phase 1 is built, then 10:

| Phase | Building starts on day | Built on day | In daily use on day |
|---|---|---|---|
| **0 · Foundations** | 0.0 | 2.2 | 2.2 (the freeze) |
| **1 · See** | 2.2 | 5.4 | 6.8 |
| **2 · Steer** | 3.7 | 5.9 | 13.8 |
| **3 · Launch** | 4.3 | 9.5 | 13.8 |

With 10 agents throughout:

| Phase | Building starts on day | Built on day | In daily use on day |
|---|---|---|---|
| **0 · Foundations** | 0.0 | 2.5 | 2.5 (the freeze) |
| **1 · See** | 2.5 | 9.3 | 10.3 |
| **2 · Steer** | 5.3 | 12.7 | 19.7 |
| **3 · Launch** | 5.9 | 15.1 | 19.7 |
<!-- /generated:phaseDays -->

What the calendar says:

<!-- generated:reading -->
- **The calendar is mostly days of use.** On 10.0 of the 13.8 days a phase is in use and waits for its acceptance. No number of agents and no order of building shortens them: with no limit on agents the calendar still takes 13.9 days.
- **Width pays while phase 1 is built, and hardly after it.** Wave 4, the first after the freeze, has 26 blocks. With 24 agents until phase 1 is built and 10 after it, the calendar is 13.8 days: 5.9 days less than with 10 agents throughout, and 0.0 more than with 24 throughout. More agents than that buy 0.0 days at most.
- **Building ahead of the acceptances saves 6.9 days** at 10 agents against one phase at a time, 26 % of that calendar.
- **Building phase 3 from the freeze on has it built earlier, and hardly in use earlier.** In the recommended calendar phase 3 is built on day 9.5, against day 10.9 if it waited for the acceptance of phase 1, and the calendar takes 13.8 days against 13.9. Over the rows of the table the calendar is at most 0.1 days shorter for it, and at most 0.9 days longer: a block of phase 3 holds agents that an acceptance is waiting for, and its phase is switched on no earlier.
- **The wide stretch is short and dense.** It runs from the freeze on day 2.2 to day 5.4. In those 3.2 days about 527 agent-hours are worked, 165 a day against 71 a day over the whole calendar, and 30 blocks with 22.5 h of the person's time come to their gates. With 10 agents throughout, the same building takes 6.8 days.
<!-- /generated:reading -->

The width is bounded from outside, by three things the calendar does not model: the limits of the person's accounts, the hours the person has for gates, and CI. The recommended row asks the most of all three in the wide stretch, and nothing has measured yet whether the accounts carry that many agents at once. Phase 1 is the first thing that can.

So the width is a setting and not a commitment. Where a limit or the person's day is reached first, fewer blocks start at once and the calendar moves toward the row for ten agents throughout. No block and no ticket changes with it. Ten agents is a width one person can still follow, which is why the plan returns to it once phase 1 is built.

The longest chain, with no limit on width:

<!-- generated:longest -->
[B01](https://github.com/roomler/hive/issues/1) (0.4 d), then [B03](https://github.com/roomler/hive/issues/3) (0.7 d), then [B04](https://github.com/roomler/hive/issues/4) (0.5 d), then [B06](https://github.com/roomler/hive/issues/6) (0.7 d), then [B07](https://github.com/roomler/hive/issues/7) (0.5 d), then [B08](https://github.com/roomler/hive/issues/8) (0.6 d), then [B09](https://github.com/roomler/hive/issues/9) (0.7 d), then [B10](https://github.com/roomler/hive/issues/10) (0.9 d), then [B14](https://github.com/roomler/hive/issues/14) (1.1 d), then [B15](https://github.com/roomler/hive/issues/15) (1.2 d), then [B12](https://github.com/roomler/hive/issues/12) (1.4 d), then [B22](https://github.com/roomler/hive/issues/22) (1.6 d), then [B25](https://github.com/roomler/hive/issues/25) (1.7 d), then [B26](https://github.com/roomler/hive/issues/26) (3 days of use), then [B40](https://github.com/roomler/hive/issues/40) (7 days of use).

The building on this chain takes 3.9 days. The other 10 days are days of use.
<!-- /generated:longest -->

### The dates held to

The calendar above is an estimate in build days, and it stays one. On 2026-12-17 the person committed to dates for the phases, and the plan holds to them. They are not estimates: where the work runs slower, it is caught up by working wider or in another way. The coordinator says a slip early, with its numbers. The milestones of the tracker carry the same dates.

On 2026-12-25 the person moved the dates of phases 1 to 3 and gave B70 and B71 dates of their own. Later on the same day the person put the conversation with a live session first, and moved the dates of phases 2 and 3 and of the two blocks once more. The table holds the dates that came of it, and those of the two blocks stand below it. The pace and the catch-up below the table are those of 2026-12-17 and 2026-12-18, on which the first dates were set.

Phases 4 and 5 have been [postponed](#postponed-phases) since 2026-12-24, and have no date until the person takes them up again. The estimates are those of the calendar as it stood on 2026-12-17, before that decision.

| A phase in daily use | Its acceptance | The date held to | The estimate, in calendar days from the start of the work on 2026-12-05 |
|---|---|---|---|
| **1 · See** | B26 done | 2026-12-30 | 2026-12-11 |
| **2 · Steer** | B40 done | 2027-01-20 | 2026-12-18 |
| **3 · Launch** | B52 done | 2027-01-21 | 2026-12-21 |
| **4 · Spread** | B62 done | none, postponed | 2026-12-25 |
| **5 · Know** | B68 done | none, postponed | 2026-12-27 |

The blocks of phase 1 that B26 starts after are closed before B26 starts, early enough that its three days of use end by the date of phase 1.

The dates follow from the pace that was measured, and not from the plan's. On 2026-12-17, seven days after the freeze, about 87.5 of the 142.5 units planned for B08 to B25 before 2026-12-16 had landed: 12.5 units a calendar day, against about 70 a day that the calendar assumed in the wide stretch after the freeze. 43 of 86 reviews in a fresh session sent a change back, 50 %, and 9 of the 11 reviews of a change of more than 1,500 lines. Landing a change took about 50 minutes at the median. Agent-hours were not recorded, so the effort per unit is not measured yet. B26's step of re-basing measures it.

The dates hold only with the catch-up that was decided with them, from 2026-12-18: phase 2's ready blocks built beside phase 1, every block of phase 1 that is still open staffed, changes of about 1,500 lines at most, and landing in more than one lane. Three things moved out of the way of B26 on the same day. B23 is built beside phase 2 and closed before B40. The seven nights in a row of B24 may run inside the three days of use of B26, and B24 is closed before B40. The person lines of B12, B13, B16, B17 and B20 are judged inside those three days, and not before each of those blocks closes. On 2026-12-18 the coordinator settled what the person's word "per your recommendation" carries with it. The `justfile` is held by B22, then B25, then B23, so that B25 no longer waits for B23 and B23 is off the way of B26. The kill test of B08 a thousand rounds a night moves to B23 and holds before B40, and B08 closes on its other lines. B18 closes on its own canvas: the pick of a library is no gate of it, and the page of its spike stays for a later pick. The tables of [section 3](#3-the-blocks) show what B26 and B40 start after, and the longest chain above no longer runs through B23.

The conversation with a live session comes in three steps:

- **The simple conversation is aimed at 2026-12-31.** In the terminal UI and in the web UI the person launches a session, writes a prompt to it, reads each reply as a whole message, answers what it asks, interrupts it and stops it. It is a part of B32, B38 and B69 and no block of its own.
- **B70 is done by 2027-01-10**, in both surfaces: the commands, the skills and the keys of the harness, files by `@`, the permission mode, and answers in parts.
- **B71 is done by 2027-01-14**: the harness's own screen in the web UI. It follows B70 by its date alone, and may begin beside the end of it.

Budgets that refuse, runs that start by themselves and templates wait for it, which is why phases 2 and 3 are accepted later than the first decision of that day had it.

B70 and B71 joined phase 3 on 2026-12-25, on a decision of the person. B52 waits for neither, so no date of phases 1 to 3 rests on them. B62 waits for both. Their dates are the dates of no phase, and they [wait for the acceptance of none](#two-blocks-that-wait-for-no-phase).

## 5. Estimates

### The method

**The unit.** A step is sized in units. One unit is a change of reviewable size: about 350 added lines, tests included.

The figure behind it comes from a month of engineering work on another project of the same person, done with the tooling Hive replaces. The merged changes of that month added about 300 lines at the median and about 700 on average. Agents needed 4.8 hours for 1,000 added lines over the whole month, and between 2.6 and 7.8 hours in single weeks. At the month's rate 350 lines take 1.7 hours. A unit is set to **two agent-hours**, and the spread of the weeks is the reason every figure here has a range.

An agent-hour is an hour in which an agent's session was active: a model answering or a tool running. Time spent waiting for a worker or for the person is not counted.

The plan's 600 units are then about 600 changes of that size, and some 200,000 added lines with tests and fixtures.

**The rates.** Cost is [API-equivalent money](concepts/cost.md): what the tokens would cost at list prices. On a subscription account the same work is a share of a limit, not a payment.

| Tier | Per agent-hour | Where the figure comes from |
|---|---|---|
| `max` | $14 | measured. The five stages that ran on the strongest model at its highest effort in [the content production example](examples/content-production.md#the-measured-day) cost $15.0 per agent-hour. The month above gave a little over $13 |
| `deep` | $12 | assumed: the same model one effort level down |
| `standard` | $10 | measured on the mid-priced model, at its highest effort: $10.7 per agent-hour in the same example, about $9 over the month. Medium effort, which is what the tier means, is not measured yet. The figure is probably high |
| `fast`, `bulk` | $1.50 | derived from list prices of a small model, tripled for slower progress |

**The mix.** A block's agent-hours are spread over tiers by the kind of block. The router decides per session. These are the planning shares.

<!-- generated:mixes -->
| Kind of block | Share of its agent time per tier | Per agent-hour | Blocks |
|---|---|---|---|
| `standard` | deep 25 %, standard 65 %, fast 10 % | $9.65 | 31 |
| `contract` | deep 70 %, standard 25 %, fast 5 % | $10.97 | 6 |
| `critical` | max 40 %, deep 25 %, standard 30 %, fast 5 % | $11.68 | 6 |
| `platform` | deep 35 %, standard 60 %, fast 5 % | $10.27 | 10 |
| `ui` | deep 20 %, standard 65 %, fast 15 % | $9.13 | 8 |
| `research` | deep 35 %, standard 50 %, bulk 15 % | $9.42 | 5 |
| `accept` | deep 50 %, standard 40 %, fast 10 % | $10.15 | 5 |
<!-- /generated:mixes -->

**The range.** Each block has a class that says how much of it is unknown.

<!-- generated:classes -->
| Class | The block is | Range around the likely figure | Blocks |
|---|---|---|---|
| **A** | code over frozen contracts, tested by replay | 70 % to 130 % | 16 |
| **B** | integration, a surface, or work that differs per operating system | 70 % to 160 % | 34 |
| **C** | depends on a harness's behaviour, real machines, signing or another product | 60 % to 200 % | 21 |
<!-- /generated:classes -->

**Acceptance.** An acceptance block carries its own steps and, on top, 15 % of the size of its phase for what daily use turns up.

**Wall clock.** An hour and a half per block for the plan, the last review and the gate, plus 1.8 hours per unit divided by the workers the block can keep busy. A block that is joined with a later one takes two more hours when that one arrives.

### The totals

<!-- generated:summary -->
| Phase | Blocks | Size | Agent-hours (range) | Cost by tier (range) | Cost at `max` throughout | The person |
|---|---|---|---|---|---|---|
| **0 · Foundations** | 7 | 40.5 | 81 (57 to 118) | $855 ($600 to $1,240) | $1,130 | 4 h |
| **1 · See** | 19 | 172.5 | 345 (228 to 583) | $3,380 ($2,230 to $5,730) | $4,830 | 19 h |
| **2 · Steer** | 15 | 139 | 278 (185 to 476) | $2,820 ($1,880 to $4,830) | $3,890 | 22 h |
| **3 · Launch** | 14 | 137 | 274 (182 to 462) | $2,710 ($1,800 to $4,560) | $3,840 | 15 h |
| **4 · Spread**, postponed | 10 | 98 | 196 (124 to 368) | $1,970 ($1,240 to $3,710) | $2,740 | 18 h |
| **5 · Know**, postponed | 6 | 51.5 | 103 (70 to 165) | $1,030 ($705 to $1,660) | $1,440 | 7.5 h |
| **All** | **71** | **638.5** | **1,277** (845 to 2,172) | **$12,770** ($8,450 to $21,720) | **$17,880** | **86 h** |
| **All but the postponed** | **55** | **489** | **978** (651 to 1,639) | **$9,760** ($6,500 to $16,360) | **$13,690** | **60.5 h** |
<!-- /generated:summary -->

<!-- generated:tiers -->
| Tier | Per agent-hour | Agent-hours | Share | Cost |
|---|---|---|---|---|
| `max` | $14 | 50 | 4 % | $705 |
| `deep` | $12 | 413 | 32 % | $4,950 |
| `standard` | $10 | 693 | 54 % | $6,930 |
| `fast` | $1.50 | 109 | 9 % | $165 |
| `bulk` | $1.50 | 12 | 1 % | $18 |
| **All** |  | **1,277** | 100 % | **$12,770** |
<!-- /generated:tiers -->

"Cost at `max` throughout" is what the same hours cost when every one of them runs on the top tier, which is how this work is done today. The difference between the two columns is what the routes are expected to save, and phase 2 checks that expectation against a measurement.

### How far to trust it

- **The sum is better than its parts.** A single block can be off by half or by a factor of two. Over a phase the errors partly cancel.
- **The constant is one number, on purpose.** Fitting agent-hours against changes and lines per day gave nothing usable for the measured month. Sessions are long, changes come in bursts, and a day's lines say little about a day's hours. One constant with an honest range is what the data supports.
- **The tier shares assume that a cheaper tier needs no more hours.** That is not known. The [router page](concepts/router.md) says the same: cost per completed task is the only number that settles it. Until phase 2 has measured it, "at `max` throughout" is the figure to budget with.
- **Blocks of class C depend on things the plan cannot see**: a harness's next version, endpoint protection on a real laptop, a notarisation service, another product's command line.
- **The sample is another project.** It was a mature codebase being reworked. Hive is new code on a design that has not met a compiler yet. New code is usually quicker to write and slower to get right, and the plan cannot say which effect wins before phase 1 is built.

### What is not in the totals

- The person's time. It is in [section 6](#6-what-the-person-does).
- CI. Hosted runners cost nothing for a public repository.
- The nightly live smoke on an API account: about a dollar a night.
- Signing identities for Windows and macOS, if the ones that exist are not used.

### Re-basing

The plan is computed from [`plan/rates.mjs`](../plan/rates.mjs) and the blocks under [`plan/blocks/`](../plan/blocks/). After each acceptance the measured agent-hours and cost per block replace the constants, the page and the open tickets are rendered again, and the estimate of every block still open changes with them. From phase 3 on, the [planner](concepts/planner.md#learning-from-earlier-runs) does the same for every run: it estimates from earlier runs of the same definition.

## 6. What the person does

Agents do the building. The person decides, signs in, and uses what was built.

| Only the person can | Where |
|---|---|
| approve the contracts and declare the freeze | B03, B04, B05, B07 |
| answer the open points, or let the recommendations stand | every ticket |
| decide the merge of a block, until a standing rule does | every ticket |
| sign in a profile on a node, and say which accounts Hive may use | B12, B31, B53, B56 |
| read the vendors' terms again before phase 2 | B31 |
| provide signing identities, an API account with a cap, a sandbox repository and its token | B24, B48, B60 |
| name the nodes of the test landscape and switch command execution on for each | B25 |
| use each phase, and say when it is in daily use | B26, B40, B52, B62, B68 |

<!-- generated:person -->
| Phase | On its blocks | On its acceptance | Together | Checklist lines only the person can tick |
|---|---|---|---|---|
| **0 · Foundations** | 4 h |  | 4 h | 6 |
| **1 · See** | 13 h | 6 h | 19 h | 14 |
| **2 · Steer** | 12 h | 10 h | 22 h | 9 |
| **3 · Launch** | 9 h | 6 h | 15 h | 8 |
| **4 · Spread** | 10 h | 8 h | 18 h | 6 |
| **5 · Know** | 3.5 h | 4 h | 7.5 h | 4 |
| **All** |  |  | **86 h** | 47 |
<!-- /generated:person -->

The figure for a block is the time for its gates and answers. The figure for an acceptance is the time the acceptance itself takes, not the days of ordinary work during which the phase is in use.

## 7. Tests

Every block brings its tests, and a block of phase 1 or later is not accepted into the plan without an integration or an end-to-end test. No test calls a model, apart from the nightly canary and smoke, which run one small real session under a cap. The strategy, the test kit, the three operating systems and the real nodes are described on the [Testing](testing.md) page.

<!-- generated:tests -->
| Phase | static | unit | property | contract | replay | snapshot | component | integration | end to end | node | live | soak | fuzz | mutation | all |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **0 · Foundations** | 4 | 2 | 3 | 2 |  |  |  | 3 | 1 |  | 1 |  |  |  | 16 |
| **1 · See** | 2 | 7 | 9 | 2 | 4 | 3 | 2 | 16 | 9 | 3 | 2 | 2 | 2 | 2 | 65 |
| **2 · Steer** |  | 11 | 12 | 1 | 1 | 2 | 2 | 13 | 10 | 1 | 2 |  |  | 3 | 58 |
| **3 · Launch** | 1 | 8 | 8 | 2 | 2 | 2 | 3 | 11 | 12 | 1 | 3 |  |  | 1 | 54 |
| **4 · Spread** |  | 3 | 4 | 2 | 1 | 1 | 1 | 8 | 5 | 6 | 3 |  |  |  | 34 |
| **5 · Know** |  | 4 | 4 |  |  | 1 | 1 | 4 | 4 | 1 | 1 |  |  | 1 | 21 |
| **All** | **7** | **35** | **40** | **9** | **8** | **9** | **9** | **55** | **41** | **12** | **12** | **2** | **2** | **7** | **248** |
<!-- /generated:tests -->

The numbers count the tests each block names in its ticket, by layer. Each stands for a suite, not for a single case.

## 8. Decisions and open points

### Decided with the plan

The plan first took eight rows of the [decision table](architecture.md#13-decisions) as written, while they were still open. The person confirmed all eight on 2026-12-05, together with three smaller points. The last column is the first block that depends on each.

| Decision | Decided | First block |
|---|---|---|
| D3 · binaries | one, with modes | B01 |
| D4 · definition formats | TOML, YAML, Markdown with front matter | B11 |
| D6 · harness bindings | Hive's own thin parsers | B12 |
| D7 · phase 1: build or adopt | build the ingest | B09 |
| D9 · model gateway | none, with a slot left | B36 |
| D10 · use by several people | not built. The seams are kept | B03 and B05 |
| D12 · relation to Roomler | a landscape provider and a route kind, through its command line and API only | B58. The test kit already calls its command line from B25 on, under D24 |
| D25 · order of building | parallel work and speed first: one phase ahead, and phase 3 from the freeze on since 2027-01-02, at the widest width that still pays | every block of phase 2 |
| Two crates join the code layout | `hive-registry` and `hive-testkit` | B01 |
| `between_subscriptions` | asks once per window, not once per agent | B31 |
| The library that draws the graphs | a spike on the twelve-hour sample decides | B18 |

### What the person provides or settles

The person has said that what the blocks need will be provided. Each ticket names it under its needs. A block whose needs are missing waits, and the other blocks of its wave go on. Its phase cannot be accepted without it.

| Point | Recommendation | Block |
|---|---|---|
| The merge queue and the repository's settings for checks | on | B02 |
| Signing identities for Windows and macOS | the ones already used for Roomler's daemon | B60 |
| The oldest supported version of each system | Windows 10 22H2, macOS 14 on Apple silicon, Linux with glibc 2.35 | B22 |
| An API account with a daily cap for the live smoke | one US dollar a night | B24 |
| The Roomler organisations and nodes of the test landscape | the person's own for nodes in daily use, one of throwaway virtual machines for destructive checks | B25 |
| The reviewed mock as the reference for the web UI, inside the repository | yes, after a check that its sample data holds no real name | B17 |
| The accounts file, and the vendors' terms read again | when the block starts, before anything of phase 2 is switched on | B31 |
| A sandbox repository and a token for the tracker's end-to-end tests | one repository, with the rights the ticket lists. The repository exists since 2027-01-02, and the token is still to come | B48 |
| Standing rules for merges in this repository | only for blocks whose checklist has no person line | B51 |
| The two agents the generic ACP adapter is confirmed against | the ones the person already uses | B56 |
| How many agents run at once in the wide stretch | as many as the accounts and the person's day carry, up to the recommended row of [the calendar](#the-calendar) | the blocks of wave 4 |

Every ticket lists its own open points as well. Most of them are engineering choices with an obvious default, and the default is taken when the block starts.

## 9. Keeping the plan

The plan lives in the repository, next to what it plans.

```text
plan/
  rates.mjs        the planning constants: the unit, the rates, the mixes, the ranges
  blocks/          the blocks, one file per phase
  owners.toml      the ownership map: the paths of every block, and the shared paths with their rules
  lib.mjs          checks the blocks and computes sizes, cost, waves and the calendar
  owner.mjs        the rules of the ownership map
  owners.mjs       holds a change against the map, and the map against the plan, the tree and the manifests
  ready.mjs        says whether a block may start
  render.mjs       writes the generated tables of this page and of the testing page
  ticket.mjs       renders a block as the text of its ticket
  tickets.mjs      creates and updates the tickets, labels and milestones in the tracker
  tickets.json     which block is which ticket
```

| To | Run |
|---|---|
| check the plan and write the tables | `node plan/render.mjs` |
| fail when a page is out of date | `node plan/render.mjs --check`, or `just docs-check` |
| hold a change against the ownership map | `node plan/owners.mjs check B08`, or `just owners B08` |
| check the map against the plan and the tree, and every line of the manifests of the crates | `node plan/owners.mjs lint` |
| see whether a block may start | `node plan/ready.mjs B08`, or `just ready B08` |
| see the tickets as text, without touching the tracker | `node plan/tickets.mjs --dry <folder>` |
| see which tickets the tracker shows otherwise than the plan has them | `node plan/tickets.mjs --check` |
| create or update labels, milestones, tickets and their relations | `node plan/tickets.mjs --all` |

A block is changed in its source file, never in its ticket. The tracker shows the plan. It does not hold it.

The tickets are brought up to date from the main branch, after a change to the plan is merged. The script asks the tracker what each ticket shows and how the tickets are related. It writes only the tickets that differ and makes only the relations that are missing, so it keeps no record of its last run. `plan/tickets.json` says which block is which ticket and changes when a ticket is created, at no other time. A run that creates no ticket leaves the repository as it is, and no commit follows it.

A relation between two blocks that the plan no longer has is taken away. A block that somebody has marked as blocked by another ticket, a contract change for one, keeps that mark.

A box of a checklist is ticked on the ticket, and the tick belongs to the tracker. A ticket with ticked boxes still shows the plan. When a ticket is written again, a box stays ticked where the plan has kept its line word for word, and a line that the plan has changed starts empty. Labels that the plan does not set, and whether a ticket is open or closed, are left as they are.

The tracker is GitHub, where a ticket is an issue.

| In the tracker | Is |
|---|---|
| a milestone | a phase |
| the label `block` or `acceptance` | the kind of ticket |
| the label `wave:<n>` | the wave |
| the label `area:<name>` | the part of Hive |
| the labels `platform` and `nodes` | as in [section 3](#3-the-blocks) |
| the label `ready-for-agent` | the trigger label of the project. It is set on a ticket when everything under "starts after" and "not before" is closed and its phase is not [postponed](#postponed-phases), by the person, and from block B51 on by the script that runs after a merge. No ticket carries it yet |
| the label `contract-change` | a ticket that asks for a change to what several blocks build on. See [Lanes and ownership](#lanes-and-ownership) |
| "blocked by" | the tickets a block starts after, and its gate |
| the ticket named "Build plan" | all blocks as its sub-tickets, listed by wave |

A ticket's text names pages of these docs by their path. Once the docs are on the main branch, `node plan/tickets.mjs --tickets --tracking --doc-links` turns the paths into links.
