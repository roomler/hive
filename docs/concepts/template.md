# Template

> A reusable definition of a unit that Hive places in a run's graph or on an interceptor point. It states what the unit takes in, what it gives back and what carries it out: code, a script or an agent.

Cluster: how work is shaped · Related: [Planner](planner.md), [Sanitizer](sanitizer.md), [Analyser](analyser.md), [Optimizer](optimizer.md), [Workflow](workflow.md), [Interceptor](interceptor.md), [Agent](agent.md)

*Not on the original concept list. It was asked for in the second review of this design, on the cockpit mock, as "agent templates": planner, analyser, optimizer and more to come, each an agent, a script or a code module, used as a box of the graph or as an interceptor. A [role](agent.md) stays the description of a kind of agent. A template is the wider thing, because not every template is an agent.*

## What it is

Some things happen around every run and are not the work itself. A request is turned into a plan. What enters a prompt is checked for secrets. A finished run is examined. The files every session carries are measured. The design had these as separate parts, each described in its own words. They share one shape, and a project will want more of the same kind: a check that the test machines are switched on before the first agent of the work starts, or a second opinion before an agent may call its work done.

A template is that shape, written down once.

| Part | Says |
|---|---|
| **contract** | what it takes in and what it gives back, by name. A use at a point records what it gave back, each output by its name as a body. As a workflow step, the step records its outputs |
| **position** | where it is used: at a point of a run, as a workflow step, or on an interceptor point |
| **ladder** | what carries it out: code, a script, an agent, tried in that order |
| **limits** | a budget, a time limit, and what happens when it cannot run. A use ends answered, failed, timed out, out of budget or stopped, and a use that fails can raise a [needs-you item](needs-you.md) that names it. A stopped use is no failure, and the rule for a failure does not apply to it |

## Three ways to carry it out

| | Code | Script | Agent |
|---|---|---|---|
| What it is | a function built into Hive | a command the person or the project supplies | an [agent](agent.md) of a role, in a harness |
| Runs | inside the daemon or the node agent | as a process on a node, under a time limit | as a session the [router](router.md) places |
| Answers in | milliseconds | seconds | minutes |
| Costs | nothing | time | tokens, shown on the run |
| Same input, same answer | yes | yes, if it is written that way | no |
| Tested by | replaying recorded events | running it | comparing runs |
| Good for | a hot path, and anything that must not vary | a project's own checks, glue to a command-line tool | judgement: an interview, a draft, a diagnosis |

