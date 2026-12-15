# Session

> One conversation of one agent in one harness: one context window and one transcript.

Cluster: who does the work · Related: [Agent](agent.md), [Rotation](rotation.md), [Cache](cache.md), [Event](event.md), [Observability](observability.md)

## What it is

A session is the harness's own unit. It has an id the harness gave it, a transcript the harness writes, a context window that fills up, and a prompt cache. Hive adds four facts the harness does not track: which [agent](agent.md) the session belongs to, and through its agent which [run](run.md) it serves; which **generation** of that agent it is; for a generation that a [rotation](rotation.md) started, the cause of that rotation; and the [placement](router.md) it was started with. The first generation names no cause, and neither does a generation that the harness started by continuing a conversation under a new id of its own, since no rotation started it.

Inside a session:

- A **turn** is one prompt and everything the agent does until it stops. The prompt comes from the person, from another agent, from a schedule, from a rule or from the system (a finished background worker, for example). Hive records which.
- A **step** is one thing inside a turn: a model request, a tool call, a permission decision, a message, a compaction.

## States

```mermaid
stateDiagram-v2
    [*] --> Starting
    Starting --> Running: first prompt in
    Running --> Idle: turn ended
    Idle --> Running: next prompt
    Running --> Waiting: permission or question
    Waiting --> Running: answered
    Running --> Compacting: context limit near
    Compacting --> Running
    Idle --> Ended: rotated, stopped or closed
    Running --> Ended: crashed or killed
    Ended --> Idle: resumed
    Ended --> [*]
```

A session is **lost** when its node no longer reports it and nothing says how it ended. A node no longer reports a session whose harness is gone. What the harness reports under the id of a session belongs to that session, whenever it comes. A reading of its status after its end does not say that it went on: a reading says how the session stood and nothing that it did, and a harness may report it a moment after the end. A session that had ended and goes on is live again, and its end is taken back, for every generation of the agent and every kind of end, a presumed loss included. The end of its agent and of its run are taken back with it, except that a session of an agent that Hive started for a [template](template.md) takes back the end of its agent and never the end of the run. A resume under the same id of the harness carries the whole context over and is never a new generation. A conversation that the harness continues under a new id of its own is a new session: the sources that see both ids report the link, and the link says how the harness derived the session. Where the harness resumed the conversation under the new id, the session is the next generation of the one it continues. Where the harness forked it, it copied the earlier conversation into a new session, and both may go on. A fork is no generation of the session it was forked from: it is a session of the agent that its own start names, its link says where its context came from, and the projection of the tree moves nothing for it. A generation starts with a fresh context, from a handoff, from a pack or from nothing, or under a new id of the harness, and its number follows the sessions that each one continues, as Hive launched them or as the harness reported them (see [Rotation](rotation.md#when-it-fires)). An agent has at most one live session, and that one is its current session. Where none is live, the one that ended last is. Two live sessions of one agent are a finding.

A terminal that the person closes ends the session as `closed` where the harness shut down in order, and as `killed` where its process was killed and a source of Hive saw how it ended, as Hive sees the process of a session that it launched. A harness that is gone with no end that a source saw, as one killed under a session that the person started, reports no end, and its session ends `lost` once the node finds the process gone. An end that Hive caused is written as what Hive meant, `rotated` or `stopped`, whatever a watcher of the process saw.

`Idle` has two meanings that the cockpit separates. An agent can be idle because it waits for its own workers, or because it has finished and waits for the person. Only the second is a [needs-you item](needs-you.md).

## What is recorded for a session

| Fact | Why it matters |
|---|---|
| placement: harness, model, effort, account, node, workspace | the card on the execution graph; cost attribution |
| tokens per request by class: input, output, cache read, cache write | [cost](cost.md) and [cache state](cache.md) |
| context size over time, and each compaction | the main driver of cost in long sessions |
| tools and skills used | what the agent actually did, and what filled its context |
| time: wall clock, split into model, tools and waiting | where the hours went |
| requested model against the model that answered | drift |
| permission mode and each permission decision | audit |

## The transcript

The transcript belongs to the harness. For Claude Code it is a JSONL file per session, with one more file per in-session worker. Its format is internal and changes between versions.

Hive therefore treats it in a specific way:

- Hive keeps a pointer to the transcript, and, if the person wants, a copy as a blob. The pointer is the progress of its import, an event of the kind `import.progressed` ([Event](event.md#kinds)), which names the transcript by the harness's ids of its session and its worker and never by its file.
- Hive never treats the transcript as its only source. Documented surfaces (the event stream of a session Hive started, hooks, telemetry) come first. See [Harness](harness.md).
- A versioned importer reads transcripts for what the other surfaces do not carry, and for sessions that ran before Hive was installed. The importer is pinned to harness versions and tested against recorded fixtures.

What one real transcript already holds, per request: the model and effort, the cache lifetime that was requested, every token class, thinking time, the account fingerprint, and the earlier sessions this one was derived from. The data for the cockpit exists today. What is missing is one place that reads it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| session ids, transcripts, resume and fork | agent, generation, rotation cause and placement on top of the session, and through the agent its run |
| auto-compaction | the record of each compaction and what it cost; the choice to [rotate](rotation.md) instead |
| session titles | titles that follow the agent across rotations |

## Open questions

- Copy transcripts into Hive's blob store by default, or only point at them? Copies survive the harness's retention sweep. They also double the disk use and hold whatever a tool printed.
- How long is a session kept after it ended? The proposal is to keep events for good and prune transcript copies after a set time.
