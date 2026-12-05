# Example: an engineering programme

A month-long rework of a product's media path, run by agents and tracked in one public ticket: [roomler-ai #3293](https://github.com/gjovanov/roomler-ai/issues/3293). This page maps what that ticket shows onto Hive's concepts.

Nothing here changes how the programme is engineered. The point is to show which parts are held together by hand today and would be held by Hive.

## The work

From the ticket as it stood on 2026-12-04:

| | |
|---|---|
| **Goal** | for a remote-desktop product: one capture contract, one encode loop, every transport a sink, and the old patch-work deleted |
| **Size** | 18 phases in four waves |
| **Rule for every phase** | a kill switch, and a field proof that is shown failing before the change and passing after it |
| **Definition of done** | 27 acceptance criteria. The last one asks for a measured gain per phase: a before and an after on the same machine, load and method |
| **Review** | an independent review of the plan, whose 36 findings were applied. Progress notes report an independent review for each pull request |
| **Decisions** | 19 so far. Most were taken at the plan's recommendation under the person's standing approval, each open to being overturned. A few were answered by the person on the day |
| **Age** | open since 2026-11-02, 35 comments |

## What holds it together today

The ticket is the programme's only shared surface. Agents keep it up by hand:

- a **progress comment** owned by one worker and edited in place. Its header reads `Hub worker W-8 · opus/max · 80%`, followed by a checklist;
- a **step log**: phase, pull request, merge, what it did, state in the field;
- **reads on real machines**, each written up with its rig: a test guest with no GPU, a Linux desktop, a workstation with two GPUs under a system service, a corporate laptop, a laptop at 120 Hz. One early read found 9.1 to 11.5 seconds from a forced decode error to the next painted frame. After the change it was about 200 ms, and the write-up says "partly met", because the target held as the typical case and not as a bound;
- a **wait**: one week of production sessions decides whether the next two waves go ahead;
- **heads-up comments** from four other programmes whose work touches this one;
- **decisions by the person** on particular days, some of them a choice among lettered options.

All of it is done well. All of it depends on each new session being told, in prose, to keep doing it.

## The mapping

| In the programme today | In Hive |
|---|---|
| the product's repository and its tracker | [project](../concepts/project.md), tracker |
| the ticket, labelled `ready-for-agent` | ticket. The label is the [trigger](../concepts/run.md) |
| the specification: phases, criteria, decisions | inputs of a [workflow](../concepts/workflow.md). The criteria become [checklist](../concepts/task-and-checklist.md) items |
| waves and phases | a workflow whose steps are workflows |
| "red first", "kill switch", "independent review" | steps of the phase workflow, so they cannot be forgotten |
| the progress comment a worker edits by hand | the run's tasks and checklist, published to the ticket by Hive, with no model call |
| the step log | a view over merge and release [events](../concepts/event.md), published the same way |
| `opus/max` typed into the progress line | the [placement](../concepts/router.md), recorded with the rule that caused it |
| the test guest, the desktops, the corporate laptop | target [nodes](../concepts/node-and-landscape.md) in a landscape, each reached through a route |
| finding out in the middle of a field proof that a machine is off or a VPN is down | the [planner](../concepts/planner.md)'s preflight: each node and route a phase needs is checked by code before the phase spends anything |
| "the operator allowed it", "on the operator's OK" | [needs-you items](../concepts/needs-you.md), answered once and recorded |
| decisions taken at the recommendation, open to being overturned | gates with a default, under a standing rule |
| a week of production sessions before the next waves | a `wait` step and a scheduled read. No session stays open in between |
| heads-up comments from other programmes | [messages](../concepts/agent.md) between runs, published to the other run's ticket |
| pull requests, merges, releases, signed installers | artifacts |
| a worker replaced when its context fills | [rotation](../concepts/rotation.md). The agent keeps its name, tasks and worktree |
| the measured gain per phase | evidence on a checklist item. Hive puts the measured cost of the phase beside it |

## The shape

The programme is a workflow. Each phase inside it is the phase workflow shown on the [Workflow](../concepts/workflow.md) page.

