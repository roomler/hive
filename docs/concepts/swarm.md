# Swarm

> A team formation: which roles take part, how many of each, who may delegate to whom and under which limits.

Cluster: how work is shaped · Related: [Agent](agent.md), [Run](run.md), [Workflow](workflow.md), [Router](router.md)

*The original list calls this "Hive/Swarm". "Hive" is kept for the whole system, and "swarm" for a group of agents organised toward one goal.*

## What it is

A swarm is a definition. A [run](run.md) is what you get when a swarm is given a goal. The definition says who may exist and within which bounds. Inside those bounds the coordinator decides what actually happens.

A swarm states:

- the **roles** that may take part, and how many agents of each at once;
- the **delegation rule**: who may start whom, and how deep;
- **isolation**: whether each worker gets its own worktree;
- **verification**: who checks a worker's result before the coordinator accepts it;
- **limits**: concurrent agents, budget, wall-clock time.

## Shapes worth naming

```mermaid
flowchart LR
    subgraph S1["Coordinator and workers"]
        C1["coordinator"] --> A1["worker"]
        C1 --> A2["worker"]
        C1 --> A3["worker"]
    end
    subgraph S2["Fan-out and reduce"]
        C2["coordinator"] --> B1["reader"]
        C2 --> B2["reader"]
        C2 --> B3["reader"]
        B1 --> RD["reducer"]
        B2 --> RD
        B3 --> RD
    end
    subgraph S3["Author and reviewer"]
        AU["author"] --> RV["reviewer<br/>other model family"]
        RV -- "findings" --> AU
    end
```

- **Coordinator and workers** is the default. The coordinator plans, hands out briefs and integrates.
- **Fan-out and reduce** suits reading: many cheap readers on the `bulk` tier each summarise a slice, and one agent combines the summaries. The coordinator never holds the raw material.
- **Author and reviewer** pairs the agent that wrote a change with one that did not. The reviewer gets the diff and the brief, never the author's conversation. An agent handed the author's reasoning tends to agree with it. Running the reviewer on another harness or model family makes the review more independent.

These shapes are borrowed vocabulary. The frameworks that popularised them (supervisor, handoff, group chat, crew) are not dependencies.

## Swarm or workflow

| | Swarm | Workflow |
|---|---|---|
| Who decides the next step | the coordinator, a model | the definition |
| Good for | work whose plan is not known in advance | work whose steps are known and repeat |
| Predictability | bounded by limits | fixed |
| Failure mode | wanders, over-spawns | too rigid for surprises |

They combine. A workflow step can run a swarm ("implement this phase"), and a coordinator can start a workflow ("release it"). Each of the two is then a child [run](run.md).

## Limits that protect the machine and the bill

A swarm runs on real nodes. Each [node](node-and-landscape.md) caps concurrent sessions, memory and CPU, and a coordinator cannot spawn past that. A swarm also has a [budget](cost.md). When it runs out, new workers are refused and a [needs-you item](needs-you.md) is raised. Running workers are not killed mid-step.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| native sub-agents, background sessions, agent teams in some harnesses | the formation as a file, the same on every harness |
| the coordinator's own judgement | bounds on it: depth, concurrency, budget, required review |
| a harness's choice of model per sub-agent | [placement](router.md) per worker by role and task, across harnesses and accounts |

## Sketch

```yaml
# .hive/swarms/feature-delivery.yaml   (syntax not final)
name: feature-delivery
coordinator: { role: coordinator }
workers:
  - { role: researcher, max: 3, hosting: in-session }
  - { role: developer,  max: 3, hosting: own-session, isolation: worktree }
  - { role: tester,     max: 1 }
verify:
  - { role: reviewer, on: developer.done, harness: other-family }
limits: { depth: 2, concurrent: 5, budget_usd: 40, wall_clock: 8h }
```

## Open questions

- How much of a swarm can be enforced on a session the person started by hand? Bounds on spawning can, through [interceptors](interceptor.md). The shape cannot.
- Should the coordinator delegate through a Hive tool (`agent_start`) or through the harness's native spawn? The Hive tool gives full placement control. The native spawn is what coordinators already do well. The proposal is to accept both and intercept the native one.
