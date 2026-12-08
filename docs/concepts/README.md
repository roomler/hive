# Concepts

Each page here defines one concept, says how it fits the rest, and separates what Hive reuses from what it adds. The one-line definitions are collected in the [glossary](../../GLOSSARY.md). How the concepts become a system is in [the architecture](../architecture.md).

## The map

```mermaid
mindmap
  root((Hive))
    Where the work lives
      Project
        Workspace
        Tracker and ticket
        Tag
        Project tree
        Sealed project
      Node
        Landscape
        Route
    What runs the work
      Harness
        Adapter
        Capability
      Model and effort
        Tier
      Account
        Profile
        Limit
        Account order
    Who does the work
      Agent
        Role
        Coordinator and worker
        Brief
        Message
      Session
        Generation
        Turn and step
      Rotation
        Handoff
        Pack
    How work is shaped
      Run
        Goal
        Trigger
      Planner
        Plan
      Swarm
      Workflow
        Gate
      Template
      Loop
      Schedule
      Task
        Checklist
    What agents can use
      Tool
        Toolbelt
      MCP and connector
      Prompt
      Skill
      Vault
        Secret and handle
      Knowledge base
        Navigator
        Memory
        Relation
        Knowledge graph
    Seeing and steering
      Event
      Storage
      Interceptor
        Sanitizer
      Router
        Placement
      Cache state
      Needs you
        Inbox
      Cost
        Budget
      Observability
      Cockpit
      Analyser
        Finding
        Proposal
        Optimizer
```

## How they relate

```mermaid
classDiagram
    direction LR
    class Project
    class Workspace
    class Node
    class Landscape
    class Ticket
    class Run
    class Plan
    class Agent
    class Role
    class Session
    class Turn
    class Step
    class Task
    class Placement
    class Harness
    class Tier
    class Account
    class Event

    Landscape o-- Node
    Project --> Project : has parent
    Project o-- Workspace
    Workspace --> Node : is on
    Project o-- Ticket : through its tracker
    Run --> Project : belongs to
    Run --> Ticket : may link to
    Run "1" *-- "0..1" Plan : has
    Run "1" *-- "0..n" Agent : tree of
    Run *-- Task
    Agent --> Agent : starts
    Agent --> Role : has
    Agent "1" *-- "1..n" Session : generations
    Agent --> Task : owns
    Session "1" *-- "n" Turn
    Turn "1" *-- "n" Step
    Session --> Placement : got
    Placement --> Harness
    Placement --> Tier
    Placement --> Account
    Placement --> Node
    Placement --> Workspace
    Step ..> Event : recorded as
```

Read it from the middle. A **run** has a **plan**, which the agents of the work start from, and a tree of **agents**. Each agent lives through one or more **sessions**. Each session got a **placement** from the router. Everything that happens is recorded as **events**.

## The pages

Concepts marked *added* were not on the original list. The design turned out to need them, or they were asked for when it was reviewed.

### Where the work lives

| Concept | In one line |
|---|---|
| [Project](project.md) | the body of work everything is filed under, its place in the project tree, and what it shares with other projects |
| [Node and landscape](node-and-landscape.md) | the machines, and the routes between them, shared by all projects, and the view that draws them |

### What runs the work

| Concept | In one line |
|---|---|
| [Harness and adapter](harness.md) | the agent programs Hive drives, and the translator for each |
| [Model, effort and tier](model-and-effort.md) | the two cost dials, and one harness-independent name for a pair of settings |
| [Account](account.md) | who pays: subscriptions with limits, API keys with budgets, used in the person's order |

### Who does the work

| Concept | In one line |
|---|---|
| [Agent](agent.md) | a durable worker identity: coordinator, workers, roles, briefs |
| [Session](session.md) | one conversation in one harness: the unit that fills up and gets replaced |
| [Rotation, handoff and pack](rotation.md) *(added)* | how an agent continues in a fresh session, on any account |

### How work is shaped

| Concept | In one line |
|---|---|
| [Run](run.md) *(added)* | one execution toward one goal; the thing the cockpit draws |
| [Planner](planner.md) *(added)* | prepares a run before the first agent of the work starts: the brief, the shape, the steps, a preflight, and questions only where the brief has gaps |
| [Swarm](swarm.md) | a team formation, where the coordinator decides the next step |
| [Workflow](workflow.md) | a declared graph of steps, where the definition decides |
| [Template](template.md) *(added)* | planner, sanitizer, analyser and the like as definitions of one kind, carried out by code, a script or an agent, in that order |
| [Loop](loop.md) | repeat until a check passes or a budget ends |
| [Scheduler](scheduler.md) | start runs or prompt an existing agent at set times, under conditions |
| [Task and checklist](task-and-checklist.md) | units of work, and what "done" means for each |

### What agents can use

| Concept | In one line |
|---|---|
| [Tool](tool.md) | actions, tool classes, and Hive's own toolbelt |
| [MCP and connector](mcp-and-connector.md) | links to external systems: how, where from, with which secret |
| [Prompt](prompt.md) | the layers of instruction, ordered for the cache |
| [Skill](skill.md) | packaged procedures, loaded on demand |
| [Vault, secret and handle](vault.md) | secrets reach tools, never models. The secrets view lists handles and where each is used |
| [Knowledge base, navigator and memory](knowledge-base.md) | what was done and decided, findable, also across projects, and how the entries relate: the knowledge graph |

### Seeing and steering

| Concept | In one line |
|---|---|
| [Event](event.md) *(added)* | the one shape every harness's output is translated into |
| [Storage](storage.md) | definitions in files, history in a database |
| [Interceptor](interceptor.md) | where Hive can observe, allow, deny or rewrite |
| [Sanitizer](sanitizer.md) *(added)* | keeps secret values out of prompts and out of the store, with code and never with a model |
| [Cache](cache.md) | warm or cold, and why that sets the price of a long session |
| [Router](router.md) | chooses harness, tier, account and node for each session, and says why |
| [Observability](observability.md) | the same numbers at every level of the tree |
| [Cost](cost.md) | two currencies, budgets, and one measured day |
| [Needs you](needs-you.md) | every point that waits for the person, in one list |
| [Cockpit](cockpit.md) | the overview, in the terminal and the browser, narrowed to the projects in view |
| [Analyser](analyser.md) *(added)* | reads a finished or failed run and proposes changes, to one step or to the whole workflow |
| [Optimizer](optimizer.md) *(added)* | measures what every session carries from its first request, and proposes how to shrink instruction files and memory |

## Reading order

For the picture in ten minutes: [Run](run.md), [Agent](agent.md), [Rotation](rotation.md), [Router](router.md), [Needs you](needs-you.md), [Cockpit](cockpit.md).

For the foundations: [Harness and adapter](harness.md), [Event](event.md), [Interceptor](interceptor.md), [Storage](storage.md).

For the money: [Cache](cache.md), [Cost](cost.md), [Model, effort and tier](model-and-effort.md), [Account](account.md), [Optimizer](optimizer.md).

For what stands around a run, and where a model is called at all: [Template](template.md), [Planner](planner.md), [Sanitizer](sanitizer.md), [Analyser](analyser.md).

For what is designed and not built (several people, teleport, remote control): [Later](../later.md).

For how it gets built and checked: the [build plan](../plan.md), with its blocks of work and their estimates, and [Testing](../testing.md).

## Worked examples

- [An engineering programme](../examples/engineering-program.md): eighteen phases, field proofs and a month of decisions, tracked in one ticket.
- [A content production run](../examples/content-production.md): one cartoon episode, with a measured day of 35 sessions.
