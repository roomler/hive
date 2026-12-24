# Scheduler

> A **schedule** is a rule that starts runs or prompts an existing agent at set times. The scheduler is the part of the daemon that fires schedules and every other timer Hive needs.

Cluster: how work is shaped · Related: [Loop](loop.md), [Workflow](workflow.md), [Rotation](rotation.md), [Cache](cache.md), [Account](account.md)

## What it is

A schedule answers "when". It names a time rule, what to start, and what to do when things are not as expected:

| Part | Options |
|---|---|
| **when** | a cron expression with a time zone, an interval, a single date and time |
| **what** | a run from a prompt, a [swarm](swarm.md) with a goal, a [workflow](workflow.md) with inputs, a prompt to an existing agent |
| **overlap** | skip if the last firing is still running, queue, or run alongside |
| **catch-up** | after downtime: run missed firings once, run all of them, or skip them |
| **conditions** | the node is online, the account has headroom, the budget allows it |

Every firing is an [event](event.md) that says what came of it: started, queued, skipped, deferred, held or missed. Started means that a run was opened or an existing agent was prompted. Whether the run's plan got ready is the run's end, not the firing's. A firing that is deferred or held names the conditions that did not hold.

The scheduler lives in the daemon. A schedule fires whether or not any harness session is open. That is the difference from a timer inside a session, which dies with the session.

## Conditions make it limit-aware

A cron line alone cannot tell that the account ran out an hour ago. A schedule can state conditions:

```mermaid
flowchart LR
    T["time rule fires"] --> C{"conditions hold?<br/>node online · account headroom · budget"}
    C -- yes --> PL["planner:<br/>match and preflight, by code"] --> R["router places the run"] --> S["the first agent of the work starts"]
    C -- "no, will hold later" --> D["defer: 'after the weekly limit resets'"] --> C
    C -- "no, and it matters" --> N["needs-you item:<br/>the held firing"]
```

Heavy recurring work can therefore be written as "nightly, on whichever account the [order](account.md#the-order) gives, and never above 70 % of the weekly limit".

A scheduled start passes the [planner](planner.md) like any other. The schedule's conditions decide whether this is the moment. The planner's preflight decides whether the run can do its work: its inputs are there, and its connectors and routes answer. For a known workflow that is code only, so a run at 02:00 starts without a question and without a model call. When the preflight fails, no agent of the work starts: the result is a needs-you item of the kind `plan` in the morning and nothing spent in the night. The firing still reads started, because the run was opened.

A firing that is held raises a needs-you item that names the firing. A standing rule may answer it.

## What the scheduler also runs

The same mechanism serves Hive's own housekeeping. Each of these jobs is a separate tool or a hand-rolled timer today:

| Job | Does |
|---|---|
| limit polling | asks each harness for each account's usage windows |
| cache watch | knows when each idle session's cache expires, and raises or acts before it does. See [Cache](cache.md) |
| idle handoff | asks an idle agent for a handoff while its cache is still warm. See [Rotation](rotation.md) |
| coordinator tick | wakes a long-running coordinator at an interval to read its mail and its workers' status |
| workflow waits | soak periods, "wait for CI", "publish at 18:00" |
| retention | prunes old transcript copies and compacts old events. See [Storage](storage.md) |
| analysis | runs the detectors when a run ends. See [Analyser](analyser.md) |
| proposals | runs the optimizer's pass that records proposals, once a week or at the interval that is set. See [Optimizer](optimizer.md) |
| turns | gives a node's GPU, or anything else only one job may hold, to the next step that waits for it. See [Node and landscape](node-and-landscape.md#across-projects) |

Each job is off until the person switches it on, in `jobs.toml` in the home. `hive jobs` shows what is due and what ran. `hive jobs run <job>` starts a job at once that comes at an interval or at a time of day and is on: the firing stands in the log as any other, and the next one follows it by the interval, or comes at the time of day. Where the job was switched on after the daemon read `jobs.toml`, the daemon reads the file again, and what it says of the other jobs counts from then on too. A job whose work this build does not do yet is not started, and the command says so.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| session-scoped cron in a harness, which stops when the session closes | durable schedules that fire with no session open |
| a vendor's cloud routines, for cloud sessions | the same idea for the person's own nodes |
| the operating system's task scheduler | conditions on accounts, budgets and nodes; overlap and catch-up rules; a record of every firing as [events](event.md) |

## Sketch

```toml
# .hive/schedules.toml   (syntax not final)
[[schedule]]
name = "nightly-import"
when = "0 2 * * *"
tz   = "Europe/Vienna"
start = { workflow = "daily-import", inputs = { day = "yesterday" } }
overlap = "skip"
catch_up = "once"
conditions = { account_headroom = "30%", budget_usd = 5 }
```

Schedules are files of a project, or the installation's own under `~/.hive/`. A schedule's name is unique within the project that declares it, and among the installation's own. So a schedule as the [actor](event.md) of an event, a firing among them, names the project that declares it beside its name, or none for one of the installation's own.

## Open questions

- Which node fires a schedule when several are online? The home daemon decides, and a firing names the node it wants or leaves it to the [router](router.md).
- What if the home daemon was off at the scheduled time? Catch-up covers it. A laptop that sleeps every night is the normal case, not the exception.
