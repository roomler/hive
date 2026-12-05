# Observability

> What Hive can show about work in progress and work done, at every level from one model request to a whole project.

Cluster: seeing and steering · Related: [Event](event.md), [Cost](cost.md), [Cache](cache.md), [Run](run.md), [Cockpit](cockpit.md), [Harness](harness.md)

## What it is

The complaint that started this design: one prompt starts a tree of agents, and the terminal shows a spinner. Which worker is running? On which model? Is it waiting for me? What has this cost so far? The information exists on disk and in the harness's own telemetry. It is not gathered anywhere.

Observability in Hive is one [event](event.md) log and a set of roll-ups over it. Every level of the tree carries the same kinds of numbers.

## Levels

```mermaid
flowchart TB
    S["Step<br/>one model request or tool call"] --> T["Turn<br/>one prompt until the agent stops"]
    T --> SE["Session<br/>one context window"]
    SE --> A["Agent<br/>all its generations"]
    A --> R["Run<br/>the whole tree"]
    R --> P["Project"]
    R --> AC["Account"]
    R --> N["Node"]
    R --> D["Day, week"]
```

## What each level shows

| Level | Identity | Money and tokens | Time | Health |
|---|---|---|---|---|
| **step** | tool or model, effort | tokens by class, cost | duration, time to first token | failed, retried, refused, fell back |
| **turn** | who prompted | sum of its steps | duration, split into model, tools and waiting | interrupted, permission asked |
| **session** | placement, generation | sum of its turns; context size over time | wall clock, with the same split | cache state, compactions, drift |
| **agent** | role, brief, parent, hosting | sum over generations | wall clock, with the same split; waiting by cause: workers, the person, a limit | rotations and their causes, tasks done |
| **run** | goal, trigger, shape | sum over the tree; share of coordinator and workers | start to outcome | needs-you count, budget used, failures |
| **project, account, node, day** | the dimension | totals and trends | | limits used, cost per completed task |

Every card in the [execution graph](run.md) shows the same block of numbers. Opening a card shows the level below it. The three parts of a duration are defined under [Run](run.md#durations).

Next to the numbers, a card lists what the agent was given and what it used: tools, MCP servers, connectors, skills, scripts, and the [templates](template.md) that acted on it. Each can be previewed. See [Run](run.md#inside-a-card).

What is not an agent is measured the same way. A plan, a script step, a gate and an analysis each have a duration, a cost and an outcome, and each use of a template records which rung answered: code, a script or an agent.

## Where the facts come from

Each harness offers several sources, and none of them is complete alone. For Claude Code, from its documentation:

| Fact | Launch stream | Hooks | Status line | Telemetry | Transcript |
|---|---|---|---|---|---|
| session start and end | yes | yes | | yes | yes |
| which sub-agent did what | yes | yes | | yes | yes |
| tokens by class per request | yes | | current only | yes | yes |
| cost | per run, an estimate | | per session, an estimate | yes | computed from the price table |
| model and effort per request | model | effort | both | both | both |
| cache hit ratio, lifetime, expiry | | | yes | | from the requests |
| subscription limits | events | | yes | | |
| waiting for the person | permission events | yes | | | |
| tool calls and durations | yes | yes | | yes | yes |

The adapter merges whatever sources are available and deduplicates by the harness's own request ids. For a session Hive launched, the stream is enough. For a session started by hand, hooks and the status line carry the live picture and the transcript fills the gaps.

Two cautions belong here:

- **Cost is an estimate.** The harness computes it at list price on the client. It is not a bill, and on a subscription nothing is billed per token at all. Hive labels it as API-equivalent. See [Cost](cost.md).
- **A parent's totals may not include its workers.** Some harness totals cover only the main conversation. Hive sums the tree itself.

## Out, as a standard

Hive exports its events as OpenTelemetry traces and metrics, using the conventions for generative-AI systems where they exist. A run is a trace, an agent is a span below it, and model requests and tool calls are spans below that. Any backend that understands those conventions shows the same tree with no Hive-specific work.

It works in the other direction too. Hive's daemon accepts the telemetry that harnesses already emit, so it can be the only collector a machine needs.

## Privacy

Observability does not require content. The default event carries names, numbers and durations. It does not carry prompt text or tool output. A person can inspect cost and timing for a client project without that project's content leaving its node. See [Event](event.md).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| each harness's telemetry, hooks, status line and usage commands | one collector and one shape across harnesses |
| usage tools that parse local transcripts and price them | the tree, live, with placement and cache state beside the cost |
| telemetry backends and their dashboards | an exporter in their format; the cockpit for what they do not show |

## Open questions

- Where the transcript is the only source of a fact, the adapter depends on an internal format. Which facts are worth that risk? The proposal: none that drive enforcement, only facts for display.
- Sampling. A swarm produces thousands of steps an hour. Should the live view sample, or stream everything and aggregate in the browser?
