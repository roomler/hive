# Prompt

> Instruction text layered into a session. A system prompt belongs to a role, a project prompt to a project, a brief to one agent.

Cluster: what agents can use · Related: [Agent](agent.md), [Skill](skill.md), [Project](project.md), [Cache](cache.md), [Knowledge base](knowledge-base.md), [Optimizer](optimizer.md), [Planner](planner.md), [Sanitizer](sanitizer.md)

## What it is

A session's instructions come in layers. Each layer has one owner and changes at its own pace.

```mermaid
flowchart TB
    L1["Harness base prompt<br/>owner: the harness · changes with its version"]
    L2["System prompt of the role<br/>owner: Hive role file · changes rarely"]
    L3["Project prompt<br/>owner: the project's own file in the repository · changes weekly"]
    L4["Memory<br/>owner: curated per project · small and bounded"]
    L5["Brief<br/>owner: whoever started the agent · new for every agent"]
    L6["Turn prompts<br/>the person, other agents, schedules"]
    L1 --> L2 --> L3 --> L4 --> L5 --> L6
```

| Layer | Says | Lives in |
|---|---|---|
| base prompt | how to use the built-in tools | the harness. Hive never replaces it |
| **system prompt** | who this kind of agent is and how it works | a [role](agent.md) file |
| **project prompt** | the rules of this codebase: build, test, conventions, traps | the project's instruction file (`AGENTS.md`, `CLAUDE.md`) |
| memory | the few durable facts every session of the project needs | the [knowledge base](knowledge-base.md) |
| **brief** | this agent's goal, scope, constraints, definition of done | the run |
| turn prompts | what to do next | the conversation |

## Rules that follow from the cache

A prompt cache matches on the exact beginning of a request. One changed byte invalidates everything after it. The order above is therefore also the cache order: what changes least comes first.

- Nothing that varies goes into an early layer: no timestamps, no ids, no "today is" lines in a system prompt.
- The brief comes after everything shared, so that ten workers of one role share the cached part.
- An instruction that must change in the middle of a session is appended. It is never edited into an earlier layer.

## Keep the early layers small

Every line of a project prompt is read by every request of every session in that project. A long file is paid for thousands of times a day. The remedy is progressive disclosure:

- the project prompt holds what applies to nearly every task;
- procedures move into [skills](skill.md), which load when a task calls for them;
- facts and history move into the [knowledge base](knowledge-base.md), found by search.

The [optimizer](optimizer.md) measures every layer and proposes these moves.

## Along the project tree

A harness finds instruction files by walking up the folders. Where the [project tree](project.md#the-project-tree) matches the folders, a session already gets the project prompt of each level. Where it does not, Hive adds the parents' prompts at launch, from the root down.

## One source, several harnesses

Harnesses read different files (`AGENTS.md` is the most widely read). Hive keeps one source per layer and renders it:

- a role file becomes each harness's own agent definition, or an appended system prompt at launch;
- the project prompt stays in the file the harness already reads. Where two harnesses want two file names, one points at the other.

## Versions

A prompt is a file under version control. The version of each layer is part of what a [session](session.md) was given, and is recorded with it, which [no kind holds yet](event.md#what-no-kind-holds-yet). Two questions then have answers: "which runs used the old reviewer prompt?" and "did cost per completed task change after the project prompt was shortened?".

## What goes in is checked

Every layer that Hive puts together passes the [sanitizer](sanitizer.md) before it is sent: a brief, memory, a handoff or a pack, a message from another agent, an answer from the inbox. A secret value that Hive knows is replaced by its handle. Anything else that looks like a secret is masked. A prompt the person types into a harness cannot be rewritten by a hook, so it is held, with the reason.

The check is code. It adds no model call and no token to any layer.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the harness's base prompt and its flags for appending to it | nothing in the base prompt |
| project instruction files | the size of each layer shown as a cost: tokens per request times requests per day |
| sub-agent definitions per harness | one role file, rendered per harness |
| prompts written fresh for each worker | the brief as a recorded object with an outline |

## Open questions

- A brief outline per role, or free text from the coordinator? The proposal: an outline with required headings (goal, scope, constraints, definition of done, references). The [planner](planner.md) fills it for the agent at the root of a run, and the coordinator fills it for each worker.
- Should Hive lint prompts for cache breakers (dates, ids) before a session starts? It is cheap, and one caught mistake pays for it. It would be one more check in the planner's preflight. The [optimizer](optimizer.md) reports them after the fact in any case.
