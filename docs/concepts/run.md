# Run

> One execution toward one goal, from its trigger to its outcome. It owns its agents and is the unit the cockpit draws.

Cluster: how work is shaped · Related: [Agent](agent.md), [Swarm](swarm.md), [Workflow](workflow.md), [Planner](planner.md), [Template](template.md), [Task and checklist](task-and-checklist.md), [Cockpit](cockpit.md)

*Not on the original concept list. It is here because "every prompt that is started should create a visual representation" needs a thing to draw.*

## What it is

A run begins when something asks for work and ends when the **goal** is met, given up, failed or stopped, when the run is closed because nothing happened on it for a set time and nobody said what became of its goal, or when it is not started: its plan was rejected or its item expired, so no agent of the work starts, and the run ends as `not_started`. A run that a launch of a session opened ends so as well where the session never began, or where its harness ended before the session started, as one that refuses an option, a setting or a login does, or where the daemon ended before the session had its brief. A run that another session joined goes on. A person or a rule stops a run, and a person or a rule rejects its plan, with one command that writes `plan.rejected` and the run's end. Everything that happens because of that request belongs to the run: the plan, the coordinator, every worker at every depth, every rotation, every tool call, every task and every artifact.

A run has:

- a **goal**, with a definition of done;
- a **trigger**: a person's prompt, a [schedule](scheduler.md), a [loop](loop.md), a ticket event or another run;
- an **owner**: a person, to whom the [needs-you items](needs-you.md) of the run go first. A schedule or a rule may start a run that a person owns, so the owner is not always who started it. With one person it is that person;
- a **plan**: what the [planner](planner.md) settled before the first agent of the work starts;
- a **shape**: one agent alone, a [swarm](swarm.md), or a [workflow](workflow.md). It is the shape of its latest checked plan, else of its latest match, else what its start named, which is never corrected. A start where the trigger named no shape names none;
- one [project](project.md), and optionally one ticket;
- a root [agent](agent.md) and the tree below it, or in a workflow a tree for each step that started an agent, and for each [template](template.md) that acts on the run with an agent, that agent and the tree below it. A template's use that acts on no single run, such as a diagnosis over many runs or a pass of the optimizer, sits in a run of its own that names no shape;
- [tasks](task-and-checklist.md), **artifacts**, a status and totals.

A run outlives its sessions. A coordinator that rotated four times in two days is still one run.

## From the trigger to the first agent of the work

A run that Hive launches opens at its trigger, and the agents of the work start from a [plan](planner.md). The planner matches the request to a definition, checks what the run will need, and asks the person only where the brief has gaps. For a known workflow with complete inputs that takes under a second and calls no model. The plan stays with the run: what was asked, what was assumed, and what the run was estimated to cost. When the run ends, the [analyser](analyser.md) compares that estimate with the outcome.

## Adopted runs

Most work today starts with a person typing into a harness in a terminal. Hive does not ask them to stop. The first event from a session that Hive has not seen before opens a run for it: trigger "person", shape "one agent". The run belongs to the project that declares the folder of its session, or the nearest folder above it, on that node. Where no project declares one, Hive keeps a project of its own for that folder. A run is filed once, by the event that opens it: where that event names no folder, as telemetry names none, the run is filed under the project that Hive keeps for unfiled work, and a later event that names a folder that a project declares, such as the start of the session by a hook, does not file it again. A session that Hive meets first in an event that is not its start, such as telemetry or a hook other than the start, is a session of the run all the same, and its requests count in it: it shows in a workspace of no folder, as started when Hive met it, until a start of it says its folder and its start. The daemon hands the ingest the harness of the adapter or the receiver that read each event, and Hive meets the session under it. When that session starts workers, the tree grows. When it is rotated with a handoff, the run continues. Nothing about the person's habits changes. They gain the picture.

