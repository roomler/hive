# Analyser

> The part of Hive that examines a finished or failed run and proposes changes to how such runs are defined.

Cluster: seeing and steering · Related: [Run](run.md), [Workflow](workflow.md), [Router](router.md), [Cost](cost.md), [Observability](observability.md), [Needs you](needs-you.md), [Optimizer](optimizer.md), [Planner](planner.md), [Template](template.md)

*Not on the original concept list. It was asked for in the first review of this design: something that analyses a run or a run's failure and proposes improvements, to the workflow as a whole or to a single step.*

## What it is

A run leaves a complete record: every step, its cost, its duration, its retries, its waits. The analyser reads that record and answers two questions. What went wrong, or cost more than it should? What should change so that the next run of this kind goes better?

It works in two passes.

| Pass | How | Costs | Runs |
|---|---|---|---|
| **Detectors** | rules over [events](event.md), with no model call | nothing | on every run, including runs started by hand |
| **Diagnosis** | an agent that Hive starts for the template `analyser`, in a role of its own, in the run it examines. A diagnosis over many runs sits in a run of its own that names no shape. It reads the detectors' output, the run's shape and, for failed steps, the relevant part of the transcript | a small budget of its own | on a failure, when a detector passes a threshold, or on request |

The two passes are the rungs of a ladder: code first, and an agent only for what code cannot settle. The analyser is one of the [templates](template.md) that ship with Hive, and a project can add a detector of its own as a script. Its counterpart at the other end of a run is the [planner](planner.md), which reads what the analyser recorded when it prepares the next run of the same kind.

Two words carry the result:

- A **finding** is a fact from one run or from several, with its evidence: "the coordinator's context peaked at 367,000 tokens, and half of its cost was reading that context back".
- A **proposal** is a change to a definition, written as a diff. It names the findings behind it, the effect expected and the number that will show whether it worked.

## What detectors look for

| About | Examples |
|---|---|
| cost | a step far above the norm for its role; a coordinator that costs more than its workers; a large opening block; a cold start and its price; a tier the [router](router.md)'s shadow rules would have placed lower |
| time | the whole tree idle while a needs-you item stood open; a model kept awake to poll; workers waiting on one another |
| reliability | retries; tool failures by tool; a loop without progress; escalations to a higher tier; lost sessions; rotations by cause |
| structure | steps that ran in sequence with nothing between them that required it; a fan-out held back by its concurrency cap; a gate answered the same way every time; a permission asked repeatedly for the same pattern |
| work a script could do | an agent step that ran the same commands in the same order in each of its last runs; a model kept in a loop only to read a status; a template whose agent rung answered what its code rung could have |
| the plan | the estimate against the outcome; a question that came up in the middle of the run and could have been asked at its start; an assumption that turned out wrong; an input the run had to go and find |
| what was carried | tools, MCP servers and skills that a session was given and never used. These go to the [optimizer](optimizer.md). What a session was given [no kind holds yet](event.md#what-no-kind-holds-yet) |

The list under "What the picture shows" in [the content production example](../examples/content-production.md) is such a pass, done by hand. Detectors make it the default, and it is there when the run ends.

## A step, or the whole workflow

| Level | What a proposal can change |
|---|---|
| **one step** | its brief outline, tier, timeout, retry rule, tools and skills; a check to run after it; a script in place of the agent |
| **the workflow or swarm** | the order of steps; what runs in parallel; where gates sit; a missing verification step; concurrency; the budget; a swarm's bounds; an input to require; a default for a question the planner keeps asking |
| **beyond one definition** | a [route](router.md), a role's prompt, a standing rule for [needs-you items](needs-you.md), the tools a connector offers, a pattern for the [sanitizer](sanitizer.md) to add |

What every session carries from its first request (instruction files, memory, tool lists) has its own page: the [optimizer](optimizer.md).

## From a run to a change

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    subgraph E["EVERY RUN · no model call"]
        direction LR
        R["A run ends<br/>or fails"] --> D["Detectors<br/>rules over events"] --> F["Findings<br/>on the run's cards,<br/>and kept for trends"]
    end
    subgraph S["DIAGNOSIS · a small budget of its own"]
        direction LR
        A["An agent reads<br/>the record"] --> P["Proposals<br/>a diff · its evidence ·<br/>the expected effect"] --> H{"The person"}
        H -- "accepts, or<br/>edits first" --> C["Commit to the<br/>definition file"] --> V["Later runs are<br/>compared with<br/>earlier ones"]
        V -. "no effect:<br/>proposes the revert" .-> P
    end
    E -- "on a failure, or a finding over its threshold" --> S
```

A proposal the person rejects ends there, and the finding stays on record.

Proposals are listed per project (`hive proposals`), ranked by the saving they expect. They are not [needs-you items](needs-you.md), because nothing waits for them.

## Reading a failure

For a failed run the diagnosis follows the chain: which step failed, which check, the first error and not the last one, what was retried, what the agent concluded. Then it sorts the failure into one of three classes, because each goes somewhere else:

| Class | Example | Goes to |
|---|---|---|
| **the work** | a test fails; a review finds a defect | the coordinator, as a task |
| **the environment** | a node unreachable; a limit reached; a credential expired | the person, as a needs-you item, at once |
| **the definition** | a brief that left something out; a missing tool; a tier too low; a step with no check | a proposal |

## Rules

- **It proposes and never applies.** A proposal becomes a change when a person accepts it. The change is a commit to a definition file, so it has an author, a diff and a way back.
- **Evidence or nothing.** A finding about one run sits in that run, and a finding over several names them all. A diagnosis over many runs sits in a run of its own, so a finding of it about one run names that run, which is then not the run it sits in. A finding names the agent it concerns, and the envelope of its event names who found it. A proposal names the runs and the numbers it rests on.
- **Events first.** Detectors never read prompt text. The diagnosis reads transcript content for failed steps only, on the node that holds it.
- **One run can mislead.** Findings are kept per workflow, step and role. A proposal is weighted by how often its finding recurs: "this step failed its check in four of the last ten runs" counts for more than one bad day.
- **Checked afterwards.** The versions that a session ran under come with what it was given, which [no kind holds yet](event.md#what-no-kind-holds-yet), and whether an event that names a definition also names its version is [open](event.md#open-questions). After an accepted proposal the analyser compares cost per completed task and failure rate before and after, and says so when the expected effect did not appear.
- **On a budget.** The analyser's own cost shows on the run. An analyser that costs more than it saves is a finding too.
- **Placed like any agent.** Where a project pins its work to a tier, the diagnosis agent is pinned with it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| a harness's own usage and insight reports | the same idea across harnesses, per run and per step |
| retrospectives a coordinator writes into a handoff | findings as data, comparable across runs |
| vendor guides for auditing prompts and cost | those guides run as steps, with their output filed as findings |
| evaluation and tracing backends | nothing. They receive the same events through the export |

## Open questions

- Does an accepted proposal apply to runs already in flight? The proposal is no: a run stays on the definition it started with.
- How many open proposals before the list turns into noise? A cap per project, ranked by expected saving.
- Which runs may the analyser compare? Runs of the same project and its ancestors. Never across the edge of a [sealed project](project.md#sealed-projects).