```mermaid
flowchart LR
    T(["ticket labelled<br/>ready-for-agent"]) --> RUN["run: the programme"]
    RUN --> WA
    subgraph WA["wave A · foreach phase"]
        direction TB
        P1["phase workflow:<br/>red proof · build behind a switch ·<br/>review · merge · green proof"]
        P2["phase workflow"]
        P3["phase workflow"]
    end
    WA --> WT["wait: one week<br/>of production sessions"]
    WT --> RD["agent: read the week,<br/>write the report"]
    RD --> G{"gate: go on to<br/>the next waves?"}
    G -- "yes" --> WB["waves B, C, D<br/>the same phase workflow"]
    G -- "no" --> END(["close with what<br/>wave A gained"])
    WB --> CL["agent: delete the old paths,<br/>record each measured gain"]
```

## The tree

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TD
    R["RUN · the programme<br/>trigger: ticket · shape: workflow"]
    R --> C["COORDINATOR<br/>tier max, pinned by a route<br/>keeps the plan and the decisions"]
    C --> D["DEVELOPER, one per open phase<br/>tier max, pinned<br/>own session · own worktree"]
    C --> V["REVIEWER<br/>tier max, pinned · a fresh session<br/>gets the diff and the brief only"]
    C --> F["TESTER<br/>tier max, pinned<br/>runs on the node that<br/>reaches the test machines"]
    C --> A["ANALYST<br/>tier max, pinned<br/>reads a week of<br/>production sessions"]
    F --> N1["target:<br/>test guest, no GPU"]
    F --> N2["target:<br/>Linux desktop"]
    F --> N3["target:<br/>workstation, two GPUs"]
    F --> N4["target:<br/>corporate laptop<br/>route: VPN"]
    D -. "a decision with<br/>no recommendation" .-> I["INBOX"]
    F -. "may I change this panel's<br/>refresh rate?" .-> I
    R -. "tasks, checklist and step log,<br/>published with no model call" .-> K["the ticket"]
```

Two things in this picture are deliberate.

**Every agent is on the top tier.** The progress line says `opus/max`, and that is the owner's choice for this kind of work. Most of this surface cannot be reached by tests, so the reasoning done before a change ships is the verification. Today such a requirement is a paragraph in an instruction file, which states it and enforces nothing. In Hive it is a [route](../concepts/router.md): it is applied at every spawn, and every placement it causes says so. The router's job is to make the choice explicit. Here the explicit choice is the expensive one.

**The savings are elsewhere.** The step log and the progress comment are rendered from events and cost no tokens. A week of waiting keeps no session open. The coordinator holds the plan and the decisions, and the reading is done by workers who return summaries. A reviewer starts fresh from the diff and the brief, which makes the review cheaper as well as more independent.

## What Hive would add

- **Cost per phase.** Nobody can say today what this programme has cost in model usage, per phase or in total. The numbers are in a month of transcripts. The last acceptance criterion asks for a measured gain per phase. The measured cost belongs next to it.
- **Decisions in one list.** Nineteen decisions were taken over a month. Those with a recommendation would close by a standing rule after a set time and stay open for overturning. Those without one would wait in the inbox, ranked by how many agents they block.
- **Field proofs as evidence.** Each criterion is a checklist item that names who may tick it: a script, a tester's read on a named class of machine, or the person.
- **Continuity.** A month of work means many sessions. The tree stays the same tree: the developer of one phase is one agent across all its generations, with its handoffs searchable in the [knowledge base](../concepts/knowledge-base.md).
- **Other programmes as neighbours.** A heads-up is a typed message from one run to another. It arrives in the other coordinator's mail and is published to the other ticket.

## Sketch

```yaml
# .hive/workflows/programme.yaml   (syntax not final)
name: programme
trigger: { ticket: { label: ready-for-agent } }
inputs: [spec, waves]
steps:
  - id: wave-a
    foreach: { over: "{{waves.a}}", concurrency: 2 }
    workflow: { use: phase }
  - id: week
    wait: { for: 7d }
  - id: week-read
    agent: { role: analyst, brief: "Read the week's sessions against the spec's expectations." }
  - id: go-on
    gate:
      ask: "Go on to the next waves?"
      show: [week-read.report]
      default: { take: recommended, after: 48h, stays_open: true }
```

## Open questions

- A route can pin a tier by path. This programme also needs "by project": every agent of the run is pinned, whatever file it touches. A pin set on a project now holds for everything below it in the [project tree](../concepts/project.md#the-project-tree). Should a run be able to carry a pin of its own as well?
- Publishing to a ticket with no model call works for tables and checklists. The prose of a field read is written by an agent. Where is the line?