An adopted run has no planner pass and no event of the plan family, because it is already running when Hive first sees it. What the harness reports as its plan, such as a plan-mode result or a task list, is recorded so: a task list that the harness keeps as tasks of the run, which the adapter of the harness mirrors from its hooks ([Task](task-and-checklist.md)), and a plan-mode result as an event of a kind that the block of the importer adds.

A person rarely says "done", so an adopted run closes when every session of it has been ended for a set time: one hour, `CLOSE_AFTER_MS` of the projection of the tree. The hour runs from the last end over every session of every agent of the run that no template started, workers with a session of their own among them, once each of those sessions has an end that stands. The hour is counted in the times of the events, which the projections keep, and not by when Hive looks: the daemon writes the close, `run.ended` with the outcome `closed`, at the time that the rule names, on the first tick of its clock after it. The root agent then ends `closed` at the last end of its own sessions ([Agent](agent.md)), and every view shows the run as closed. From the last end that stands of the run's sessions the view of the run says when it went quiet and when it closes, `quiet_since` and `closes_at` of `RunView`, and both stay after the close. A session of the run that goes on after that end, before the close or after it, takes back its own end, the end of its agent and the close, so the run is open again, and it closes an hour after the next last end that stands. A reading of the status of a session says how it stood and nothing that it did, so it takes back no end ([Session](session.md#states)). An adopted run that a person or a rule stops, or that ends otherwise than by the close, has its outcome in that end while the end stands: no close of the hour comes to it, so its view says neither time, and its duration reads to that end. A session of it that goes on after that end takes the end back, as it does the close. A run that a launch opened by itself closes by the same hour, with its root agent: the run of the one agent of a session that a person launched into no run, which has no plan, so nobody says what became of a goal of it. A stop of such a run, and its end as `not_started`, stand although a session of it goes on, and only its close is taken back. Where a person launches a second agent into such a run, the hour runs from the last end of both, and only the first agent ends with the run. Once the run has closed, a launch into it is refused, until a session of it goes on and takes the close back. Where the launch that opened the run never began a session, and another launch had joined the run by then, no hour closes the run: it stays open until somebody stops it. Any other run that Hive launched does not close so: one with a plan, a swarm or a workflow ends with its goal, or when a person or a rule stops it.

An adopted run can be **empty**: a session was started and ended, and nothing was asked in it. A program that starts a harness only to read something from it, such as how much of a limit is used, leaves one each time. Hive records such a run as any other, and nothing of it is dropped. A run is empty where Hive opened it around a session started by hand, it holds one agent, every session of it ended, and none of them had a turn, a request, a tool call or a compaction, and the run has no task. A run that Hive launched, that a person or a rule stopped, or that has a session which has not ended is never empty, and a session that goes on after its end makes its run one that is not. The lists of runs, agents and sessions take `empty`: with `false` they leave out what belongs to an empty run and say in `left_out` how many a page passed over, with `true` they give only that, and without it they are whole. A run, an agent or a session that is asked for by its id is always given. `hive runs` and `hive sessions` leave them out, say how many they left out, and show them too with `--empty`; `hive sessions --run` shows every session of the run that it names, and `hive tree` with no name draws the newest run that is not empty.

## The execution graph

The graph is the run drawn as a tree of cards. Most cards are agents. The rest are the other things that took time or money in the run: its plan, a script, a gate, the analysis at its end.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TD
    R["RUN · add export feature<br/>project shop-backend · ticket #214<br/>3 h 12 m · $18.40 · needs you: 1"]
    R --> P["PLAN<br/>planner · code only, no model called<br/>matched swarm feature-delivery · preflight green<br/>under 1 s · $0.00"]
    R --> C["COORDINATOR<br/>claude-code · deep · account A · laptop<br/>g2 · cache warm 38 m · context 41 %<br/>3 h 12 m · 212 requests · $6.10 · tasks 4/6"]
    P -. "brief" .-> C
    C --> W1["DEVELOPER 1<br/>own session · worktree w1<br/>claude-code · standard · account A<br/>g1 · done · 47 m · $3.20<br/>skills: tdd · write 61, execute 40"]
    C --> W2["DEVELOPER 2<br/>own session · worktree w2<br/>claude-code · standard · account B<br/>g3 · running · 2 h 31 m · $4.75<br/>rotated twice: context, account limit<br/>sanitizer: 1 value replaced by its handle"]
    C --> W3["RESEARCHER<br/>in-session<br/>claude-code · fast<br/>done · 6 m · $0.35"]
    C --> W4["REVIEWER<br/>own session<br/>codex · deep · account C<br/>1 h 04 m · WAITING FOR YOU 12 m · $4.00<br/>cache cold in 9 m"]
    W4 -. "question" .-> I["INBOX"]
