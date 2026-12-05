# Event

> An immutable record of one thing that happened, in a shape that is the same for every harness.

Cluster: seeing and steering · Related: [Observability](observability.md), [Storage](storage.md), [Harness](harness.md), [Interceptor](interceptor.md), [Session](session.md)

*Not on the original concept list. It is here because every view in the cockpit is computed from events and from nothing else.*

## What it is

Every harness reports in its own dialect: one writes JSON lines to a file, one streams JSON-RPC, one posts to an HTTP hook, one exports telemetry. An adapter's first job is to translate all of that into Hive's one shape. Everything downstream (the execution graph, cost, the inbox, search) reads events and never reads a harness.

Every event has the same envelope:

| Field | Meaning |
|---|---|
| `id` | unique and stable. The same occurrence seen through two sources yields one event |
| `at` | when it happened, from the source's clock |
| `node` | where it happened |
| `source` | how Hive learned of it: launch stream, hook, telemetry, status line, transcript import, Hive itself |
| `run`, `agent`, `session`, `turn` | where it belongs in the tree |
| `actor` | who caused it: a person, an agent, a schedule or a rule. With one person it is always that person. The field is there so that the record still reads true [when there are several](../later.md#several-people) |
| `kind` | what happened |
| `data` | the facts for that kind |

## Kinds

| Family | Kinds | Carries |
|---|---|---|
| run | started, ended | trigger, goal, outcome |
| plan | matched, checked, question asked, question answered, approved, rejected | the definition and its version, what the preflight found, the estimate, what was assumed, who approved |
| agent | started, finished, message sent | role, brief, parent, hosting |
| session | started, ended, compacted, rotated | placement, generation, cause |
| turn | started, ended | who prompted: person, agent, schedule, system |
| model request | completed, failed, retried, refused, fell back | model asked for and model that answered, effort, tokens by class, time to first token, duration, cache read or written |
| tool | called, finished | tool, class, duration, result size, failure |
| permission | requested, decided | what was asked, who decided, how |
| needs-you | raised, answered, expired | kind, question, answer |
| task | created, updated, item checked | status, evidence |
| account | limit observed, profile changed | used share, reset time |
| placement | decided | the choice and the reason |
| schedule, loop, workflow | fired, iteration, step started, step finished | inputs and outputs |
| artifact | produced | what and where |
| analysis | finding recorded, proposal made, proposal decided | evidence, the diff, who decided |
| template | ran | which template and version, at which point, the rung that answered, duration, cost |
| route | checked | from, to, what each part of the route answered, the verdict |
| secret | used, caught, exposed | handle or the name of the pattern, the door, what was done, by whom. Never the value |

## From many sources to one log

```mermaid
flowchart LR
    S1["launch stream<br/>sessions Hive started"] --> N
    S2["hooks<br/>sessions started by hand"] --> N
    S3["telemetry"] --> N
    S4["status line"] --> N
    S5["transcript import<br/>history, and gaps"] --> N
    S6["Hive itself<br/>router, scheduler, inbox"] --> N
    N["normalise and deduplicate"] --> L[("event log<br/>append-only")]
    L --> P1["projection: runs and agent trees"]
    L --> P2["projection: cost and limits"]
    L --> P3["projection: cache state"]
    L --> P4["projection: inbox"]
    L --> P5["projection: relations"]
    L --> X["export: OpenTelemetry"]
    P1 --> C["cockpit · CLI · API"]
    P2 --> C
    P3 --> C
    P4 --> C
    P5 --> C
```

- **Deduplication** matters because the same model request can arrive three times: from a hook, from telemetry and from the transcript. Its id comes from the harness's own request id.
- **Order** is kept per session. Across sessions there is only time, and clocks on different nodes differ.
- **Late events are normal.** A node that was offline forwards hours later. Projections accept events in any order.

## Content is separate

By default an event carries facts **about** what happened: ids, names, numbers, durations. It does not carry what was said. Prompt text, model output and tool output are bodies. They are stored as blobs and referenced from the event. A body passes the [sanitizer](sanitizer.md) before it is written, and is subject to retention. See [Storage](storage.md).

This keeps the log small and safe to forward between nodes. Showing a cost breakdown never requires reading anyone's prompt.

## A standard on the way out

Hive's internal kinds follow the OpenTelemetry conventions for generative-AI systems where those exist: agent invocation, tool execution, model request, token usage. Those conventions are still marked as in development, so Hive keeps its own stable shape internally and maps to them when it exports. Any telemetry backend can then show Hive's data, and the cockpit does not have to become a general dashboard tool.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| every harness's own stream, hooks, telemetry and files | one shape and one log |
| OpenTelemetry and its backends | the mapping, so those backends work unchanged |
| per-tool journals in today's scripts, each with its own format | nothing. They are replaced |

## Open questions

- How fine-grained should stored events be in the long run? Every tool call of every worker adds up to millions of rows a month. See retention in [Storage](storage.md).
- Is prompt text ever part of an event? The proposal is no, with a per-project switch for people who want full-text search over their own prompts.
