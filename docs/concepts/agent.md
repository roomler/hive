# Agent

> A durable worker identity with a role, a brief and at most one parent. It lives through one or more sessions.

Cluster: who does the work · Related: [Session](session.md), [Rotation](rotation.md), [Run](run.md), [Swarm](swarm.md), [Router](router.md)

## What it is

The agent is the thing a person points at: "the coordinator", "the reviewer", "worker 3". It has a name, a **role** where something gave it one, a **brief**, a parent where another agent started it (none where the run, a step of a workflow or a [template](template.md) started it), tasks, and a history of sessions. When its context fills up or its account runs out, the session is replaced. The agent is not. See [Rotation](rotation.md).

Three role words are fixed:

- A **coordinator** is the agent at the root of a run. It plans, delegates and integrates. It should stay small: a coordinator that reads every file its workers read pays for that context on every later request. An agent that a step of a [workflow](workflow.md) started is no coordinator: it has no parent, and its record names the step. It gets no role word of its own and is called by its step, as "the agent of the step `review`". Nor is an agent that Hive started for a template: it has no parent, and its record names the template.
- A **worker** is any agent that another agent started.
- A **role** is the reusable description behind an agent: purpose, prompts, skills, allowed tool classes, default tier. Typical roles are researcher, analyst, developer, tester and reviewer. A project adds its own. An agent that nothing gave a role, such as the agent of a session that the person started by hand, has none. A worker that a harness started natively comes with the name that the harness gives its kind of worker, such as `Explore`. The record keeps that name as the harness reported it, and does not read it as a role of Hive: no definition stands behind it, so nothing that a role gives follows from it.

A **brief** is what a worker starts from: goal, scope, constraints, definition of done and references. It should be the worker's whole world. A worker that needs the coordinator's conversation to understand its job was briefed badly.

The coordinator plans the work inside a run. What the run starts from is settled before any agent exists, by the [planner](planner.md): the brief of the agent at the root comes out of the run's plan, and the coordinator writes the briefs of its workers.

## Two ways to host a worker

| | In-session worker | Own-session worker |
|---|---|---|
| What it is | the harness's native sub-agent, inside the parent's process | a separate harness process |
| Placement | shares the parent's harness, account, node and workspace; model and effort can differ | anything: another harness, account, node or workspace |
| Lifetime | ends with the parent's session | survives the parent |
| Good for | short, scoped reading or editing whose result is a summary | long work, parallel edits in separate worktrees, work on another node, independent review on another model family |
| Cost profile | cheap to start; its cache usually has a short lifetime | a full session with its own cache |

Both appear as agents in the same tree. The hosting is a property on the card.

## Plan, goal, observe, act

The inner loop belongs to the harness. Hive does not run it. Hive sees its parts as [events](event.md): the goal (the brief), the plan (a plan-mode result or a task list), the acts (tool calls) and the observations (tool results). Of what the harness reports as its plan, a task list that it keeps is recorded as tasks, which the adapter of the harness mirrors from its hooks ([Task](task-and-checklist.md)), and a plan-mode result is not a kind yet: it is an event of a kind that the block of the importer adds.

Hive owns the outer loop:

```mermaid
stateDiagram-v2
    [*] --> Briefed
    Briefed --> Running: placed and started
    Running --> Waiting: needs you
    Waiting --> Running: answered
    Running --> Rotating: context, cache, limit or tier
    Rotating --> Running: next generation
    Running --> Verifying: says it is done
    Verifying --> Done: checklist holds
    Verifying --> Running: check failed, retry or escalate
    Running --> Stopped: stopped or budget ended
    Waiting --> Closed: run closed while idle
    Done --> [*]
    Stopped --> [*]
    Closed --> [*]
```

"Says it is done" and "is done" are different states. The step between them is a check: tests, a script, a reviewer, or a person at a [gate](workflow.md).

An agent ends `done`, `stopped` or `closed`. It is `closed` where its run was closed with the agent idle: nobody said that it was done, and nothing stopped it. That is the usual end of the agent of a session that a person started by hand, and of one that a person launched into no run.

## Messages

Agents talk through typed **messages**, not free text. Worker to coordinator: `started`, `milestone`, `question`, `blocked`, `done`. Coordinator to worker: `answer`, `nudge`, `pause`, `resume`, `stop`, `rotate`. Where the harness has its own messaging between sessions, Hive uses it. Where it has none, the [toolbelt](tool.md) carries the message. A `question` that only the person can answer goes to the [inbox](needs-you.md) and comes back to the worker that asked, without passing through the coordinator's context.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| native sub-agents and their definition files, with model and effort per definition | roles as one harness-independent file, compiled to each harness's format |
| background sessions and worktrees | the agent identity across sessions, and the tree across processes |
| messaging between sessions in some harnesses | typed messages, with a fallback where the harness has none |

## Sketch

```markdown
---
# .hive/roles/reviewer.md
name: reviewer
tier: deep
tools: [read, execute]
skills: [code-review]
hosting: own-session
---
You review a change you did not write. You are given the diff and the brief
of the agent that wrote it, never its conversation. Report findings with a
file and line, most severe first. Say plainly when you found nothing.
```

A role without `tools` narrows nothing: it may use what its agent's harness and the limits above it allow. `tools: []` gives it no class of tool at all.

## Open questions

- Should a worker be allowed to start workers of its own? The proposal is yes, to a depth the [swarm](swarm.md) sets, default two.
- Names. Workers need addresses that stay valid across rotations. The proposal is `<run>/<role>-<n>`, with a free-text title beside it.
