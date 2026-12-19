# Cache

> **Cache state** is whether a session's prompt cache is warm or cold, and when it expires.

Cluster: seeing and steering · Related: [Cost](cost.md), [Rotation](rotation.md), [Account](account.md), [Scheduler](scheduler.md), [Needs you](needs-you.md), [Prompt](prompt.md)

## What it is

Every request in a session sends the whole conversation again. Providers make that affordable with a prompt cache: the part of a request that matches the previous one exactly is read from the cache at a small fraction of the input price. Writing to the cache costs more than normal input. An entry lives for a fixed time after its last use: minutes by default, or an hour where a longer lifetime is requested and paid for.

A session is therefore in one of three states:

```mermaid
stateDiagram-v2
    [*] --> Cold: session starts
    Cold --> Warm: first request writes the cache
    Warm --> Warm: each request within the lifetime reads it and renews it
    Warm --> Expiring: idle, lifetime nearly over
    Expiring --> Warm: a request arrives in time
    Expiring --> Cold: lifetime passes
    Warm --> Cold: model, account, tool set or early prompt layer changed
    Cold --> Warm: next request rewrites the whole context
```

The arrow from `Cold` back to `Warm` is the expensive one. The request rewrites the session's entire context at the write price. For a session of a few hundred thousand tokens on a top-tier model that is several dollars, and it buys nothing.

## Why it dominates

Three measured facts from one real twelve-hour run (see [the content production example](../examples/content-production.md)):

- The coordinator made 664 requests. They read 171 million tokens from the cache. Those cheap reads were about half of the coordinator's cost, because the context was large and it was read 664 times.
- The coordinator's cache had the hour-long lifetime and never expired in twelve hours, because no gap between its requests reached an hour. Thirty-nine gaps were longer than five minutes. With the short default lifetime, each of those would have been a full rewrite.
- The workers' caches had the short default lifetime. One worker paused for 5 minutes 11 seconds between two requests, eleven seconds past that lifetime. Its next request rewrote 256,000 tokens.

Two consequences shape most of Hive:

1. **What a long session costs is its context size times its number of requests.** Keeping the coordinator's context small matters more than anything else.
2. **Idle time has a deadline.** A session left alone past its cache lifetime costs a rewrite to resume.

## What makes a cache cold

| Change | Why |
|---|---|
| time | the lifetime passed without a request |
| the model | caches are scoped to one model |
| the [account](account.md) | caches are scoped to one organization |
| the tool set | tool definitions sit at the front of every request. See [MCP and connector](mcp-and-connector.md) |
| an early [prompt](prompt.md) layer | everything after the first changed byte is invalid |
| compaction | the conversation was rewritten |
| effort, on some models | depends on the model |

## What Hive does with it

| Feature | Does |
|---|---|
| **countdown** | every session's card shows warm or cold and the time left. The harness reports this. Hive keeps one clock for each model of a session, since a provider keeps a cache for each model, and the card shows the clock that a request of the session moved last, by writing to its cache or by reading from it, whichever its model. A request that touches no cache, such as a call of another model that the harness makes between turns, leaves the card as it was. The next message on a cold cache is priced as writing the context after the last request of that clock's model again, at that model's prices and with the clock's lifetime. The card is empty only where no request of the session wrote to a cache. A session that has no requests of its own shows the cache as the latest reading of its status says it, counting down to the expiry that the reading names, and prices the next message on a cold cache by the context and the model of its latest readings |
| **inbox order** | waiting items are sorted by what the wait costs. A large session whose cache expires in nine minutes is answered before a small one with an hour left. See [Needs you](needs-you.md) |
| **keep-alive, by arithmetic** | a ping that renews the cache costs one cheap read of the context. A cold resume costs one expensive write of it. Hive pings only when the expected saving exceeds the cost of the ping, given how likely the session is to be used again soon |
| **cache guard** | a prompt that nobody typed (a schedule, a message, a finished worker) is not allowed to wake a large cold session. Hive holds it, rotates the session to a small context, and replays the prompt |
| **affinity in placement** | the [router](router.md) does not move a warm session to another model or account without a reason that outweighs the rewrite |
| **paced waits** | a worker with a short cache lifetime is not left waiting longer than that lifetime. See [Loop](loop.md) |
| **rotation before the cliff** | an idle agent is asked for a handoff while its cache is still warm, when the handoff costs little. See [Rotation](rotation.md) |

## One clock

In the existing tooling the cache's warmth is computed in three places. Each of them reads a snapshot written by a fourth, and each applies its own rules about what counts as cold. In Hive it is one projection from [events](event.md), read by everything else.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the provider's cache and its lifetimes | nothing. Hive never touches the cache itself |
| the harness's report of hit ratio, lifetime and expiry per session | the same facts for all sessions in one place, with cost attached |
| a status-line countdown per terminal | the countdown where decisions are made: inbox, router, scheduler |

## Open questions

- The keep-alive needs an estimate of "how likely is this session to be used within the hour". It starts from a fixed rule, which the job `cache` of the [scheduler](scheduler.md) applies: a session that waits for a permission or for the answer to a question, an open needs-you item, will be used, and any other will not. Thirty seconds before such a session's cache goes cold, the job asks for one request that keeps it warm, where `jobs.toml` allows it, and only while the requests for that one wait, the next one among them, cost less in all than the cold start less the read that the resume pays anyway. Where `jobs.toml` does not allow it, the job sets no timer at all, since none of its firings could act. A learned estimate is left to later.
- Is the long lifetime worth its higher write price for workers? Only for workers that wait. That is a routing rule to measure. It should not be a global default.
