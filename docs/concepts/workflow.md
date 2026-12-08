# Workflow

> A declared graph of steps with fixed control flow. Each step is of one of six kinds: agent, swarm, script, gate, wait or foreach.

Cluster: how work is shaped · Related: [Swarm](swarm.md), [Loop](loop.md), [Scheduler](scheduler.md), [Needs you](needs-you.md), [Task and checklist](task-and-checklist.md), [Planner](planner.md), [Template](template.md), [Analyser](analyser.md)

## What it is

A workflow is for work whose steps are known before it starts: a release, a field test, an episode of a series, a phase of a larger programme. The definition fixes the order, the branches and where a person must agree. Models do the work inside the steps. They do not choose the steps.

Step kinds:

| Step | Does |
|---|---|
| `agent` | starts an agent of a role with a brief built from an outline and the outputs of earlier steps |
| `swarm` | runs a [swarm](swarm.md) on a sub-goal |
| `script` | runs a command; its exit code decides pass or fail |
| `gate` | waits for a person (a [needs-you item](needs-you.md)) or for a check |
| `wait` | waits for a time or an event: a soak period, a CI result, a limit reset |
| `foreach` | fans a step out over a list, with a concurrency cap |

A `swarm` step opens a child [run](run.md) of the shape `swarm`. A rule of the workflow starts it, its root agent is that swarm's coordinator, and the step ends with the outcome of that run. The child run names the step that opened it, and its end is the fact: a child that met its goal passes the step, a child that was stopped stops it with the same actor, and any other end fails it. A person or a rule stops a run and a step, and no agent or schedule does. A child whose end is taken back does not reopen the step.

A gate ends with the decision, or it is stopped with its step before anyone decided, and then its step's end names no answer.

A step can also name a [template](template.md): `template: { use: rig-check }`. That is not a seventh kind. When the workflow is loaded, the template's ladder is written out as the `script` and `agent` steps it consists of, and the engine sees only those. The written-out steps carry the control flow, the exits and the outputs. The use of the template is one event written from them, once per use, which names the step instance of the rung that answered or was tried last, and no outputs.

A workflow is **durable**. Each finished step is recorded as an [event](event.md) with its outputs. After a crash, a reboot or a week of soak time, the workflow continues from the last finished step. It does not start over, and no session has to stay open in the meantime.

## Script steps first

