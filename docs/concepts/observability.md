# Observability

> What Hive can show about work in progress and work done, at every level from one model request to a whole project.

Cluster: seeing and steering · Related: [Event](event.md), [Cost](cost.md), [Cache](cache.md), [Run](run.md), [Cockpit](cockpit.md), [Harness](harness.md)

## What it is

The complaint that started this design: one prompt starts a tree of agents, and the terminal shows a spinner. Which worker is running? On which model? Is it waiting for me? What has this cost so far? The information exists on disk and in the harness's own telemetry. It is not gathered anywhere.

Observability in Hive is one [event](event.md) log and a set of roll-ups over it. Every level of the tree carries the same kinds of numbers.

## Levels

```mermaid
flowchart TB
    S["Step<br/>one model request or tool call"] --> T["Turn<br/>one prompt until the agent stops"]
    T --> SE["Session<br/>one context window"]
    SE --> A["Agent<br/>all its generations"]
    A --> R["Run<br/>the whole tree"]
    R --> P["Project"]
    R --> AC["Account"]
    R --> N["Node"]
    R --> D["Day, week"]
```

## What each level shows

| Level | Identity | Money and tokens | Time | Health |
|---|---|---|---|---|
| **step** | tool or model, effort | tokens by class, cost | duration, time to first token | failed, retried, refused, fell back |
| **turn** | who prompted | sum of its steps | duration, split into model, tools and waiting | interrupted, permission asked |
| **session** | placement, generation | sum of its turns; context size over time | wall clock, with the same split | cache state, compactions, drift |
| **agent** | role, brief, parent, hosting | sum over generations | wall clock, with the same split; waiting by cause: workers, the person, a limit | rotations and their causes, tasks done |
| **run** | goal, trigger, shape | sum over the tree; share of coordinator and workers | start to outcome | needs-you count, budget used, failures |
| **project, account, node, day** | the dimension | totals and trends | | limits used, cost per completed task |

