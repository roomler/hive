# Loop

> A rule that repeats a run or a step until a condition holds or a budget ends.

Cluster: how work is shaped · Related: [Workflow](workflow.md), [Scheduler](scheduler.md), [Cache](cache.md), [Cost](cost.md)

## What it is

Some work is done when a check passes, not when a model says so. A loop keeps going until the check passes:

- fix until the test suite is green;
- regenerate until every clip passes quality control;
- poll a CI run and act on its result;
- wake a coordinator every twenty minutes to look at its workers and its mail.

A loop has four parts:

| Part | Options |
|---|---|
| **body** | a run, a workflow step, or a prompt to an existing agent |
| **condition** | a script's exit code, a complete [checklist](task-and-checklist.md), a verifier agent's verdict, a person's answer |
| **pacing** | a fixed interval, a backoff, "when the awaited event arrives", or aware of cache and limits |
| **stop rules** | maximum iterations, a [budget](cost.md) of its own, wall-clock time, no progress across N iterations |

Stop rules are not optional. A loop without one is how a night of quota disappears. A loop that a stop rule ended raises a [needs-you item](needs-you.md), a failure that names the iteration that stopped it, and only the person answers it.

Each going of a loop has an id, which every run that its body opens names. Each iteration is an [event](event.md) of that going: whether the condition held or did not hold, how it was checked (the script with its exit, the time it took and its output, the task of the checklist, the verifier with its review, or the person's item), the diff the iteration produced, and the stop rule that ended the loop.

## Pacing is a cost decision

Each iteration that goes back to a model re-reads the session's context. What that costs depends on the [cache](cache.md):

```mermaid
flowchart LR
    I["interval between iterations"] --> A{"shorter than<br/>the cache lifetime?"}
    A -- yes --> W["each iteration reads the cache<br/>cheap"]
    A -- no --> C["each iteration rewrites the context<br/>expensive for a large session"]
    C --> O{"waiting on something<br/>that takes long?"}
    O -- yes --> X["do not wake the model:<br/>let Hive wait for the event,<br/>then wake it once"]
    O -- no --> Y["shorten the interval, or<br/>rotate to a small context first"]
```

Two rules follow:

- A loop that polls should poll outside the model. Hive watches the CI run or the file and wakes the agent when there is something to read.
- A loop that must wake the model keeps its interval under the cache lifetime, or accepts the rewrite knowingly. The same reasoning applies to a worker with a five-minute cache that waits on a ten-minute build.

A loop can also pace by limits: "continue when the five-hour window resets".

## No progress

A loop that repeats the same failure is burning money. Hive compares iterations by the condition's output and the diff produced. After N iterations without change it stops the loop and raises a [needs-you item](needs-you.md) that names the iteration that stopped it, with the last outputs attached. Escalating the [tier](model-and-effort.md) once before giving up is a policy option.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| in-session loops and session-scoped timers in the harness | loops that survive the session, a rotation and a reboot |
| the model deciding when to stop | a condition checked outside the model |
| fixed intervals | pacing by cache state, limits and events; stop rules; no-progress detection |

## Sketch

<!-- sketch: not built yet, B47 -->

```yaml
# syntax not final
loop:
  body: { agent: build-fixer, prompt: "Make `cargo test` pass. Change no tests." }
  until: { script: "cargo test" }
  pacing: { on: body.done }
  stop: { max_iterations: 8, budget_usd: 6, no_progress: 3 }
  on_stop: needs-you   # a failure item that names the iteration that stopped it
```

## Open questions

- Is a loop its own object, or only a step kind in a [workflow](workflow.md) and a mode of a [schedule](scheduler.md)? The proposal: one mechanism, exposed in both places.
- How is "no progress" judged for work without a diff, such as research? Probably by a verifier's verdict, which is itself a model call and has a cost.
