# Planner

> The part of Hive that prepares a **plan** before a run starts: its brief, its shape, its steps, what it will need and an estimate. It asks the person only what it cannot find out.

Cluster: how work is shaped · Related: [Run](run.md), [Workflow](workflow.md), [Swarm](swarm.md), [Agent](agent.md), [Needs you](needs-you.md), [Router](router.md), [Analyser](analyser.md), [Template](template.md)

*Not on the original concept list. It was asked for in the second review of this design: a planner before each start that plans and designs the workflow and its steps, and that can question the person in a structured way and write the brief from the answers.*

## What it is

The cheapest moment to find out that something is missing is before the first session starts. Today that moment is skipped. A prompt goes into a harness, a coordinator starts, and forty minutes later a worker asks which database it should use, or finds that the VPN is down. On the measured day in [the content production example](../examples/content-production.md) the whole tree stood idle for two hours in total, waiting for the person. Part of such waiting can be moved to the start, where nothing is running and no cache goes cold.

The planner stands between the [trigger](run.md) and the first [placement](router.md). It produces the plan:

| Part | Holds |
|---|---|
| **brief** | goal, scope, constraints, definition of done, references. Each line says where it came from: the request, a file, the knowledge base, an answer or an assumption |
| **shape** | one agent, a [swarm](swarm.md) or a [workflow](workflow.md), with the definition and its version |
| **steps** | for a workflow, its steps with the role, the tools, the connectors and the check of each. For a swarm, the roles, the bounds and the first tasks |
| **needs** | the connectors, handles, nodes and routes the run will use, each one checked |
| **estimate** | cost and time, from earlier runs of the same definition. "No history" where there is none |
| **open points** | what was assumed instead of asked |

The planner is the [analyser](analyser.md)'s counterpart. The analyser reads a run after it ends and proposes changes to its definition. The planner reads a request before the run starts and settles what the run starts from. Both are [templates](template.md), and both do with code whatever code can do.

## Four passes

| Pass | How | Costs | Runs |
|---|---|---|---|
| **Match** | code. The request names a definition, or its trigger is bound to one: a schedule, a ticket label, a loop, a step of another run | nothing | on every start |
| **Preflight** | code, and a project's own scripts. Are the inputs complete? Do the roles, connectors, routes and handles resolve? Is there a node with room and an account with headroom? Does the estimate fit the budget? | nothing | on every start |
| **Interview** | an agent that Hive starts for the purpose, in the role `planner`. It asks what only the person can answer | a small budget of its own | when the brief has gaps |
| **Draft** | the same agent. It proposes the shape and the steps | the same budget | when no definition fits the request |

A scheduled run of a known workflow with complete inputs passes the first two and starts. No model was called and nobody was asked. That is the common case, and it is why the planner can stand in front of every start.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    T(["trigger"]) --> M{"MATCH<br/>does a definition fit?"}
    M -- "yes" --> F{"PREFLIGHT<br/>inputs · reach · room · budget"}
    M -- "no" --> D["DRAFT<br/>an agent proposes<br/>the shape and the steps"]
    D --> F
    F -- "something is missing that<br/>only the person knows" --> Q["INTERVIEW<br/>one question at a time"]
    Q --> F
    F -- "the environment<br/>is not ready" --> N["needs-you item:<br/>nothing started, nothing spent"]
    F -- "all green" --> A{"was anything asked,<br/>assumed or drafted?"}
    A -- "no" --> S(["the run starts"])
    A -- "yes" --> G{"the person, or<br/>a standing rule"}
    G -- "approves, or edits first" --> S
    G -- "rejects" --> X(["no run"])
