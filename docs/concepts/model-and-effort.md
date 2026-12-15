# Model, effort and tier

> A **model** is one specific language model a harness can call. **Effort** is the reasoning depth requested from it. A **tier** is a named class of capability and price that resolves to a concrete model and effort on each harness.

Cluster: what runs the work · Related: [Router](router.md), [Cost](cost.md), [Cache](cache.md), [Harness](harness.md)

## What it is

Model and effort are the two dials that set what a session costs and how well it reasons. Every harness exposes them, each with its own names and its own precedence rules.

A **tier** puts one harness-independent name on a pair of dial settings. Policies are written against tiers, and each adapter maps a tier to what its harness understands. A rule such as "reviewers run on `deep`" then holds on every harness.

| Tier (proposed names) | Meant for | Resolves to, per harness |
|---|---|---|
| `deep` | planning, architecture, hard debugging, review of risky changes | the strongest model at high effort |
| `standard` | most implementation and scoped research | a mid-priced model at medium effort |
| `fast` | mechanical edits, formatting, file moves, summaries | a small model at low effort |
| `bulk` | reading many files or clips, extraction over large inputs | a small model, large context, low effort |
| `max` | the rare task where correctness matters more than cost | the strongest model at its highest effort |

The five tiers and their names are decided. The mapping is configuration. It changes when a vendor ships a model, and the policies do not.

The mapping is the `[tiers.<harness>]` tables of the [router](router.md)'s file. The file that Hive ships holds them for every harness that it ships an adapter for, and a file of the installation or of a project names a tier only to change it. A model is written as the harness takes it, and an effort too, left out where the model has none to set. Each begins with a letter or a digit, so that a harness never reads a setting as a flag of its own. A tier that a file names replaces the dial of the file below whole: a dial without an effort sets none, and the harness takes its own. The shipped file names each model by an id of the price table that ships with it, and never by an alias, which follows the vendor's newest model and would leave a tier without a price on the day it moves. The two files change together when a vendor ships a model. A person's file may name an alias, whose cost is unknown until a row of a price table names that spelling.

```toml
# ~/.hive/router.toml   (syntax not final: what the shipped file holds for Claude Code)
[tiers.claude-code]
deep = { model = "claude-opus-5-5", effort = "high" }
standard = { model = "claude-sonnet-5-5", effort = "medium" }
fast = { model = "claude-haiku-5-5", effort = "low" }
bulk = { model = "claude-haiku-5-5", effort = "low" }
max = { model = "claude-opus-5-5", effort = "max" }
```

## What the dials do

- **Effort is the first lever inside one model.** The top levels repay their cost only on hard problems. Vendors now say this in their own guidance: start one or two levels below the maximum and raise only where a gain is measured.
- **A lower effort on the strongest model can beat a higher effort on a weaker one**, and it keeps one cache. That alternative should be measured before a cascade of several models is built.
- **A model switch always rewrites the prompt cache.** Caches are scoped to one model. An effort change may or may not, depending on the model.
- So the tier **binds when a session starts and when it rotates**, not in the middle of a session.
- **Precedence is a trap.** In at least one harness, an environment-level effort setting overrides the effort written into a worker's own definition. A machine configured for maximum effort then runs every worker at maximum, whatever the worker's definition says. Hive sets effort in exactly one place per session.

## How it fits

- The [router](router.md) picks a tier. The [adapter](harness.md) turns it into flags, environment or a generated agent definition.
- Each model request is recorded as an [event](event.md) with the model that answered, and each source that saw the request reports the model and the effort that were requested, where it knows them. The model requested is the one that a fallback of the same request names as the model it fell back from, where there is one, else the one that a report names, and else it is unknown. A difference between the model requested and the model that answered (a fallback, a silent reroute) is flagged on the session as **drift**. One model has several spellings, such as an id with a date beside the plain one, and two spellings are one model where one model of the price table lists both. So a request drifts where the two models are known and differ, and the same text or two spellings of one model is no drift. Where the model requested is unknown, nothing says which model answered, or a spelling is one that the price table does not list, such as an alias that follows the vendor's newest model, the request is not judged: it is counted apart, and never as no drift. Each request of a session counts once, as answered by the model requested, as drift, or as not judged.
- [Cost](cost.md) is computed for each request from a price table. A row holds for a model, a token class (input, output, cache read, cache write by lifetime), the conditions the request was billed under, such as fast mode or batch, and, where it changes the price, the length of the prompt. A request is priced by the fitting row that names every condition of each other fitting row, with a threshold at least as high, and its cost is unknown where no row is that specific. A condition that the table does not know makes the cost unknown. The table ships with Hive, carries a date, and can be overridden.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the harness's model and effort settings, per session and per worker definition | tiers, so one policy covers every harness |
| token usage reported by the harness per request | a dated price table and cost per request |
| vendor guidance on effort | the measurement to apply it: cost per completed task, by tier |

## Open questions

- Should a tier also carry a cache lifetime and a context-size limit, or do those belong to the [router](router.md) rule?