Every card in the [execution graph](run.md) shows the same block of numbers. Opening a card shows the level below it. The three parts of a duration are defined under [Run](run.md#durations).

Next to the numbers, a card lists what the agent was given and what it used: tools, MCP servers, connectors, skills, scripts, and the [templates](template.md) that acted on it. Each can be previewed. See [Run](run.md#inside-a-card).

What is not an agent is measured the same way. A plan, a script step, a gate and an analysis each have a duration, a cost and an outcome, and each use of a template records which rung answered: code, a script or an agent.

## Where the facts come from

Each harness offers several sources, and none of them is complete alone. For Claude Code, from its documentation:

| Fact | Launch stream | Hooks | Status line | Telemetry | Transcript |
|---|---|---|---|---|---|
| session start and end | yes | yes | | yes | yes |
| which sub-agent did what | yes | yes | | yes | yes |
| tokens by class per request | yes | | current only | yes | yes |
| cost | per run, an estimate | | per session, an estimate | yes | computed from the price table |
| model and effort per request | model | effort | both | both | both |
| cache hit ratio, lifetime, expiry | | | yes | | from the requests |
| subscription limits | events | | yes | | |
| waiting for the person | permission events | yes | | | |
| tool calls and durations | yes | yes | | yes | yes |

The adapter merges whatever sources are available and deduplicates by the harness's own request ids. For a session Hive launched, the stream is enough. For a session started by hand, hooks and the status line carry the live picture and the transcript fills the gaps.

Two cautions belong here:

- **Cost is an estimate.** The harness computes it at list price on the client. It is not a bill, and on a subscription nothing is billed per token at all. Hive labels it as API-equivalent. See [Cost](cost.md).
- **A parent's totals may not include its workers.** Some harness totals cover only the main conversation. Hive sums the tree itself.

## Out, as a standard

Hive exports its events as OpenTelemetry traces and metrics, using the conventions for generative-AI systems where they exist. A run is a trace, an agent is a span below it, each session of the agent is a span below that, and model requests and tool calls are spans below their session. Any backend that understands those conventions shows the same tree with no Hive-specific work.

It works in the other direction too. Hive's daemon accepts the telemetry that harnesses already emit, so it can be the only collector a machine needs.

The export is one more reader of the log. It reads with a reader of its own into projections of its own, on a thread of its own, so the ingest never waits for it. A collector that is slow, refuses or cannot be reached holds back the export alone, which catches up when the collector answers again. A post ends within a minute however the collector answers, and a stop of the daemon ends a post in flight within a fifth of a second and the time to shut its socket. A stop while the export starts waits besides for its first read of the whole log.

### Switching it on

The export is off until the file `export.toml` stands in the home, `~/.hive/`. The daemon reads it at its start, so a change takes effect at the next start. A file that does not read keeps the export off, and the daemon says why in its log and goes on. Where the file stands, the export runs as a part of the daemon beside the server. It takes the prices, the zone of the installation and the names of the projects and the nodes as the daemon knows them at that start, so a change of them reaches the export at the next start too. The daemon stops it before it closes its store. Under a thousand hooks a second, with every post of the export failing, the hooks are answered within the same budget as with the export off. The memory of the export grows with the log, since its projections keep every run, agent, session and step that it has read, and while the collector cannot be reached it grows with the outage too, by every run that waits to be sent. A pass that tries again after an outage builds the spans and the bodies of every run that is due before its first post, so the peak of that pass grows with the length of the outage. A bound on this memory comes later, in the name of block B21.

```
endpoint = "http://127.0.0.1:4318"
sampling = 0.25
settle = 30
interval = 60

[headers]
x-scope = "team-a"
```

- `endpoint` is the base of OTLP over HTTP. The export posts JSON to `<endpoint>/v1/traces` and `<endpoint>/v1/metrics`, on the port 4318 where none is written. Phase 1 sends `http` alone: where a backend asks for TLS, a collector on the node carries the data on to it. One dot at the end of the host is passed over, and a host that ends in a number is refused unless it is an IPv4 address of four decimal numbers, since a resolver reads `127.1` as `127.0.0.1`. The daemon's own port on this node is refused, `localhost` and a name below it included, so the export never sends into the daemon itself.
- `off_node_in_clear = true` lets the endpoint name a host that is not this node: not `localhost`, a loopback address or the unspecified address. Without it such a host is refused, since `http` carries the names of runs, agents, projects and nodes to it in clear, and the headers with them. A name below `localhost` counts as off the node here, since a resolver may ask a server of names for it.
- `headers` go with every post. A name is read in lower case. The names that the export writes itself are refused: `host`, `content-length`, `content-type`, `connection`, `transfer-encoding` and `user-agent`, and so are `expect`, which asks for an interim answer, and a value with a control character other than a tab in it. No value is written to a log or shown, and no error holds one. Headers that go in clear to a collector off the node are said once, at the start. From phase 2 a value may be a [handle](vault.md) of the vault, `authorization = { handle = "vault:otel/token" }`, which phase 1 refuses with its reason.
- `sampling` is the share of runs whose traces are sent, from 0 to 1. A run is sent whole or not at all, by its trace id, as the ratio sampler of OpenTelemetry decides, so every node keeps the same runs. The metrics are never sampled. Every run is sent where the share is not written.
- `settle` and `interval` are whole seconds from 1 to 3600, 30 and 60 where they are not written. [When a run is sent](#when-a-run-is-sent) says what they do.
- `late` is how long the export waits for a fact that comes late before it goes on without it: the report of the lineage of a session started by hand, before the first send of the run that Hive opened around it ([The tree of spans](#the-tree-of-spans)), and the start of a session, before its steps count in the metrics ([The conventions](#the-conventions)). Whole seconds from 1 to 3600, as `settle` and `interval` are. Where it is not written it is twice `settle`, cut to an hour where that would pass it.

### The tree of spans

| Span | Name | Kind | Parent |
|---|---|---|---|
| run | `invoke_workflow <run name>` | internal | none: it is the root, and the id of the trace is the id of the run |
| agent | `invoke_agent <agent name>` | internal | its parent agent, else the run |
| session | `session g<n>` | internal | its agent, in the order of the generations |
| model request | `chat <model>` | client | its session |
| tool call | `execute_tool <tool>` | internal | its session |

A step of an agent that a session hosts stands under that agent. A step whose session the tree does not hold yet stands under its agent, else under its run, so every span but the run's has its parent in the trace. A run that another run absorbed sends no trace of its own: its spans stand in the trace of the run that absorbed it. Hive learns of an absorption from the report of the lineage of a session started by hand, which may join it to another session and absorb the run that Hive opened around it. So the first send of such a run waits for that report, or for `late`. A run absorbed within that bound sends no trace. Past the bound, a late absorption leaves the trace that was sent: a backend then holds that trace, with its own root, and the session and its steps again under the same span ids in the trace of the run that absorbed it, so a sum over spans counts them twice.

The ids follow from the ids of Hive alone. The id of the trace is the id of the run, and the id of a span is the first eight bytes of the SHA-256 of its kind and of the id of what it stands for. So the same log gives the same trace on every node, at every start, and for every order in which its events came.

A request carries its tokens as the conventions count them, the input with the reads of the cache and the writes to it counted in, its cost by the price table under `hive.cost.micros`, and the time to its first token. A request that failed is a span with its `error.type` and the status of an error. A tool call carries its tool, its class and the size of its result, never the result.

### The conventions

The export follows version 0.1.0 of the semantic conventions for generative-AI systems, the first release of their own repository, which builds on version 1.45.0 of the core conventions. The scope of every batch names that version in the attribute `hive.gen_ai.conventions`. No URL of a schema is sent, since that release publishes none. A fact that the conventions name goes out under their key, as `gen_ai.usage.input_tokens`. A fact of Hive's own goes out under a key that begins with `hive.`, as `hive.run.id`. A later version of the conventions is a change of the export and of this page.

The metrics are sums since the switch-on, sent at each `interval`. They count the tokens of the requests by class, with the modality `unknown` since no harness says it, and their cost in micro-dollars, `hive.cost`. A series of requests names the provider, the model that the request asked for as its span does, the model that answered, and the harness. Three histograms in seconds hold the duration of the requests, the time to their first token and the duration of the tool calls. The duration of a call is that of its span, from its event to the event of its end.

A series never moves, so a sum never counts a request twice. The steps of a session count once the tree holds the start of the session, or once `late` passed since a batch first found them. Past that bound they count under a series with no harness and no provider, the series of a session whose start never came, and they stay there when the start comes later. A request counts under the model that it asked for as that stood the first time it was counted.

- **A sum that falls**, as a replaced event can make it, starts again at the time of its batch. Its value is then what was counted after that start, by the position of the log, as OTLP means a reset: a backend keeps what it counted before the fall and adds what comes after.
- **A series that stops**, as the series of a replaced event can, is not ended or corrected, and a backend keeps its last value.
- **A late absorption** leaves the trace that was sent, as [The tree of spans](#the-tree-of-spans) says, and moves no series.
- **A restart** sets the start of every series to the switch-on, and a backend sees a reset. It fixes the series of each session again from what the log then holds, so the steps of a session whose start came past the bound move to its harness, and a backend that sums both series counts them twice.

### When a run is sent

Each run goes out as one trace, at times that the clock of the daemon decides:

- once no event of the run came for `settle`;
- while its events keep coming, once the first event that its last send does not hold has waited for `interval`, so no event waits longer than that.

The traces and the metrics are held alone. A collector that refuses one signal, or cannot take it now, holds back that signal, and the other goes out when it is due. So a backend that takes one signal alone gets it.

Where the clock of the daemon goes back, each due time that stands more than its own interval after now is lowered to now and that interval, so such a clock delays a send by one interval at most.

A run that is still open is sent all the same. Each of its open spans carries the time of the latest event under it as its end, and the attribute `hive.open`. A span is sent again under the same ids when it changes, and only then. A backend that keeps both copies of a span that was sent twice shows it twice.

The export sends from its switch-on: a run whose end stands before it is not sent. An ended run that was sent whole and had no event for an hour is forgotten, and an event of it after that sends it whole again.

### The state, and a restart

The export keeps what it sent in `export/state.json` in the home: the endpoint, the time of the switch-on, the position of the log that it read, and the runs still to send. At a start of the daemon it sends again, whole, every run that an event after that position touched and every run still to send. So the collector takes each span at least once, and a span sent just before a stop may come twice. A state for another endpoint starts afresh, as a switch-on, and the new collector takes what comes from then. A state that does not read starts afresh too, and the export says so. A state that could not be read, as a file that another program holds for a moment, is not one that does not read. The export says so once, keeps no state over it, and sends from now meanwhile. It tries the load again at each pass, and once the state reads, it sends from the time of the switch-on that the state holds, and every run that the state holds. A kept time of the switch-on that stands after now, as after a clock that went back, is taken as now, and said. The daemon writes the file whole, through a file beside it, readable by its owner alone.

### What the export says

The export says in the log of the daemon what became of what it sent, once for each change:

| It says | When |
|---|---|
| `On` | at the start: the endpoint, whether the names of runs, agents, projects and nodes go in clear to a collector off the node, and whether headers do |
| `Afresh` | the kept state did not read, so the export sends from now, as at its first switch-on |
| `Unread` | the kept state could not be read. The export keeps no state over it, sends from now, and tries the load again at each pass |
| `Ahead` | the kept time of the switch-on stands after now, as after a clock that went back, and the export takes now |
| `Behind` | the collector cannot be reached, or answers 429, 502, 503 or 504, for a signal that it names. The export tries that signal again after a wait that doubles from a second to five minutes, and honours `Retry-After` up to that |
| `Refused` | the collector refuses a signal that it names in a way that trying again soon does not mend: a redirect, 401, 403, 404, 405 or 415. The export keeps what it has of that signal and tries it again at the longest wait |
| `Dropped` | the collector refused a batch for good, with any other status of 4xx or 5xx. The export drops it and says how many spans it held |
| `Partly` | the collector took a batch and refused some of its items. It is said once, until a batch is taken whole |
| `Held` | the door held a batch, which was not sent ([Privacy](#privacy)) |
| `CaughtUp` | the collector takes a signal that it names again after it was behind or refused |
| `Failed` | a pass failed: the log could not be read, or the state could not be kept. The export tries again after a wait |

A collector that answers 413 to a batch gets it again in halves.

## Privacy

Observability does not require content. The default event carries names, numbers and durations. It does not carry prompt text or tool output. A person can inspect cost and timing for a client project without that project's content leaving its node. See [Event](event.md).

The export keeps the same line. Every attribute that it sends comes from a typed field of an event through one table of keys, and it never reads a body, a brief, a prompt, an output or the folder of a workspace. No key that version 0.1.0 of the conventions marks sensitive or opt-in is ever written, of content or of a reference to it, all 18 of them: `gen_ai.input.messages`, `gen_ai.input.messages_ref`, `gen_ai.output.messages`, `gen_ai.output.messages_ref`, `gen_ai.system_instructions`, `gen_ai.system_instructions_ref`, `gen_ai.tool.definitions`, `gen_ai.tool.definitions_ref`, `gen_ai.tool.description`, `gen_ai.tool.call.arguments`, `gen_ai.tool.call.result`, `gen_ai.agent.description`, `gen_ai.prompt.variables`, `gen_ai.retrieval.query.text`, `gen_ai.memory.query.text`, `gen_ai.memory.records`, `gen_ai.skill.description` and `gen_ai.skill.source.uri`. The key of an attribute passes one table of what may be written where each batch is written, so no other key leaves the node either. Names go out as the person gave them: the name of a run and of an agent, the path of a project, the name of a node. Every batch passes a door before it leaves the node. In phase 1 the door lets it pass, since it holds no content by its making. From phase 2 the [sanitizer](sanitizer.md) stands at that door, and a batch that it holds is not sent.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| each harness's telemetry, hooks, status line and usage commands | one collector and one shape across harnesses |
| usage tools that parse local transcripts and price them | the tree, live, with placement and cache state beside the cost |
| telemetry backends and their dashboards | an exporter in their format; the cockpit for what they do not show |

## Open questions

- Where the transcript is the only source of a fact, the adapter depends on an internal format. Which facts are worth that risk? The proposal: none that drive enforcement, only facts for display.
- Sampling. A swarm produces thousands of steps an hour. Should the live view sample, or stream everything and aggregate in the browser?