```

## The interview

The review called it a grilling session. What keeps it structured:

- **Code decides what is open.** A brief has five headings, and a workflow declares its inputs. Which of them are still empty is a lookup. The agent words the question. It does not decide whether there is one.
- **Look before asking.** The planner reads the request, the ticket, the repository, the [knowledge base](knowledge-base.md) and the plan of the last run of the same kind. An answer given last week is a decision on record and is not asked for again.
- **One question at a time, with options and a recommendation.** Each can be answered with one click, from the cockpit or from a phone. "As recommended" is always among the options.
- **Bounded.** A cap on the number of questions, and a budget. What is still open at the cap becomes a stated assumption in the plan.
- **The person can end it.** "Go on with what you have" turns every open point into an assumption.
- **Answers are kept.** Each answer is an [event](event.md) and a decision in the knowledge base, owned by the project. The brief cites it.
- **Answers pass the [sanitizer](sanitizer.md)**, like every other prompt. A password typed into an answer is held before a model reads it.

The whole interview is one [needs-you item](needs-you.md) of the kind `plan`, not one item per question. Nothing is running yet, so its cost of delay is low unless the run has a deadline.

Some questions need no model at all. A workflow input that the request left out, and that the last run of the same kind had a value for, becomes "the same as last time?" by code.

## Approval

| What happened | Who approves |
|---|---|
| nothing asked, nothing drafted, preflight green | nobody. The plan is recorded and the run starts |
| the estimate is over the budget, or over a threshold the person set | the person |
| something was asked or assumed | the person, or a standing rule for this kind of run |
| a shape or steps were drafted | the person, always |

A drafted workflow belongs to its run. The person can save it as a definition file when approving it. A draft that keeps coming back is proposed as a file by the [analyser](analyser.md).

## Planner and coordinator

Both plan, on different levels.

| | Planner | Coordinator |
|---|---|---|
| When | before the run starts | inside the run |
| Decides | what kind of run this is, and what it starts from | how the work is split into tasks, and who gets which |
| Is | a template: mostly code, an agent when one is needed | an agent, for the length of the run |
| Ends | when the plan is approved | when the goal is met |

The coordinator receives a finished brief and does not have to open with twenty questions. A workflow may have no coordinator at all: the plan names the steps and the definition decides their order.

## Learning from earlier runs

The planner reads what the [analyser](analyser.md) recorded:

- the estimate is the measured cost and time of earlier runs of the same definition;
- a question that came up in the middle of an earlier run is asked at the start of the next one;
- a step that failed for a missing input turns that input into a required one, as a proposal to the definition;
- a question answered the same way three times is proposed as a default.

The analyser checks the planner in turn: the estimate against the outcome, the questions that still came up during the run, the assumptions that turned out wrong.

## What the planner does not do

- **It does not plan an adopted run.** A session the person started by hand is already running when Hive first sees it. Its plan is what the harness reports: a plan-mode result, a task list. See [Run](run.md#adopted-runs).
- **It does not do the work.** The planner's agent may read and search. It may not write, execute or delegate.
- **It does not choose the model.** It names the kind and the size of each step, and the [router](router.md) places it.
- **It does not invent roles or connectors.** A missing one is a gap in the plan, and the person sees it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| a harness's plan mode, which plans inside one session | a plan before any session exists, kept with the run |
| skills that interview the person about a plan before work starts | the place where such a skill runs, its questions in the inbox, and the brief as its recorded result |
| ticket forms that ask for inputs | the same inputs checked by code against the workflow that will use them |
| a coordinator that asks as it goes | the questions moved to the start, where waiting costs nothing |
| preflight checks written into the first lines of a prompt | the same checks as code, run before any token is spent |

## Sketch

`hive plan` shows the plan and starts nothing. `hive run` plans and then starts.

```text
$ hive plan "episode 8, publish on Friday at 18:00" --project media
plan p-8 · project media · workflow episode v14 · matched by name
  brief      goal, scope and definition of done: from the request and from ep-7
  inputs     episode = 8 · publish_at = Fri 11 Dec 18:00
  needs      gpu-rental      reachable from laptop · handle in scope
             video-platform  browser profile signed in on laptop
  estimate   $150 to $230 · 10 to 13 h · from 6 earlier runs
  open       1 question: promotion clips for the same three platforms as last time?
             recommended: yes
  preflight  green
No model was called. Answer to start:  hive answer p-8 yes
```

## Open questions

- How many questions make an interview a burden? The proposal: seven, then assumptions.
- Should a prompt typed into a harness be offered a plan? A hook could say "this looks like the workflow `episode`: start it through Hive?". The proposal: not in the first version.
- Who plans a run that another run starts? The parent's step supplies the inputs, and only the two code passes run.
- A plan and reality drift apart: the plan named three steps and the swarm took seven. Is the plan updated, or kept as what was agreed? The proposal: kept, and the difference is a finding.
- Which tier does the planner's agent get? A weak draft costs a whole run. The proposal: `deep` by default, and a pin applies to it as to any agent.