```

What an agent's card shows:

| Line | Content |
|---|---|
| identity | role, name, hosting (in-session or own session), workspace |
| placement | harness, tier (model and effort), account, node, and why |
| session | generation, cache state and time left, context share, compactions |
| work | status, tasks and checklist progress |
| uses | skills loaded, tools by class with their counts, MCP servers, connectors, scripts, and the [templates](template.md) that acted on it |
| totals | duration, split into model, tools and waiting. Requests, tokens by class, cost |

Edges are "started by", "sent a message to" and, in a workflow, "depends on". A rotation shows as the generation on the card, and the card opens into the timeline of its sessions. Cost and status roll up from each card to its parent and to the run. A card that started others says what it and every agent under it add up to: "9 agents in all $8.22 running" counts the card itself with the eight under it, in the number, in the cost and in the status, which is that of the most urgent of the nine. Where some of them wait for the person it says how many, "1 needs you" or "2 need you", and the card's own status says whether it is one of them. Where requests of unknown price are among them, the cost on that line is the least that it can be, "$54.49+", and its title says how many there are. A folded card says the same line, and the agents it hides are all of them but itself.

The same graph has three renderings: an interactive graph in the browser, a tree in the terminal, and Mermaid text that a run can publish to its ticket.

### Cards that are not agents

| Card | Stands for | Shows |
|---|---|---|
| **plan** | the [planner](planner.md)'s pass before the first agent of the work starts | which rungs ran, what was asked and assumed, the estimate, who approved, duration, cost |
| **script** | a workflow step that runs a command | the command, the node, the exit status, which is the exit code or the signal that killed the process, the duration, the last lines of output. The duration is the time between the step's start and its end, and the last lines are the tail of the body of its output |
| **gate** | a workflow step that waits for a decision or a check | what was asked, who decided, how long it waited |
| **wait** | a workflow step that waits for an event or a time | what it waited for, and how long |
| **analysis** | the [analyser](analyser.md)'s pass when the run ends or fails | its findings and proposals, which rungs ran, duration, cost |

These cards have no placement and no session unless an agent was called for them. A plan made by code alone says so, and costs nothing. Findings are also attached to the cards they concern: a finding names the agent it concerns, and a finding over several runs names them all.

A template that stands on an [interceptor](interceptor.md) point has no card. The [sanitizer](sanitizer.md) shows as a count on the cards of the agents it acted on.

### Inside a card

A card opens into two things: the timeline of its sessions, and what the agent was **given** and what it **used**. Each entry can be previewed, without leaving the graph.

| Kind | The card lists | The preview shows |
|---|---|---|
| **tools** | each tool, grouped by [class](tool.md), with its calls, its failures and the time they took | the definition as the model saw it, its size in the [opening block](prompt.md), and the last calls with their durations |
| **MCP servers** | each server attached to the session, with how many of its tools were called | where it runs, its tools, and what its definitions cost in every request |
| **connectors** | each [connector](mcp-and-connector.md) the agent reached a system through | the system, the node the tool ran on, the route, the handle by name, the calls |
| **skills** | the skills offered, and those that were loaded | the description, the size when loaded, when it was loaded |
| **scripts** | hook scripts, checklist scripts and script steps that ran for this card | the command, the exit status, the duration, the last lines of output. A checklist script records how long it took, and a script step the time between its start and its end |
| **code** | the templates and interceptor rules that acted on it: sanitizer, cache guard, verifier | the rule that matched, what it did, and which rung answered |
| **prompts** | the layers of the opening block, with sizes and versions | the text of each layer |

"Given" and "used" are kept apart on purpose. A server whose thirty tool definitions travel with every request and whose tools were never called is a cost with no return, and the [optimizer](optimizer.md) reads exactly this list.

What was used is in the record today, as the calls of tools, each with the tool and its class, and as the skills that were loaded, each by its name and the call that loaded it. What a session was given, its tools, its MCP servers, the skills offered and the mode of its permissions, is in the record as `session.given`, a report on its start. The layers of the opening block of a session with their versions are recorded by an event of a kind that the block of an adapter adds, and so is a hook script that the harness ran. See [what no kind holds yet](event.md#what-no-kind-holds-yet). The open card in the graph says, for each session by its generation, what the reports on its start state, added as the analyser adds them: a list that no report states reads "not reported", a list that every report states empty reads "none", and the sessions that no report speaks of are named. Only where no session of the agent has a report does it say that what the agent was given is not recorded, and it never shows an empty list, which would say that it was given nothing.

Everything a preview shows has passed the [sanitizer](sanitizer.md). Output a tool printed is kept on the node where it ran, up to a size limit.

### Durations

Every card has a duration, and every surface shows it: the graph, the cockpit's rows and the tree in the terminal.

| Card | Its duration is |
|---|---|
| run | from the trigger to the outcome, or to now. The outcome of an adopted run is the last end of its sessions, so once every session of it has ended its duration reads to that end, before the close an hour later and after it. An adopted run that a person or a rule stopped reads to the stop |
| agent | from the start of its first session to its end, or to now, split into model, tools and waiting. An agent with no end counts to the end of its run at the latest, where the duration of the run stops, so the time of a run that ended stops moving, while an agent of a run that goes on counts to now |
| plan, analysis | the time the pass took, including the time it waited for the person |
| script | the wall time of the process |
| gate, wait | the time it waited |
| a tool call, a script run | each one is timed, and a card sums them by tool. A checklist script and the script of a loop's condition record how long they took |

An agent's time has three parts. Model is the time its requests took. Tools is the time inside its tool calls, with the scripts those calls set off. Waiting is the rest: the agent stood still for a worker, for the person or for a limit. A call that waits for a worker or for the person counts as waiting. A call that was refused never ran, so it takes no time of tools: the time until its refusal, which a harness may write at the end of the turn, is waiting.

A request takes the time that a source reports of it, such as telemetry. One that no source timed takes the time since the event of its own agent before it, whatever the other agents of the session did meanwhile: the end of a tool call, the start of a turn, or for the first request of a worker the start of that worker. A run that was only imported has no record of its tool calls. There the time of a tool counts as model. The wait for a worker that the parent waited for does not where the import writes the end of that worker, which it does where the result of the call says that the worker completed. The wait for a worker that failed or was stopped counts. The import also names the agent of the session as the parent of every worker, so where a worker started one of its own, the end of that one cuts what a request of the agent of the session beside it takes, and the wait of the worker counts as its model. The time of tools of such a run is not known.

The time of tools of an agent is not known in two cases, and only where no call of it has a time in the log:

- **Nobody saw its calls.** Its record in a session begins with what the import read, as in a session that was only imported.
- **The log holds the end of a call and not the call, or a report of a call and not its end.** Telemetry writes the end of a call that went well, and of one that failed only how long it took, and it writes neither call. So a session that reported by telemetry and by no hook is such a case.

What the model leaves of the total is then neither tools nor waiting, since nothing tells the two apart. The details of a card in the terminal cockpit say so: `model 12m  tools not known  other 2h10m`. An agent that a hook watched and that called no tool is no such case, nor is one whose calls were all refused: its time of tools is known to be nothing. Where some calls have a time and others have none, the time of tools is that of the calls that have one.

The card of the execution graph says `tools not known` of such an agent too. In a session that was imported and then gone on with under the hooks, the time of tools is that of the part that the hooks saw. The lists of the open card hold that part alone as well, so its `It loaded no skill.` says nothing of the part before it.

One case cannot be told. Where a hook saw the agent begin and the hooks after it were lost, as when no daemon ran, the calls after it are in no event. The time of tools of such an agent reads as known, and is nothing or too small.

The end of a worker ends its time. Where a worker ended and is taken up again, its next request takes the time since the latest event of the session after that end, whatever its agent, and nothing where there is none. That event stands for what woke the worker, so where it is what woke it, the pause is none of its model. It is not always that, and then the number is wrong in one of two ways:

- **Too much.** Nothing in the record says what woke a worker whose own command in the background ended, for one. The pause then counts as model from the last event of the session on. Where the session wrote its last event a minute after the end of the worker, and the worker went on by itself the next morning, that night reads as model.
- **Too little.** Where other agents of the session went on after the worker was woken, its request takes less than it took. Where the worker went on after its end with no event of the session between, the request takes nothing.

That the pause is left out holds for the first pause of a worker alone. Its second start and its second end come under the ids of the first and are not kept, so no event marks a later pause, and the request behind one counts all of it as model, in every run in which no source timed that request, live or imported.

Cost adds up along the tree. Time does not. Four workers that ran side by side for an hour each took one hour of the run and four hours of agent time. A parent's duration is its own. The run shows both numbers: the time it took, and its agent time, which is the sum of its agents' durations.

## Sketch

```text
$ hive tree export-214
export-214 · shop-backend · #214 · 3h12m · 7h40m of agent time · $18.40 · needs you: 1
  plan            code only · matched swarm feature-delivery      <1s            $0.00
  coordinator     claude-code  deep      A  laptop  g2          3h12m  212 req   $6.10
  |- developer-1  claude-code  standard  A  w1      g1            47m   96 req   $3.20
  |- developer-2  claude-code  standard  B  w2      g3          2h31m  141 req   $4.75
  |- researcher   in-session   fast      A                         6m   11 req   $0.35
  `- reviewer     codex        deep      C  laptop  g1          1h04m   58 req   $4.00
                  WAITING FOR YOU 12m · cache cold in 9m

$ hive tree export-214 --uses developer-2
developer-2 · g3 · 2h31m: model 1h12m · tools 22m · waiting 57m
  tools       read 153 · write 48 · execute 37 (3 failed, 14m in all)
  mcp         hive toolbelt: 9 of 14 tools called · tracker: 2 of 31 called
  connectors  reports-db, run on corp-laptop over the VPN route · 6 queries · 4.1s
  skills      tdd, loaded 19:24 · offered and not loaded: 11
  scripts     pre-commit hook: 4 runs, 38s · checklist "tests pass": 2 runs, 3m10s
  code        sanitizer: 1 value replaced by its handle · verifier: not yet run
```

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| session names and titles | an identity that survives rotation and spans processes |
| per-session cost in each harness | totals over the whole tree, across harnesses and accounts |
| a harness's own view of its background agents | one tree for everything, including workers on other nodes |
| a harness's own list of the tools and servers of a session | the same list on every card, with what was called, how long it took and what it cost to carry |

## Open questions

- Should a follow-up prompt on a finished run reopen it or start a linked run? The proposal is to reopen within a day and link after that.
- How much of a tool call is kept for the preview? Arguments and results can be large. The proposal: the last calls of each tool, after the sanitizer, up to a size limit, on the node.
- A harness that does not report which worker made a tool call cannot fill the "uses" of an in-session worker. The card then shows the session's list and says so. See the capabilities in [Harness](harness.md).
