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

The bounds count the workers at work, and the coordinator is not one of them. What cannot be told of a worker, its role or how deep it stands, counts against the bound, and the refusal says so. An agent that is refused a worker is told what helps. The coordinator waits until a worker is done. Any other agent goes on with its own work and asks again later, or does the work by itself. One that holds every place together with those above it does the work by itself.

A harness does not tell every end of a worker of its own: an interrupt ends all of them, and no hook says so. The place of such a worker stays held until a turn of its session ends with no worker running on.

A worker that said it is done and whose work is being checked waits, and its reviewer works in its place. So a check needs no free place, and there may be twice as many workers with a session as `concurrent` allows at work. The reviewers do not count toward `limits.workers`. Work that came back with findings three times goes to a person, who may ask for one more check.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| native sub-agents, background sessions, agent teams in some harnesses | the formation as a file, the same on every harness |
| the coordinator's own judgement | bounds on it: depth, concurrency, budget, required review |
| a harness's choice of model per sub-agent | [placement](router.md) per worker by role and task, across harnesses and accounts |

## Sketch

```yaml
# .hive/swarms/feature-delivery.yaml
name: feature-delivery
coordinator: { role: coordinator }
workers:
  - { role: researcher, max: 3, hosting: in-session }
  - { role: developer,  max: 3, hosting: own-session, isolation: worktree }
  - { role: tester,     max: 1 }
verify:
  - { role: reviewer, on: developer.done, harness: other-family }
limits: { depth: 2, concurrent: 5, workers: 40, budget_usd: 40, wall_clock: 8h }
```

A project keeps its swarms in `.hive/swarms/`, and the installation in `~/.hive/swarms/`. Of one name the project's is in force. Each key:

| Key | Says |
|---|---|
| `description` | one line on what the swarm is for. It may be left out, and so may `name`, which is the name of the file |
| `max` | how many workers of the role work at once. Every role has it. One above `limits.concurrent` is never reached, and `hive check` warns of it |
| `hosting` | `in-session` or `own-session`. Where it is left out, a role with a worktree or with a check has a session of its own, and any other is hosted as its role says. Where that says nothing either, it has a session of its own |
| `isolation` | `worktree` gives each worker of the role a worktree of its own. A worker inside its parent's session shares the folder of the parent, so a file that gives it one is refused |
| `on` | `<role>.done`: the check begins when a worker of that role says that it is done. The role has a session of its own, since its worker goes on with what the check found |
| `harness` | the harness that the [router](router.md) is asked for when it places the worker that checks: the name of one, or `other-family`, which is not the harness that wrote the change. It may be left out |
| `limits.depth` | 1 lets the coordinator alone start workers. 2 where it is left out, and 4 at the most |
| `limits.concurrent` | the most workers at once, without the coordinator. 3 where it is left out, and 16 at the most |
| `limits.workers` | the most workers over the whole run, those that ended among them. 40 where it is left out, and 200 at the most |
| `limits.budget_usd` | has no default. Whoever starts the run names the budget where the file does not. The file has no ceiling for it: the [caps](cost.md) of the project hold beside it |
| `limits.wall_clock` | how long the run starts new workers, as `90m`. 8 hours where it is left out, and thirty days at the most |
| `messages` | `waiting`, how many messages may wait for one agent, and `exchanged`, how many may go between two agents before something else has to come of them |

A key with nothing behind it is a key left out.

`hive check` warns of a role that may write, has a session of its own and gets no worktree: its workers change the files in the folder in which the coordinator works. A role without a file counts as one that may write, since nothing says what its workers may change.

An agent that may write in the repository can write a swarm there, over the person's own of the same name. So the start of a run shows which file it takes, from the project or from the home, beside the numbers that the person confirms.

## Open questions

- How much of a swarm can be enforced on a session the person started by hand? Bounds on spawning can, through [interceptors](interceptor.md). The shape cannot.
- Should the coordinator delegate through a Hive tool (`agent_start`) or through the harness's native spawn? The Hive tool gives full placement control. The native spawn is what coordinators already do well. The proposal is to accept both and intercept the native one.
