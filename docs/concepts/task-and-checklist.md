# Task and checklist

> A **task** is a unit of work inside a run with an owner and a status. A **checklist** is the ordered, individually checkable items that define when a task is done.

Cluster: how work is shaped · Related: [Run](run.md), [Agent](agent.md), [Workflow](workflow.md), [Project](project.md)

## What it is

A run's goal is usually too big to hand to one agent. The coordinator splits it into tasks. Each task has one owner at a time, a status, and a checklist that says what "done" means for it.

| Field | Meaning |
|---|---|
| title, description | what to do |
| owner | the [agent](agent.md) working on it, or nobody yet |
| status | `todo`, `doing`, `blocked`, `in review`, `done`, `dropped` |
| checklist | the definition of done, item by item |
| links | a ticket, artifacts (commits, pull requests, files), the brief it came from |

A checklist item is small and checkable. Each item records **who may check it** and **the evidence**:

| Checked by | Example | Evidence |
|---|---|---|
| the agent | "updated the changelog" | the commit |
| a script | "`cargo test` passes" | exit code and output |
| a verifier agent | "the review found nothing severe" | the review |
| the person | "sounds right when I listen to it" | their answer in the [inbox](needs-you.md) |

An agent ticking its own box is the weakest evidence. Items that matter name a script, a verifier or the person.

The person's answer on a review item is the decision, and the tick is its effect, for the same task, item and person. An answer that is overturned later leaves the tick, and Hive shows the difference until the person takes the tick back. That is an event of its own, `task.item_unchecked`, which names the tick, and only a person causes it.

## Who may do what

A new task is `todo`, whoever makes it and whether or not it has an owner already.

| Who | May |
|---|---|
| the person | make, give, change, close and drop any task that Hive keeps, and tick the person's own lines |
| the head of a run, which is an agent that no other started | the same in its run, but for the lines of the person: it ticks none, takes none away, and drops no task that has one open. A line that the person wrote for somebody else to tick is the person's in the same way |
| any other agent | make a task for itself, move the status of its own task until it is closed, and add lines to it |
| the owner of a task | tick the lines of the agent |

Nobody closes a task that has an open line, the person included.

- **A script** ticks its line when it ends with the exit code 0, with how long it took and what it printed. Where it fails, that is recorded with its output, the line stays open, and it runs again once the task went back to work and into review.
- **A verifier** ticks a line that names its role, and only where Hive gave it that role and it never owned the task. It may be a worker of the owner.
- **A line of the person** is asked for last, once no other line is open and the task is in review.
- A line is never rewritten. A changed line is a new one with a tick of its own, and the old one goes, with its tick.
- **A title** is given by whoever gives the work: the person and the head of the run. Over a title that the person gave, only the person gives another one.
- **A tick is taken back** by the person alone, whoever gave it. The line is open again and is ticked as before, and only by who judged the work after the tick was taken back: a verifier that read it earlier, or a script that started earlier, ticks nothing. A closed task is taken up again first.
- **A tick stands while the task is worked on for the first time**, also where it goes from review back to work. A task that was done and is taken up again, which a worker cannot do, needs each tick anew, whoever gave it: the earlier ticks judged the work as it stood then. They stay to be read, with their times. A tick names what it judged, so a review or a script that began before the task was taken back ticks nothing after it.
- The changes and ticks of a task stand in the order in which Hive took them, also where a clock was set back.
- An agent that ended changes nothing more, and a checklist has 50 lines at the most.
- A task that mirrors a harness's own list is read only: the harness moves it.

## How it fits

```mermaid
flowchart LR
    G["Run goal"] --> T1["Task: export endpoint<br/>owner: developer 1 · doing"]
    G --> T2["Task: CSV writer<br/>owner: developer 2 · in review"]
    G --> T3["Task: docs<br/>nobody · todo"]
    T2 --> C1["unit tests pass<br/>script · checked"]
    T2 --> C2["no severe review findings<br/>verifier · checked"]
    T2 --> C3["sample file opens in a spreadsheet<br/>person · open"]
    C3 -.-> I["Inbox"]
    T2 -.-> K["Ticket #214"]
```

- Progress on a card in the [execution graph](run.md) is checked items over all items, for that agent's tasks.
- Tasks survive [rotation](rotation.md). The next generation is told which tasks it owns and where each one stands. It does not have to rediscover that from a handoff.
- A task can mirror a **ticket**. Status and checklist progress are then published to the tracker, as one comment that is edited in place.
- In a [workflow](workflow.md), a step's success condition can be "this task's checklist is complete".

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the harness's own task list, which agents already keep while they work | a mirror of it through events and hooks, so the cockpit shows it without asking the agent: each task with the harness's id of it, its status and the agent that last moved it, and its title once the store may keep a body. A harness's list gives a mirrored task no checklist of Hive's, since the agent keeps its own list |
| task lists that live and die with a session | tasks that belong to the run and survive rotation |
| a plan written into a handoff by hand | ownership and status as data |
| acceptance criteria in a ticket | the same criteria as checkable items, each with evidence |

Agents read and update tasks through the [toolbelt](tool.md), on any harness.

## Sketch

<!-- sketch: not a definition -->

```yaml
# what an agent sees through the toolbelt   (shape not final)
task:
  id: t-12
  title: CSV writer
  status: in review
  owner: export-214/developer-2
  checklist:
    - { text: "unit tests pass",                     by: script,   check: "cargo test -p export", done: true }
    - { text: "no severe review findings",           by: verifier, role: reviewer,                done: true }
    - { text: "sample file opens in a spreadsheet",  by: person,                                  done: false }
```

## Decided

- A tracker is told and never asked: Hive publishes a task to its ticket, and nothing that the tracker says changes a task. A sync in both directions would mean conflicts.
- A coordinator cannot mark a task done while a line of the person is open. The task stays `in review`.
