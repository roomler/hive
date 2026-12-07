# Event

> An immutable record of one thing that happened, in a shape that is the same for every harness.

Cluster: seeing and steering · Related: [Observability](observability.md), [Storage](storage.md), [Harness](harness.md), [Interceptor](interceptor.md), [Session](session.md)

*Not on the original concept list. It is here because every view in the cockpit is computed from events and from nothing else.*

## What it is

Every harness reports in its own dialect: one writes JSON lines to a file, one streams JSON-RPC, one posts to an HTTP hook, one exports telemetry. An adapter's first job is to translate all of that into Hive's one shape. Everything downstream (the execution graph, cost, the inbox, search) reads events and never reads a harness.

Every event has the same envelope:

| Field | Meaning |
|---|---|
| `id` | unique and stable. The same occurrence seen through two sources yields one event. An id is made or derived, as the kind declares (see [one occurrence, one event](#one-occurrence-one-event)): an event that Hive originates, or of a kind without a key, has a made id, random and ordered by time; an occurrence of a keyed kind that a harness reported with an id of its own has the id derived from its session, its kind and that id; a source's report has the id derived from the event it is about, its kind and its source. A derived id is the same wherever it is derived. A reader takes an id as its writer gave it and never derives it again |
| `at` | when it happened, from the source's clock |
| `node` | where it happened |
| `source` | how Hive learned of it: launch stream, hook, telemetry, status line, transcript import, Hive itself. A later build may name another source, which an older node keeps as it came |
| `run`, `agent`, `session`, `turn` | where it belongs in the tree. An id comes with the ids above it, and each kind says how deep it sits: in no run, as the limit of an account, in a run, at an agent, in a session or in a turn |
| `actor` | who caused it: a person, an agent, a schedule or a rule. With one person it is always that person. The field is there so that the record still reads true [when there are several](../later.md#several-people). A command or an answer always names its actor, and so does a source's report of who prompted a turn. An observation that nobody caused, such as a crash or a limit that was read, names none, and so does an occurrence that someone caused but that not every source of it knows who, such as a tool call: who it was is said where it is known |
| `kind` | what happened, by its family and its kind, such as `run.started` |
| `version` | the version of the kind, a whole number from 1. A kind never changes in place: a change is a new version, and an older version is brought up to it when it is read |
| `data` | the facts for that kind, without the fields above. A node keeps a kind or a version that it does not know as it came, and forwards it unchanged |

What is written is strict, and what is read is kept. A node checks every rule of the envelope and of the kind before it writes an event. A node that reads an event of another node or of another version never drops it and never refuses it for a rule: it reads what it can, and where it cannot read the event in full it keeps the whole text as it came, to store and forward unchanged, with what the text states of its envelope: the id, `at`, `node`, the `source`, the `kind`, the `version` and the ids of the tree, `run`, `agent`, `session` and `turn`, each where it is there and reads as its type. A part of another form, such as a source of another grammar, is left out and the others are kept, so a store finds such an event by its run and its session as it finds one that is read. The version that an event was stored in is read from its text in the same way, also for an event that is read in full and brought up to a later version by its kind's upcast. It reads an event in full only where everything that its text says is in what the node writes for that event again, for the data and for the actor. The names of an object may come in another order. A name may be left out only where the reader fills its value in, as for an optional value, which is where [the exported schema](#the-stored-form) does not require the name, and a name left out where the reader does not is missing, which keeps the event unread. A text may also write a null, an empty list or an empty object for a name that the node leaves out. A list in the place of an object or a number in the place of a name keeps the event unread.

A field that a later version adds to the envelope never changes what the other fields mean. So an older node goes on reading such an event, keeps the field and writes it back. A change of meaning is a new version of the kind.

Ids follow the same split. An id of something that Hive originates, such as a run it launches, is made. An id that Hive gives to something a harness reported, such as a session started by hand, its turns and the agent and the run that Hive makes up around it, is derived from what was reported, so that the same transcript imported twice, into another store or after a store was lost, gives the same ids.

An event of a harness's source may carry an id that Hive made, such as the run and the agent of a session that Hive launched. A source finds such an id where the node holds it, and derives the id where the node holds none, as for a session started by hand. A node that lost what it held derives an id where another node holds a made one. Where both events reach one store, that is a difference between two events of one id, which the store counts like any other.

## Kinds

Families and kinds are named here as they are stored: the stored name of a kind is its family and its kind joined by a dot, such as `model_request.fell_back`. A test holds this table equal to the kinds of the code, and the ledger of kinds holds the versions and the golden files of each, as [the stored form](#the-stored-form) says.

| Family | Kinds | Carries |
|---|---|---|
| `run` | `started`, `ended` | the project, the name, the trigger, the parent run, the shape, the ticket, the owner, the outcome. The goal is the plan's. An end is taken back when a session of the run goes on |
| `plan` | `matched`, `checked`, `question_asked`, `question_answered`, `approved`, `rejected` | the shape, the definition and its version or the draft; the brief, the inputs, what the preflight found, the estimate, what was assumed; each question by its number with its options and recommendation, and its answer; who approved or rejected, and whether the plan was edited |
| `agent` | `started`, `finished`, `message_sent` | role, brief, parent, hosting; how it ended: done, stopped or closed, and who stopped it. An end is taken back when a session of the agent goes on; each typed message, to whom, with its body |
| `session` | `started`, `launched`, `reported`, `ended`, `compacted`, `resumed` | started: the harness, the workspace and the harness's id, from which the session's id is derived. Launched, which only Hive writes: who asked for the launch or the rotation, and for a later generation the cause of its rotation, how the state was carried over (a handoff or a pack) with that body, and the session it continues. Reported, each source's report on a start: the model, the effort and the account it saw, and the harness's lineage of the session. An end that Hive caused, rotated or stopped, names who caused it. Resumed is a session that had ended and goes on under the same id of the harness with its whole context, whatever its generation and its end: no new generation, its end is taken back with its agent's and its run's, and it names the cause and a new placement where there are. A conversation that the harness continues under a new id is a new session. The number of a generation is in no event: the projection of the tree numbers them |
| `turn` | `started`, `ended`, `reported` | the harness's id of the prompt, why it ended: finished, interrupted, or its session ended under it. Who prompted is said where it is known: by the kind that Hive wrote when it prompted, or by a source's report (person or another agent). Where none says, the harness or Hive prompted |
| `model_request` | `completed`, `failed`, `retried`, `refused`, `fell_back`, `reported` | the harness's id of the request, the model that answered, tokens by class, cache read or written by lifetime, what it was billed under; never a cost Hive computed, which a projection prices from the price table. Completed is written for every request that came back, refused or not, and refused is a marker beside it that counts nothing and needs the harness's id. A failure names its error, a retry its attempt, a fallback both models. Reported, each source's report on a completion, a failure, a retry or a fallback, and never on a refusal: the model asked for, the effort, time to first token, duration, the harness's own cost figure, the status of a failure, the wait before a retry, the cause of a fallback. A request sits in a session or a turn of it: a turn, the harness's own calls between turns, a compaction, a rung of a template, a pass of the analyser or the optimizer |
| `tool` | `called`, `finished`, `reported` | the harness's id of the call, the tool and its class, how the call ended. Reported, each source's report on an end: the result size and the duration |
| `permission` | `requested`, `decided`, `reported`, `mode_set` | the harness's id of the call, the tool and its class; what the harness then did. Who answered, where the decision went through Hive, is the answer of the needs-you item raised for the request, so a decision names no actor and no item. Reported, each source's report on a request or a decision: what was asked, and how far a decision reaches in the harness's word. The permission mode of a session, as the harness names it |
| `needs_you` | `raised`, `answered`, `expired` | kind, the question and the options, the recommendation, the deadline; who answered, a person or a standing rule and never an agent, and the answer. An item raised for a permission names the event of the request. An item of no run, as a held firing or a limit seen while nothing runs, sits in no run and names no agent |
| `task` | `created`, `updated`, `item_checked`, `check_failed` | the title and the checklist, status, owner; who checked and the evidence, or no one for a script; how a checking script ended when it failed |
| `account` | `limit_observed`, `profile_changed` | the account and the window, used share, reset time; the harness and the account now signed in to it, or none |
| `placement` | `decided` | the chosen placement and its reason, and whether it was reported (shadow), shown (advise) or applied (enforce). What the router decided may differ from what the session runs with |
| `schedule` | `fired` | when a firing was due and what came of it: started, queued, skipped, deferred, held or missed |
| `loop` | `iteration` | each iteration, whether its condition held, the exit of its script and the stop rule that ended it |
| `workflow` | `step_started`, `step_finished` | the step, its kind, which visit of it, and the place of its item at each level of `foreach`; how it ended, the exit of a script step, the child run of a swarm step, the needs-you item that answered a gate, and the outputs by name as bodies. The inputs are the plan's |
| `artifact` | `produced` | what and where: its kind, with a commit's hash, a pull request's id, a file's workspace and its path inside it, or a short name the recorder gave the kind; its body; the tasks it belongs to |
| `analysis` | `finding_recorded`, `proposal_made`, `proposal_decided` | what a finding is about, the statement and the evidence, the detector, or none for the diagnosis by the envelope's agent; the target, the findings behind it, the diff, the effect expected, the saving per day; the person who decided and the commit |
| `template` | `ran` | which template and version, at which point, the rung that answered and the agent of an agent rung, duration. Every use is an event. Its cost is the cost of its agent's model requests |
| `route` | `checked` | from, the landscape and the node it reaches, what each part of the route answered, the verdict |
| `secret` | `used`, `denied`, `caught`, `exposed` | the handle and how it was delivered, or why the vault refused it: outside its scope for the project, the role or the node, or unknown; the handle or the name of the pattern, the door and what was done there: replaced, masked, held or refused; by whom. Never the value |

## From many sources to one log

```mermaid
flowchart LR
    S1["launch stream<br/>sessions Hive started"] --> N
    S2["hooks<br/>sessions started by hand"] --> N
    S3["telemetry"] --> N
    S4["status line"] --> N
    S5["transcript import<br/>history, and gaps"] --> N
    S6["Hive itself<br/>router, scheduler, inbox"] --> N
    N["normalise and deduplicate"] --> L[("event log<br/>append-only")]
    L --> P1["projection: runs and agent trees"]
    L --> P2["projection: cost and limits"]
    L --> P3["projection: cache state"]
    L --> P4["projection: inbox"]
    L --> P5["projection: relations"]
    L --> X["export: OpenTelemetry"]
    P1 --> C["cockpit · CLI · API"]
    P2 --> C
    P3 --> C
    P4 --> C
    P5 --> C
```

- **Deduplication** matters because the same model request can arrive three times: from a hook, from telemetry and from the transcript. Its id comes from the harness's own request id, so the three are one event, as the next section says.
- **Order** is kept per session. Across sessions there is only time, and clocks on different nodes differ.
- **Late events are normal.** A node that was offline forwards hours later. Projections accept events in any order.

## One occurrence, one event

Two events with one id say the same: the same data, the same ids of the tree, the same node and the same actor. Only `source` and `at` may differ, because they belong to the report: who told Hive, and when by that source's clock. So every kind declares how the id of its event is given, and that decides which sources may write it.

| Class | Id | Who writes it |
|---|---|---|
| keyed by its occurrence | derived from the session, the kind and the harness's own id of the occurrence | every source that can form the key. It carries only what every such source reports alike, and names an actor only where every one of them names the same |
| a source's report | derived from the event it is about, its kind and the source. It names that event and the kind of that event | each source that knows more about that event than the event says, once |
| without a key | made | one source for an occurrence: Hive for what Hive did, and for what a harness reported, the source that the adapter of the harness names for the kind |

- **What only some sources know is a report.** A report names the event it adds to in `about`, and the kind of that event in `on`, under which its facts sit, so that the kind of the event says which facts fit and a report says what it is about even when its event comes late or never. Each of its facts is optional: an absent fact means that this source does not say, never anything else. A report whose `on` differs from the kind of its event is a difference that a projection counts; no rule between two events is checked when a report is written. A second import by the same source gives the same id, and two sources never meet on one id. A projection joins a report to its event by `about`, in whatever order they come, and a report whose event never comes is kept and adds nothing. A projection that needs one value of a fact that several sources report picks it by a precedence that the projection states.
- **What only Hive knows, because Hive did it, is a kind that only Hive writes**, keyed by nothing and written once: that Hive launched a session and why, how the state of a rotation was carried, what the router chose, and who asked Hive to launch a session or to prompt an agent.
- **A source that cannot form the key of a keyed kind does not write that kind.** Where a harness gives no id of an occurrence at all, the event has a made id, and one source writes that kind for that harness. How an importer keeps from writing an event of a kind without a key a second time is the importer's to hold.
- **A store holds one event of an id**, chosen by a fixed rule that does not depend on the order in which the events came, such as the source that comes first in a stated order of sources and then the earlier `at`, so that two stores that hold the same events show the same event for every id. A difference in anything other than `source` and `at`, and the version as the next point says, is an adapter's mistake: the store keeps the event of its rule and counts the difference, so that it can be seen.
- **Two builds may write one occurrence in two versions of its kind.** The id holds no version, so the two events have one id, and what both versions carry is the same in both. Which of them a store holds is part of the store's rule.

## The stored form

The form of every event is exported as a JSON Schema (draft 2020-12) in [`crates/hive-core/schema/event.schema.json`](../../crates/hive-core/schema/event.schema.json), for readers that are not written in Rust. It holds the envelope and, for every kind of this build, its stored name and version, the ids of the tree down to its depth, whether it names an actor, and its data under `$defs` by the stored name of the kind. The file is derived from the types and never edited by hand: a test holds it equal to them, and writes it anew when the tests run with `HIVE_GOLDEN=add`. The exported schema says what this build writes, each kind in its current version, and an older version is the reader's own, read through the kind's upcast, and its golden file holds that it still is. A reader that is not written in Rust is handed events as a build writes them.

Every object of the data refuses a field it does not know, and every text is one of a list of values or is held by a pattern and a greatest length, so no field for prose can come in unseen. The envelope is the one object that admits more, because a reader keeps a field of the envelope that a later build adds. A pattern is ASCII text with no class that needs a table of Unicode properties: a type that takes characters beyond ASCII, such as a reported name or a path inside a workspace, names them by ranges of code points, which a reader with the `u` flag of ECMA-262 reads alike. A test holds every schema that a type writes by hand to that type both ways, at random texts and at fixed texts at its edges, and every bound of a repetition in its pattern is pinned by such a fixed text, which the pattern with that bound one looser would take.

Every whole number has a lowest and a highest value, and none is above 2^53 - 1, so that every reader holds it exactly. It carries no `format` of its width, such as `uint32`, which JSON Schema does not define and a strict validator refuses: the schema names only formats that JSON Schema defines, `uuid` alone today. A list that the types never leave empty says `minItems`, and a list of plain values that holds each value once says `uniqueItems`. A test holds the schema to the reader at every whole number of every kind, by its place in the event of that kind, and at every list: the lowest and the highest value are read and one beyond either is not, and an empty list is read exactly where the schema takes one.

What the exported schema cannot say, and the reader holds:

- **The rules across fields,** of these classes: which actor a kind names; the ids of the tree without a gap, down to a depth that may depend on the data; facts that come together or not at all, such as the cause, the carry and the continued session of a later generation; one of two that has to be there, such as an answer that chooses an option or says something; a field that another field asks for, such as a parent run where another run started it; a value that has to be one of another field's, such as a recommended option or a listed account; and a number that has to agree with another fact, such as an exit code with what passed, the ends of a range, or the lifetimes of the writes to the cache in ascending order. Each kind states its rules in the doc comments of its type and of its check, `Event::new` holds them when an event is made, and the reader keeps an event that breaks one unread. The schema says none of them, and this page does not list them all. `ACROSS` in `crates/hive-core/src/schema/reader.rs` names each rule that decides at a whole number or at a list, at an edge or at a number that no event of the kind fills, since those are the places that the tests of the schema try, and `UNREACHED` in `crates/hive-core/src/event/golden.rs` names a part of the schema that a rule keeps every event of a kind from reaching.
- **An order and an element twice:** the order of a list that is sorted, and an element twice in a list of objects.
- **A whole number written with a fraction or an exponent,** such as `1.0` or `1e3`, which JSON Schema takes for a whole number and the reader does not.

Every version of every kind has a golden file, `crates/hive-core/golden/<kind>/v<version>.jsonl`: events of that kind and version in their stored form, the envelope and the data, one per line. They are a few of the kind's generated events that together fill every place that the generator fills: every name inside an object, by its path and the variant that it sits under, and every variant, in the data and in the envelope. They are the fewest where the search for them ends within its limit, and the greedy choice where it does not. Two places that exclude each other are filled in two events. So a reader or a writer of a type that changes what is written for a place fails on a golden file, even where the schema stays as it is. A golden file is written once and never again, because a generator drifts with an upgrade or a change of strategy, and that must never force a new version of a kind. A test reads every golden file: every event of the current version is taken by the exported schema, read in full and written back byte for byte, an event of an older version is read and brought up to the current version by the kind's upcast, and a file of a kind or a version that the build does not know fails. Every golden event of a source's report is about a golden event of the kind that it names, and tests hold that the generated events of a kind reach every part of the schema of its data and that its golden events fill every place that they fill. The family and the kind of every kind of this build are names that the name types of `hive-core` take, which refuse a name that Windows reserves for a device, so that the golden folder of every kind can be checked out on every system; a reader still reads the wider grammar of a kind of another build.

Reading and writing back does not see every change of form: an old file lacks a new optional field and writes back the same, and it holds no new variant of an enum. So the ledger of kinds, `crates/hive-core/golden/ledger.txt`, holds a line for every version of every kind: its family, its kind, its version, and the SHA-256 of the canonical text of the kind's schema in that version, and the SHA-256 of its golden file. The canonical text has its keys sorted, every list whose order says nothing sorted (the variants of an enum, the names that are required, the types of a field), and no words that only describe, so that a doc comment or the order of the variants never moves it and every change of what is stored does. A test holds the line of the current version of every kind against the schema of the build, and every golden file against its line, so that a golden file changed by one byte fails even where it still reads and writes back. A line is never changed once written. The ledger holds the form of a kind and not its rules across fields: a rule that is tightened keeps stored events unread without moving a line. So from the freeze a rule that refuses what the version took before is a new version as well, and a review holds this, since no test can.

Adding is a deliberate act. With `HIVE_GOLDEN=add` the tests write the missing golden file of the current version of a kind and its missing line of the ledger, in its place in the order of the file, so that two changes that each add a kind do not both write the last line. They never change a golden file or a line that is there, and without the variable the tests write nothing. Every test reaches the golden files and the ledger by one way, which adds what is missing first, the golden files before the lines, so a golden file that is missing beside its line is written back in the run that adds it. Adding runs under `cargo test`, as `HIVE_GOLDEN=add cargo test -p hive-core`, where the tests of one run share one process and its lock. nextest runs every test in a process of its own, where two tests could write one file at once, so with the variable set under nextest the tests refuse to run and write nothing.

A version is added in four steps: the kind's version is raised, an upcast from the version before it is written, the tests run with `HIVE_GOLDEN=add` to write the new golden file and the new line, and the old file and the old line stay. Until the freeze of block B07, nothing is stored in the field yet, so a kind may still be corrected in place: its golden file and its line are deleted, together with the golden files and the lines of the reports about it, and the tests run with `HIVE_GOLDEN=add` write them anew, visibly in the diff. The messages of the tests name both hashes and this way. From the freeze, a change of form is always a new version. An upgrade of `schemars` that moves every hash enters the lines again in the same change as the upgrade, and the golden files, which do not change, prove that no stored form moved.

## Content is separate

By default an event carries facts **about** what happened: ids, names, numbers, durations. It does not carry what was said. Prompt text, model output and tool output are bodies. They are stored as blobs and referenced from the event. A body passes the [sanitizer](sanitizer.md) before it is written, and is subject to retention. See [Storage](storage.md).

This keeps the log small and safe to forward between nodes. Showing a cost breakdown never requires reading anyone's prompt.

## A standard on the way out

Hive's internal kinds follow the OpenTelemetry conventions for generative-AI systems where those exist: agent invocation, tool execution, model request, token usage. Those conventions are still marked as in development, so Hive keeps its own stable shape internally and maps to them when it exports. Any telemetry backend can then show Hive's data, and the cockpit does not have to become a general dashboard tool.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| every harness's own stream, hooks, telemetry and files | one shape and one log |
| OpenTelemetry and its backends | the mapping, so those backends work unchanged |
| per-tool journals in today's scripts, each with its own format | nothing. They are replaced |

## Open questions

- How fine-grained should stored events be in the long run? Every tool call of every worker adds up to millions of rows a month. See retention in [Storage](storage.md).
- Is prompt text ever part of an event? The proposal is no, with a per-project switch for people who want full-text search over their own prompts.