Hive's own code is also a command: `hive preflight`, `hive detect <run>`, `hive sanitize <file>`. A script, a workflow step or a person can call it the same way. `hive detect` reads the events of the log, which are the person's to read, so it does not answer a script that [a session of an agent](needs-you.md#whose-an-answer-is) runs.

## The ladder: code before models

Hive does as much as it can with code and scripts, and calls a model for what is left. That is [principle 13](../architecture.md#2-principles) of the architecture, and the ladder is where it is applied.

A template lists what carries it out, cheapest first. Each rung either settles the matter or hands what it found to the next one. An agent rung may name the role, the tier and the harness of its agent, as the second opinion in the [sketch](#sketch) names a harness of another family, and the [router](router.md) places the agent by them.

```mermaid
flowchart LR
    I["input"] --> C{"CODE<br/>can a rule settle it?"}
    C -- "yes" --> O["output"]
    C -- "no" --> S{"SCRIPT<br/>can a check settle it?"}
    S -- "yes" --> O
    S -- "no" --> A["AGENT<br/>judgement, on a budget"]
    A --> O
    O --> E[("events: which rung answered,<br/>how long it took, what it cost")]
```

How the templates that ship with Hive use it:

| Template | Code does | A script can add | An agent is called for |
|---|---|---|---|
| [planner](planner.md) | matches the request to a definition, checks its inputs, runs the preflight, estimates from earlier runs | a project's own preflight | the interview and the draft, when the brief has gaps or no definition fits |
| [sanitizer](sanitizer.md) | matches known values and patterns; replaces, masks, holds | nothing. A project adds patterns as data | nothing, ever |
| [analyser](analyser.md) | the detectors | a project's own detector | the diagnosis of a failure, or of a finding over its threshold |
| [optimizer](optimizer.md) | measures each layer; finds stale references, duplicates and unused entries | | contradictions, and sorting a line into rule, procedure or history |
| verifier | runs a [checklist](task-and-checklist.md)'s scripts and collects the evidence | the checks themselves | a review by another model family, where the checklist names one |

Which rung answered, or at which rung a use ended without an answer, is recorded on every use. That gives one number per template: the share of its uses that needed a model. The [analyser](analyser.md) also watches the other direction. An agent step that ran the same commands in the same order in each of its last runs is a script nobody has written yet, and the analyser proposes writing it.

## Where a template is used

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    T(["trigger"]) --> P["PLANNER<br/>before the first agent of the work starts"]
    P --> W
    subgraph W["THE WORK · agents in their harnesses"]
        direction TB
        I1["a prompt goes in:<br/>SANITIZER"]
        I2["a tool is called,<br/>a result comes back:<br/>SANITIZER"]
        I3["an agent says it is done:<br/>VERIFIER"]
        I1 ~~~ I2 ~~~ I3
    end
    W --> A["ANALYSER<br/>when the run ends or fails"]
    A -. "what it found<br/>feeds the next plan" .-> P
    S(["a schedule"]) --> O["OPTIMIZER<br/>on what every session carries"]
```

| Position | Examples | Can wait | Carried out by |
|---|---|---|---|
| **a point of a run**: before the first agent of the work starts, when it ends or fails, on a schedule | planner, analyser, optimizer | minutes. No agent of the work is running yet, or nothing runs any more | code, a script, an agent |
| **a workflow step**, used by name | a review, a field check | as long as the step is given | code, a script, an agent |
| **an interceptor point on a hot path**: a prompt going in, a tool call, a tool result | sanitizer, the cache guard | milliseconds | code only |
| **an interceptor point that can wait**: a worker about to start, an agent that says it is done, a rotation | verifier, a check of a brief | seconds to minutes | code, a script. An agent only where the point says it may wait for one |

An agent is never put on a hot path. Every request of every session would wait for it and pay for it. For the sanitizer there is a second reason: a model that checks a text for secrets has read them.

Several templates at one point run in the order the definition lists them. This is the rule the [interceptor](interceptor.md) already follows: one ordered list.

In the [execution graph](run.md#the-execution-graph), a template used at a point of a run or as a workflow step gets a card of its own, with its duration, its cost and the rung that answered. A template on an interceptor point has no card. It shows on the cards of the agents it acted on, as a count.

An agent that Hive starts for a template sits in the run that the template acts on, and its start names the template. The use names that agent, which joins the use to its cost: the cost of the agent's model requests. Such an agent has a session of its own. When that session goes on after it ended, it takes back the end of its agent and never the end of the run. A use that acts on no single run, such as a diagnosis over many runs or a pass of the [optimizer](optimizer.md), sits in a run of its own that names no shape.

## In the project tree

Templates are definitions. They live in files, as roles and workflows do. Hive ships a set, the personal library and each project can add to it, and the nearest definition wins.

The two kinds of setting from the [project tree](project.md#the-project-tree) apply here as well:

- A template used as a **default** can be replaced further down. A project swaps the planner's role for one of its own, or adds a preflight script.
- A template used as a **limit** can only be tightened. A project adds patterns to the sanitizer. It cannot remove one, and it cannot switch the sanitizer off.

Of one name the nearest definition is in force. A template with `setting: limit` is replaced by none that is nearer. A template of a file, of the home or of a project, acts only once the person confirmed it, and until then what it would replace stays in force. Neither that yes nor any use of a template is built yet.

Every use of a template records the version of the template. The versions of the prompts come with what a session was given, which [no kind holds yet](event.md#what-no-kind-holds-yet), and whether an event that names another definition also names its version is [open](event.md#open-questions).

## What is not a template

The router, the workflow engine, the event log and the ranking of the inbox are parts of the daemon. Their answers must not depend on a project's file, so nothing replaces them. They follow the same rule all the same: the [router](router.md) is a rules engine and calls no model.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| sub-agent definition files in each harness, some of them ready-made for planning or exploring | the same idea one level up: a unit that can also be a script or code, with a contract |
| hook scripts and plugins, each with its own configuration | one definition format, one list, and a record of every use |
| reusable steps in build systems and workflow engines, each a container, a script or a composite | an order of preference among code, script and agent, and the measurement behind it |
| skills that describe a procedure for a model | nothing. A template's agent loads the skills its role names |

## Sketch

```yaml
# .hive/templates/rig-check.yaml
# A script, before the first agent of the work starts: are the test machines on and reachable?
name: rig-check
at: run.before_start
takes: [plan]
gives: [verdict]
ladder:
  - script: "just rig-status --json"
limits: { timeout: 30s, on_fail: needs-you }   # a failure item that names this use
```

```yaml
# .hive/templates/second-opinion.yaml
# A script, then an agent, when a developer says a change to the media path is done.
name: second-opinion
at: agent.says_done
when: { role: developer, paths: ["crates/media/**"] }
takes: [diff, brief]
gives: [findings]
ladder:
  - script: "cargo test -p media"      # a change that does not pass is not reviewed
  - agent: { role: reviewer, harness: other-family, tier: deep }
limits: { budget_usd: 3, timeout: 20m }
```

```yaml
# ~/.hive/templates/planner.yaml   (Hive ships a planner; a file of this name replaces it)
name: planner
at: run.before_start
takes: [request, trigger, project]
gives: [plan]
ladder:
  - code: plan.match
  - code: plan.preflight
  - agent: { role: planner, tier: deep, tools: [read, kb_search, ask_person], skills: [interview] }
limits: { budget_usd: 2, questions: 7 }
```

The keys that the sketches do not show:

| Key | Says |
|---|---|
| `at` | one point or a list of points. A template without it stands on no point and is used by its name |
| `setting` | `default`, or `limit` for a template that no nearer file replaces |
| `shell` beside `script` | the shell that is given the text as it stands: `sh`, `bash`, `pwsh` or `cmd`. Without it, a sign that a shell would read is refused. The end of a text is that of its last command, so join commands with `&&`, or begin a text for `sh` or `bash` with `set -e`. A text for `cmd` has one line. It names a program of its own folder as `.\name`, and so does each file that it calls |
| `limits.on_fail` | `needs-you`, `refuse` or `go-on`. Where it is left out, a use refuses, and goes on at a point that tells of what has happened: `worker.after_stop`, `session.waits` and `run.after_end`. `refuse` stands on none of the three |
| `limits.timeout` | one limit for all rungs of a use together. Where it is left out, a limit follows from the point of the use and the rungs. At a point of seconds no use takes more than 60 seconds |

A ladder is written cheapest first: code, then scripts, then one agent at the most. A template with an agent has a budget. A file that puts an agent, or a script, on a point that does not wait for one is refused as it is loaded, and the message names the point and its line. A rule that puts such a template on such a point, or that says `runs = "script"` of a template with an agent, stays in the list. `hive check` says an error at it, and it starts no use. No list of a file has more than 64 entries.

A rule that runs a template gives a limit of its own, and the lesser of the two holds. A use that began and gave no answer ends by `on_fail` of the template, also where the limit of the rule ended it. `unreachable` of the rule decides only where no use began: the daemon was not reached, or no template of the name loads or is confirmed.

## Open questions

- A script on a hot path. Some checks are easiest to write as a script, and starting a process for every tool call is too slow. The first version runs code alone there.
- Is the ladder always a strict order? A template could want a script and an agent side by side. The first version keeps a strict order.
- May a template start another template? Today it does not. A workflow composes. A template does one thing.
- How is Hive's own code extended without rebuilding it? Through scripts. There is no plugin interface, and none is planned.
- How many templates may stand on one point before a start takes too long? Each use is timed, so the cockpit can show what a start costs before anything runs.
