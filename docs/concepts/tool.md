# Tool

> An action an agent can invoke, such as reading a file or running a command.

Cluster: what agents can use · Related: [MCP and connector](mcp-and-connector.md), [Interceptor](interceptor.md), [Skill](skill.md), [Agent](agent.md)

## What it is

Tools come from three places:

| Source | Examples | Portable across harnesses? |
|---|---|---|
| **built into the harness** | read, edit, write, notebook edit, search by pattern, search by content, run a command, read a background command's output, fetch a page, start a sub-agent | no: every harness names and shapes them differently |
| **defined in-process through a harness's SDK** | a function registered as a custom tool in the SDK's own language | no: tied to that SDK |
| **offered by an MCP server** | a database query, a browser, a tracker, anything | yes |

Hive leaves the built-in tools alone. They are the harness's strength. Hive's own tools go out the portable way, as one MCP server called the **toolbelt**.

## Tool classes

A policy written against tool names breaks on the next harness, where `Edit` is called something else. Policies are therefore written against **tool classes**:

| Class | Covers |
|---|---|
| `read` | reading and searching files |
| `write` | creating and changing files |
| `execute` | running commands |
| `network` | fetching pages, calling APIs |
| `browser` | driving a browser |
| `delegate` | starting other agents |
| `connector:<name>` | the tools of one [connector](mcp-and-connector.md) |

A [role](agent.md) lists the classes it may use. The adapter turns the list into the harness's own allow and deny rules. A reviewer gets `read`, `execute`. A publisher gets `browser`, `connector:youtube`.

A tool that keeps the harness's own lists or talks to the person has no class: it reaches nothing that a policy guards. A class would let a role that lacks it take away an agent's own task list, and a class of their own would be a value that no policy needs. The card shows those tools last, under no class, and the effect of the tools of a task list shows as the [tasks](task-and-checklist.md) that they keep.

## The toolbelt

The toolbelt is the set of tools Hive gives every agent, whatever harness it runs in:

| Tool | Does |
|---|---|
| `task_list`, `task_update`, `check_item` | read and update [tasks and checklists](task-and-checklist.md) |
| `message_send` | send a typed message to another [agent](agent.md) |
| `ask_person` | raise a [needs-you item](needs-you.md) and wait for the answer |
| `kb_search`, `kb_get` | search the [knowledge base](knowledge-base.md). `kb_get` returns an entry with its [relations](knowledge-base.md#relations-and-the-knowledge-graph) one step out |
| `connect` | get a ready connection for a [handle](vault.md), without seeing the secret |
| `agent_start` | start a worker through Hive, so the [router](router.md) places it |
| `artifact_add` | record something the run produced |
| `handoff_write` | store a handoff where the next generation will find it |

It is offered over a local HTTP endpoint, with a stdio shim for harnesses that want a child process. A tool that takes long returns a job id and a way to poll, because not every harness's MCP client handles long-running calls.

## What Hive observes

Every tool call becomes an [event](event.md): which agent, which tool, and how the call ended: it returned its result, it reported a failure, it was refused before it ran, or it was cut off. How long it took and how large the result was are what a source reports of the end, where that source knows them. Result size matters. Tool output is what fills a context window, and the context is re-read on every later request. The cockpit can show, for each session, which tools returned the most bytes into the context.

The card of an agent in the execution graph lists its tools by class, with their calls, failures and time, next to the tools it was given and never called. Each can be previewed: the definition as the model saw it, and what that definition costs in every request. See [Run](run.md#inside-a-card).

Two checks stand on this path, and both are code. Before a call runs, the [sanitizer](sanitizer.md)'s rules on paths and commands can refuse it. After it, the result is checked where the harness or the gateway allows a result to be changed.

```mermaid
flowchart LR
    A["agent"] -- "built-in tool" --> H["harness runs it"]
    A -- "MCP tool" --> M["MCP server"]
    A -- "toolbelt tool" --> T["Hive toolbelt"]
    H -. "hook: before and after" .-> D["daemon"]
    M -. "hook, or the gateway" .-> D
    T --> D
    D --> E[("events")]
```

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the harness's built-in tools and permission rules | tool classes, compiled into those rules |
| custom tools through a harness SDK | nothing. Hive's own tools go over MCP so they work everywhere |
| MCP | the toolbelt |
| per-call permission prompts | the prompt delivered to the [inbox](needs-you.md), answered from anywhere |

## Open questions

- How fine should tool classes be? `execute` covers both `ls` and `rm -rf`. Finer rules (command patterns) exist in every harness, and they differ. The proposal: classes in Hive, and patterns left in the harness's own settings for now.
- Should `agent_start` become the only way to delegate? See the open question in [Swarm](swarm.md).