The definition already takes the control flow away from the model. The same applies inside the steps. A step that needs no judgement is a `script` step: it costs nothing, it gives the same answer twice, and it is tested by running it. An `agent` step is for what a script cannot decide. This is the rule "code before models" from the [architecture](../architecture.md#2-principles).

In the example below, five of the ten steps call no model: three scripts, a gate and a wait.

## Before it starts

The agents of the work of a run of a workflow start from a [plan](planner.md). For a workflow the planner's work is mostly lookup: are the declared inputs there, do the roles, connectors and routes that the steps name resolve, and does the estimate from earlier runs fit the budget. When all of it is in order, the first agent of the work starts without a question and without a model call.

## Example shape

One phase of an engineering programme that must be proven in the field:

```mermaid
flowchart LR
    A["agent: write the<br/>failing field proof"] --> B{"script: proof<br/>fails as expected?"}
    B -- no --> A
    B -- yes --> C["swarm: implement<br/>behind a kill switch"]
    C --> D["agent: independent review"]
    D --> E{"gate: person<br/>approves merge"}
    E -- rejected --> C
    E -- approved --> F["script: merge and release"]
    F --> G["agent: field proof<br/>on real nodes"]
    G --> H{"script: proof<br/>passes?"}
    H -- no --> C
    H -- yes --> I["wait: soak 14 days"]
    I --> J["agent: delete the old path,<br/>record the measured gain"]
```

The red-first proof, the kill switch, the review by someone who did not write the change and the soak are all in the definition. Nobody has to remember them and no prompt has to ask for them.

## What is reused

Claude Code has a workflow tool of its own: a script that drives many sub-agents inside one session, with phases and parallel fan-out. That is the right tool when the whole job fits one harness and one session's lifetime.

A Hive workflow is for what that tool cannot hold:

- steps on different harnesses, accounts or nodes;
- waits of days, during which no session should stay open;
- gates that a person answers from the cockpit or a phone;
- resumption after the machine was off.

A Hive workflow step can itself be "run this harness-native workflow".

## The engine

A workflow in progress is a small state machine, and its whole state is computed from [events](event.md). A step instance is a step, its visit and the place of its item at each level of `foreach`, and every agent, gate item and child run that a step started names its step instance, so that they pair under `foreach` and on a second visit while the step runs:

- one function reads the definition and the events so far, and returns the commands that are due: start this agent, run this script, open this gate, set this timer;
- every command has an id, so that sending it twice starts nothing twice;
- every result comes back as an event. After a restart the daemon reads the log and carries on;
- timers belong to the [scheduler](scheduler.md), which already keeps every other timer in Hive;
- a run stays on the version of the definition it started with;
- the function has no side effects, so it is tested by replaying recorded logs.

Existing durable-execution engines were surveyed in December 2026 before choosing this. The choice was confirmed in review on 2026-12-05, as decision D8 in [the architecture](../architecture.md#13-decisions).

| Kind | Examples | Result |
|---|---|---|
| engines with a server of their own | Temporal, Restate, Inngest, Hatchet | a second service to install and keep running beside the daemon. That breaks "one binary, no service to run" |
| a library on a server database | DBOS | no server of its own. Its Rust library needs Postgres and calls itself pre-production |
| Rust libraries that run in-process on SQLite | duroxide, durare, cloacina | they would fit inside the binary. Each is a preview or below 1.0, and each defines a workflow as compiled Rust code |
| job queues | apalis | retries and delayed jobs, no workflows |

The third row is the serious alternative. It was set aside for three reasons:

1. **Hive's workflows are files.** People review them, the cockpit draws them, and the [analyser](analyser.md) proposes changes to them as diffs. On a code-first engine a file would run through one generic interpreter function. The graph, the gates, the budgets and the fan-out would still be Hive's own code.
2. **One log.** What such a library adds is a journal and timers. Hive has both for other reasons. A second journal, with its own tables and migrations, is a second source of truth in the most critical path of the daemon.
3. **Maturity.** The daemon has to be the dependable part. Its core should not rest on a preview.

Home-grown engines usually fail by growing into general-purpose ones. The guard is a fixed list: six step kinds, placeholders for inputs, no expression language. Logic that does not fit goes into a `script` step or a harness-native workflow.

The sequencing sits behind one interface in the orchestrator. If one of the in-process libraries reaches a stable release with SQLite as a full backend, and Hive's own engine has outgrown its six steps, the engine can be replaced without touching anything else.

## Getting better

When a run of a workflow ends or fails, the [analyser](analyser.md) reads its record. It proposes changes to a single step (its brief, tier, retry rule, tools) or to the workflow as a whole (order, parallel steps, gates, a missing check). A proposal is a diff to the file below, and a person accepts it.

One kind of proposal moves work down the ladder. An `agent` step that ran the same commands in the same order in each of its last runs is a script that nobody has written yet. The analyser proposes the `script` step, with the commands it saw.

## Sketch

```yaml
# .hive/workflows/phase.yaml   (syntax not final)
name: phase
inputs: [phase_id, spec_section]
steps:
  - id: red
    agent: { role: tester, brief: "Write the field proof for {{spec_section}}. It must fail today." }
  - id: red-check
    script: "just field-proof {{phase_id}} --expect fail"
  - id: rig
    template: { use: rig-check }        # one script, no model
  - id: build
    swarm: { use: feature-delivery, goal: "Implement {{spec_section}} behind a kill switch." }
  - id: review
    agent: { role: reviewer, inputs: [build.diff, build.brief] }
  - id: merge
    gate: { ask: "Merge {{phase_id}}?", show: [review.findings, build.cost] }
  - id: soak
    wait: { for: 14d }
```

## Open questions

- The definition language: declarative YAML as above, or a script in a real language? YAML is reviewable and limited. A script is powerful and harder to resume safely. The proposal is YAML first, with `script` steps as the escape hatch.
- Should the timers and retries sit on an existing job-queue crate or on a table of Hive's own? This is to be decided when the orchestrator is built. It does not change the design above.
- Gates with a default. Some decisions are taken "at the recommendation unless the person objects". A gate needs a mode for that: proceed after a time, and keep the item open for overturning.
