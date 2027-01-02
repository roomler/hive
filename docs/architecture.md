# Architecture

Hive is a control plane for coding agents. It sits above existing agent harnesses (Claude Code first, then others through adapters). It decides where each agent runs, on which account and at which model tier. It records everything agents do as one stream of events, and it shows the person a live picture with the few places where they are needed.

This page describes the whole. Each concept has its own page under [`concepts/`](concepts/README.md), and each term has one meaning, fixed in the [glossary](../GLOSSARY.md). Part of this design is built: the [README](../README.md) says what runs today, and the [build plan](plan.md) what each block brings.

- [1. Two lessons](#1-two-lessons)
- [2. Principles](#2-principles)
- [3. The system](#3-the-system)
- [4. The spine](#4-the-spine)
- [5. How a session reaches Hive](#5-how-a-session-reaches-hive)
- [6. Nodes](#6-nodes)
- [7. Surfaces](#7-surfaces)
- [8. Code layout](#8-code-layout)
- [9. Reuse](#9-reuse)
- [10. What this replaces](#10-what-this-replaces)
- [11. What Hive will not build](#11-what-hive-will-not-build)
- [12. Phases](#12-phases)
- [13. Decisions](#13-decisions)
- [14. Later](#14-later)

## 1. Two lessons

Two earlier attempts shaped this design. Each failed in its own way.

**The patch-work.** A set of tools grew one at a time around a single economic fact: a long session's prompt cache is expensive to lose. One tool shows the cache countdown and holds prompts that would hit a cold cache. One makes exits wait for a handoff. One builds handoff substitutes when the account changes. One restores sessions after a reboot. One coordinates a hub with its workers. They work, and they share four weaknesses:

- The same fact is worked out in several places. What counts as a handoff is defined four times, cache warmth is computed three ways, the active login is read by three tools, and effort is set in five places.
- They stand on private interfaces of one harness, pinned to specific builds.
- They run on one operating system, with one machine's paths inside them.
- One project's policy is written into the coordinator's skill.

**The bloat.** The first Hive was built inside another product's daemon and server. Before it could show what one session cost, it had taken on a replicated transcript store with leases and promotion, a peer-to-peer viewer, a policy language for secrets, a knowledge graph and operating-system account mapping. Its description reached 438 KB. It was parked and removed.

The design below answers both. It has one place for each fact, it has no ties to any other product, and the order of work makes every phase useful before the next one starts.

## 2. Principles

| # | Principle | Because |
|---|---|---|
| 1 | **A control plane, not a harness.** Hive never runs an agent loop | the harnesses are good at it and improve monthly. Competing with them is the fastest way to fall behind |
| 2 | **See before steering.** The first thing built observes sessions the person already runs | it needs no change of habit, and it shows whether steering is worth building |
| 3 | **One owner for each fact.** Cache state, limits, the current handoff and effort each live in one place | the patch-work computed them several times and disagreed with itself |
| 4 | **Thin shims, one daemon.** What runs inside a harness only reports and asks. All state and every decision is in the daemon | chained plugins that each hold state cannot be reasoned about |
| 5 | **Events are the spine.** Every view is computed from one append-only log | a second source of truth is a second thing to keep right |
| 6 | **Agents outlive sessions.** A session ends for many reasons. The work continues under the same identity | this turns "continue under another account" from a rescue into a routine operation |
| 7 | **Every placement is explicit and explained.** Model, effort, account and node are chosen by rule, and the reason is recorded | "everything at the maximum" is what happens when nobody chooses |
| 8 | **Documented surfaces first.** Undocumented ones sit behind a versioned importer and never drive enforcement | harnesses change their internals without notice |
| 9 | **Definitions in files, history in the database.** Roles, swarms, workflows, the router's rules and tiers, and prices are reviewable text | what you would review belongs under version control |
| 10 | **Secrets by handle. Logins are never copied.** A secret reaches a tool, not a model. A subscription login stays where its vendor put it | transcripts leak, and vendors' terms forbid brokering their logins |
| 11 | **Local first.** One binary, an embedded database, no service to run | hosted layers in this field keep shutting down |
| 12 | **Every phase is useful alone** | this is the rule that prevents the bloat |
| 13 | **Code before models.** What a rule, a script or a query can settle is settled there. A model is called for judgement | a deterministic step costs nothing, gives the same answer twice and can be tested by replay. A model call is priced, varies and has to be checked |

Principle 13 was asked for in the second review, and it names something the design already did in several places. The router is a rules engine. A pack is built with no model call. The analyser's detectors are rules over events. Progress is published to a ticket from events. A loop polls outside the model. The [template](concepts/template.md) page turns it into one rule: a ladder of code, script and agent, tried in that order.

## 3. The system

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    P(["person"])
    SUR["SURFACES<br/>CLI · terminal UI · web UI"]

    subgraph DAE["Hive daemon · one per installation"]
        DP[("DATA PLANE · records<br/>ingest · event log · projections")]
        REG["REGISTRY<br/>definitions read from files"]
        CP["CONTROL PLANE · decides<br/>planner · orchestrator · router · scheduler · inbox<br/>analyser, which only proposes"]
        SVC["SERVICES FOR AGENTS<br/>toolbelt over MCP · vault broker · knowledge base<br/>interceptor rules, with the sanitizer"]
    end

    subgraph NOD["Every execution node"]
        ADP["node agent and adapters<br/>Claude Code · ACP · oh-my-pi · more later"]
        SHM["thin shims<br/>hook handler · status line"]
    end

    HAR["HARNESSES · unchanged<br/>Claude Code · Codex · pi · oh-my-pi · OpenCode"]
    MOD["model providers"]
    EXT["external systems<br/>trackers · databases · browsers"]

    P --> SUR
    SUR -- "commands" --> CP
    DP -- "views" --> SUR
    DP -- "state" --> CP
    REG -- "rules" --> CP
    CP -- "launch · steer · rotate" --> ADP
    ADP -- "start · prompt · answer" --> HAR
    ADP -. "event stream" .-> DP
    HAR -. "hooks · status · telemetry" .-> SHM
    SHM -. "events" .-> DP
    SHM -. "ask" .-> SVC
    HAR -- "MCP" --> SVC
    SVC --> EXT
    HAR --> MOD
    P -. "types into a terminal, as today" .-> HAR
```

Solid lines are control. Dotted lines are observation. The dotted line that runs from the person straight to the harnesses is the important one. The person can keep typing into a harness exactly as today, and everything else in the picture still fills in.

| Part | Does | Concept page |
|---|---|---|
| **Registry** | loads projects, landscapes, accounts, roles, swarms, workflows, templates, the router's rules and tiers, prices, connectors and schedules from files | [Project](concepts/project.md), [Storage](concepts/storage.md), [Template](concepts/template.md) |
| **Planner** | prepares every launched run: matches the request to a definition, runs the preflight, and starts an interview or a draft only when one is needed | [Planner](concepts/planner.md) |
| **Orchestrator** | owns runs: starts agents, applies swarm bounds, advances workflows and loops, verifies before accepting | [Run](concepts/run.md), [Swarm](concepts/swarm.md), [Workflow](concepts/workflow.md), [Loop](concepts/loop.md) |
| **Router** | chooses a placement for each session and records why | [Router](concepts/router.md), [Model, effort and tier](concepts/model-and-effort.md), [Account](concepts/account.md) |
| **Scheduler** | fires schedules and every internal timer | [Scheduler](concepts/scheduler.md) |
| **Inbox** | collects and ranks needs-you items, applies standing rules, returns answers | [Needs you](concepts/needs-you.md) |
| **Analyser** | reads finished and failed runs, and what every session carries from its first request. Proposes changes to definitions as diffs | [Analyser](concepts/analyser.md), [Optimizer](concepts/optimizer.md) |
| **Ingest** | turns every source into events and removes duplicates | [Event](concepts/event.md) |
| **Event log and projections** | the record, and the views computed from it | [Storage](concepts/storage.md), [Observability](concepts/observability.md), [Cost](concepts/cost.md), [Cache](concepts/cache.md) |
| **Toolbelt** | Hive's own tools for agents, over MCP | [Tool](concepts/tool.md) |
| **Vault broker** | resolves handles and opens authenticated connections | [Vault](concepts/vault.md), [MCP and connector](concepts/mcp-and-connector.md) |
| **Knowledge base** | indexes and searches what was done and decided, and keeps the relations between entries and the things they are about | [Knowledge base](concepts/knowledge-base.md) |
| **Interceptor rules** | the one ordered list that hook handlers ask | [Interceptor](concepts/interceptor.md) |
| **Sanitizer** | the first rules in that list: keeps secret values out of prompts and out of the store, at every door Hive can stand at | [Sanitizer](concepts/sanitizer.md) |
| **Node agent** | starts sessions on its node and forwards events | [Node and landscape](concepts/node-and-landscape.md) |
| **Adapters** | one per harness: observe, launch, steer, carry over | [Harness and adapter](concepts/harness.md) |
| **Thin shims** | what Hive installs into a harness: a hook handler and a status-line tap. They hold no state but a spool for the daemon and the hash of the last reading of each session | [Interceptor](concepts/interceptor.md) |

## 4. The spine

Five nested things carry every number in the system.

```mermaid
flowchart LR
    R["Run<br/>one goal"] --> A["Agent<br/>coordinator"]
    A --> A1["Agent<br/>worker"]
    A --> A2["Agent<br/>worker"]
    A1 --> S1["Session g1<br/>account A"]
    S1 -. "rotation" .-> S2["Session g2<br/>account B"]
    S2 --> T["Turn<br/>one prompt"]
    T --> ST["Step<br/>model request · tool call"]
```

- A **run** is what the person asked for.
- An **agent** is who works on it. Agents form a tree.
- A **session** is one context window of an agent. When it is used up, a **rotation** starts the next **generation**.
- A **turn** is one prompt and its consequences. A **step** is one model request or tool call.

Cost, time and status are measured on steps and summed upward. A harness knows sessions, turns and steps. The run, the agent and the generation are what Hive adds, and they are what make the picture continuous across rotations, accounts, harnesses and nodes. See [Run](concepts/run.md), [Agent](concepts/agent.md), [Session](concepts/session.md), [Rotation](concepts/rotation.md).

Two levels sit above the run. A run belongs to a **project**, and projects form a tree. The tree hangs under the **installation**, which holds what is the person's own and shared by every project: nodes, landscapes, accounts, the vault. Settings pass down this tree and numbers add up along it. A sealed project is a hard edge in it. See [Project](concepts/project.md#the-project-tree).

## 5. How a session reaches Hive

### Adopted: the person starts it by hand

Nothing changes for the person. Hive learns of the session through the shims.

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant H as Harness in a terminal
    participant S as Shim on the node
    participant D as Daemon
    participant C as Cockpit
    P->>H: types a prompt, as today
    H-->>S: hook: session started
    S-->>D: event
    D->>D: unknown session, open a run and an agent
    H-->>S: hook: sub-agent started, with role, model, effort
    S-->>D: event
    D->>C: the tree grows by one card
    H-->>S: status line: cost, context, cache, limits
    S-->>D: event
    D->>C: numbers update
    H-->>S: hook: permission requested
    S->>D: ask
    D->>C: inbox item
    P->>C: answers
    D-->>S: decision
    S-->>H: allow
```

### Launched: Hive starts it

Hive plans the run, and then places every agent before it exists.

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant D as Daemon
    participant R as Router
    participant N as Node agent
    participant H as Harness
    P->>D: hive run "goal"
    Note over D: planner, in code:<br/>match a definition, preflight, estimate
    opt the brief has gaps, or no definition fits
        D-->>P: inbox: the planner's questions, then the plan
        P->>D: answers and approval
    end
    D->>R: place the coordinator
    R-->>D: placement and reason
    D->>N: start a session: placement, role, brief, connectors
    N->>H: render to the harness's flags and files, then spawn
    H-->>D: event stream
    H->>D: toolbelt: start a developer with this brief
    Note over D: depth, concurrency and budget are checked here
    D->>R: place the worker
    R-->>D: standard tier, account B, worktree w2
    D->>N: start the worker's session
    H->>D: toolbelt: ask the person
    D-->>P: inbox item
    P->>D: answer
    D-->>H: answer, to the agent that asked
```

### Rotated: Hive continues it

A rotation is a launch whose brief is a handoff or a pack and whose agent already exists. The router places the new session afresh, which is how work moves to another account, tier or node. See [Rotation](concepts/rotation.md).

## 6. Nodes

One node is the **home**: it runs the daemon, the database and the web UI. Every other execution node runs the same binary as a **node agent** that dials out to the home. Target nodes run nothing of Hive. They are reached through routes.

The topology diagram is on the [Node and landscape](concepts/node-and-landscape.md) page. Three properties matter here:

- A node agent needs no inbound port.
- A node keeps working when the home is unreachable. It queues events and forwards them later.
- Nothing is replicated and nothing fails over. If the home is off, the cockpit is off. The agents are not.

### The install

Hive is installed for one user, with no rights of an administrator, by the binary itself: `hive setup` run from the download puts Hive in place, and `hive setup --undo` takes it out again. Setup refuses a process that runs as root, as SYSTEM or elevated as an administrator, before it changes anything. It writes nothing outside the user's own folders, the user's own keys of the registry and the user's own entries of the system's start at logon, and it starts no shell and no script.

| Part | Setup | Undo |
|---|---|---|
| The guard | a home whose database a newer Hive wrote stops setup before it changes anything, with the store's message, and so does a database whose version of the schema cannot be read, with words that name the file and say why | |
| The binary | the program writes its own bytes into `~/.local/bin` on macOS and Linux, or `%LOCALAPPDATA%\Programs\Hive\bin` on Windows, so a download's marks stay on the download. An upgrade stops the daemon through the installed binary first | removed, with the folders that setup made; on Windows, by a copy of the program once undo has ended. The program goes last of all, so that it is there to run undo again where a part before it fails. Before that, undo reads the settings of every profile again, and removes the program only where each reads and none runs it, or may. Where another home runs it, it stays, with its folder on the path and the record |
| The path | the value `Path` of `HKCU\Environment`, with its type kept, or one marked block in each start file of a shell that the user has. The block names the folder of the last setup, so setup under another prefix writes it anew, and undo of either takes it out. Setup reads the start files, or the value, and never the `PATH` of its own terminal | the value as it was, or Hive's lines taken out, with every line that the person wrote kept as it is, also one between the marks of the block, which stay with it then. A start file that undo cannot read is left and named, and undo fails |
| The start at logon | `hive daemon install`, or `hive daemon start` with `--no-logon` or in a session that reaches no start at logon. In the shell of a session of an agent, setup first asks the manager of the user, or launchd, whether it answers, and reaches no start at logon where it does not. In such a shell, setup that would start the daemon so is refused before it makes anything, since the daemon would end with that session. So is there an update on Windows while the user has no session at the desktop, since the start at logon could not bring back the daemon that it stops | `hive daemon uninstall`, or `hive daemon stop` |
| The harness | `hive setup claude` for each profile of Claude Code that is named or found, which is the one code of Hive that writes its configuration. Where none is there yet, setup ends with the next step, `hive setup claude` | `hive setup claude --undo` for each, and for the profile that `hive setup claude` set up by hand for this program. A profile of another Hive is named and left. So is a hook of which undo cannot show whose it is, as one that names its home or the program by a variable, or a home that is not there: the program stays then, and undo names the line of the file and fails |

Each part that ran is written in the record of the home, `setup/install.json`, before and after each step, and before each start file, so a setup that stopped says where, and undo takes back what the record names. A setup that stopped a running daemon and fails before the daemon runs again starts it again, through the program that is in place then. In the shell of a session of an agent, setup without `--no-logon` does so by `hive daemon install` of that program, since `hive daemon start` is refused there. A start at logon that the user may not change, as a task of Windows that an elevated session of an older Hive registered, stops neither: setup and undo do the rest, end with a failure, and name the one command for a terminal run as administrator that takes it away. Where it is one of another user, they say whose it is and name no command. Undo keeps the home, with its database and logs, unless `--remove-home` is given: then what Hive makes in a home goes, by one list of names, and what a person put there stays, with the folder. `--prefix <folder>` puts the binary and the home under one folder, as the selftest of a release does, and `--json` prints what each step did. `hive doctor` reads the record, and reads the parts of the install without changing them.

Where another user can write into the home, setup says so at its end, by the check of the doctor and with the command that mends it. It changes no right by itself.

Where the daemon of the start at logon ends with a failure, as after a crash, it is started again, and after a stop it is not:

| System | What starts the daemon again |
|---|---|
| Linux | five seconds after each failure (`Restart=on-failure`). systemd gives a unit up that starts more than five times in ten seconds, which that pause keeps it below |
| macOS | after each failure (`KeepAlive` with `SuccessfulExit` false). launchd starts a job at most once in ten seconds |
| Windows | the process of the task, `hive daemon --again`, which starts the daemon and waits for its end: five seconds after a failure, then after 10, 20 and 40 seconds, and then each minute. After a daemon that ran for a minute it begins with five seconds again |

The Task Scheduler of Windows does not do it: on the runners of the merge queue its setting `RestartOnFailure` started no program again, whether it was killed or ended with a code. With the process of the task, a daemon that was killed and one that ended with a failure are to come again within a minute, and one that was stopped is to stay away until the next logon, which the tests of the merge queue are to hold. Each failure is in the log of the home until the pause is a minute, and where nothing holds the home, `hive daemon status` says that a daemon is started within a minute. The price is that process: it takes 1.5 MB of memory of its own, measured on one PC, and waits without a timer while the daemon runs. Where it is ended, the daemon runs on, and nothing starts another one before the next logon. A `hive daemon stop` waits for its end too, since it holds the file of the program. A task that an older Hive registered starts the daemon at logon alone, until `hive daemon install`, which setup runs, writes it anew.

A daemon that comes back so also comes after a `hive daemon stop` that found none in between, on Linux and macOS, which that command says; `hive daemon uninstall` ends it. On Windows no daemon comes after a stop, also where the one that runs did not follow it. While that one still hangs, the process of the task waits for its end, and the Task Scheduler starts no second instance of the task, so once that daemon is gone, another one comes with `hive daemon start` or the next logon. An upgrade stops first as well: where that setup then fails and only the tries were stopped, nothing is started before the next logon, `hive daemon start` or `hive daemon install`. On Windows `hive daemon start` and `hive daemon restart` start the daemon through the task, where it stands and runs the same program, and so does a setup that starts the daemon again after a step that failed: a daemon that fails later comes back. Where the Task Scheduler starts nothing, as over SSH with no session at the desktop, and where the task is one of an older Hive, they start the process of the task themselves. Beside such a process that waits to try again they put another one in its place, which starts the daemon at once, and one whose daemon runs or starts is left as it is. In a home with neither the daemon is watched by nobody, which the command says. A daemon that the task starts has the variables of the user, as at the logon, and not those of the terminal, and so do the sessions that it launches. On macOS and Linux both start the daemon beside the entry, so after a failure the system starts it no sooner than at the next logon. In the shell of a session of an agent both start the daemon through the entry alone, on the three systems: a daemon that a session starts itself stands in the tree of that session, as does what keeps each session that Hive launches, and a stop of the session would end them all. Where the home has no entry for the program, they are refused before anything is stopped, and say to type the command in a terminal that no session started. So they are where the system says beforehand that it starts nothing by the entry: on Linux where no manager of the user answers, on macOS where the user has no graphical session, and on Windows where the user has no session at the desktop. Where the system fails to start it all the same, after a restart stopped the daemon, the command says that none runs. `hive daemon install` starts nothing itself in such a shell either. A shell is known as one of a session as an answer of the inbox is, by the processes above it and by the variable with which a harness names itself, so a harness that Hive does not know as one is not seen. A terminal, a server of tmux or an editor that a session opened counts as that session's for as long as its harness runs, also where the person types there: the words name the process, and another terminal is the way.

`hive daemon stop` waits for a daemon that took the stop until it has kept what it has under way, for a minute at most, and says so every ten seconds. It waits 15 seconds for one that did not take it, and kills neither.

`hive daemon start`, `restart` and `install` wait for as long as the daemon says that it starts, and an hour at most. Where the system starts the daemon and it ends after it said that it starts and before it answers, they end with a failure at once, and name the log. One that ends before it said so is waited for as one that is silent, for 15 seconds. The system starts it again all the same. Where the Task Scheduler does not answer within 10 seconds that it runs the task, `install` waits for the daemon all the same.

A daemon that such an entry starts and that finds the lock of its home held ends with success only where a daemon of the home answers or says that it starts. Otherwise it looks again for two seconds, since a daemon that was killed may leave the lock held for a moment. Then it ends with a failure, so that the system tries again. The log of the home says the same words once, and names the process that holds the lock only where it is known.

A daemon whose home is deleted or replaced under it, as macOS and Linux let a person do, finds it at the next look at its spool, within ten seconds. It takes nothing more of the spool at that path, whose hooks are for the daemon of the home that is there, leaves the store and the files of that daemon as they are, says so, and ends with a failure. So where the home has a start at logon, the system starts a daemon again, which makes the home anew where none is there: `hive setup --undo --remove-home` ends both, and a folder that is deleted by hand comes back.

The doctor fails where Claude Code is there and Hive's hooks are not, unless the record says that the person passed `--no-harness`, and says what to run. Each advice of it is one that a person can follow. It looks at each folder on the list of the import as the importer does, with the same judgement: where one is not there, or the importer refuses it or passes over a folder under it, the doctor warns, with why and what mends it, and never fails for it.

What the settings of Claude Code refuse to a launch the doctor reads and judges by the code of the launch itself, so it has no list of its own that could lag behind. It looks at the managed settings of the machine, the policy of the user on Windows, the settings of each profile with the copy of what a server manages, and the settings of the project in the folder where it runs. A launch says the first refusal alone. The doctor says each one, in the words of the launch, with the file and the name of the setting, and never a value, and a file that does not read hides nothing of the others. What keeps Hive's hooks from running fails, since Hive then sees no session, and so does what may keep them from it, such as a policy whose key does not read. Five things that nobody can read, or whose place nobody knows, are exceptions, and refuse a launch alone: the copy of what a server manages, which the harness fetches anew, a policy of the user that is no JSON, which the harness passes over, the files of git that do not read or lead to another machine, a settings file of the project that leads to another machine, and a folder whose path can be read in more than one way. What refuses a launch alone, such as a file that names a model, fails while steer is on. While steer is off, or where no daemon says how it stands, it is a warning: whoever only observes has nothing broken. In a profile that Hive was not asked for, each of these is a warning. In the user's folder a session reads the settings of the profile there as those of a project too, so where the doctor is asked for another profile it judges them as that session does. Where a link leads the settings of that profile to another machine, Hive launches no session in that folder, which the doctor says beside what the profile says. One refusal it leaves unsaid on purpose, with steer on too: Hive launches no session in the folder whose `.claude` is a profile of the person where the settings of that profile name an `apiKeyHelper`, which is the key of their own login and refuses nothing in any other folder.

## 7. Surfaces

All surfaces read and write the same API.

| Surface | For | Examples |
|---|---|---|
| **CLI** | scripts, quick looks, other agents | `hive status` · `hive sessions` · `hive tree <run>` · `hive cost --by tier` · `hive router report --by rule` · `hive plan "<goal>"` · `hive run "<goal>" --swarm feature-delivery` · `hive rotate <agent> --account B` · `hive accounts` · `hive nodes` · `hive secrets` · `hive templates` · `hive search "<question>"` |
| **Terminal UI** | a pane beside the editor's terminal | the [cockpit](concepts/cockpit.md): inbox, runs as trees, limits, today's spend |
| **Web UI** | the full picture | the cockpit, the interactive execution graph, the landscape, the knowledge graph with the secrets view, templates, history, cost reports, configuration views |
| **API** | everything above, and integrations | resources for runs, agents, sessions, events, inbox, placements, the router, findings, tasks, accounts, budgets, nodes, schedules, the conversation of a session, the titles of sessions, the projects that moved or are gone, the templates, the order of the accounts and their skips, the tasks that Hive keeps, the messages between agents, the events that a disk lost, the proposals, what a rotation would do; one live stream of events, and one of a conversation |
| **Toolbelt** | agents, in any harness | [tools over MCP](concepts/tool.md): tasks, messages, questions, search, handles, delegation |

An answer to an item of the inbox is the person's alone, on every surface. `hive answer` shows the item and asks once more on a terminal, so it is no command for a script or for another agent. See [Needs you](concepts/needs-you.md#answered-on-the-command-line). The conversations, the events and the items of the inbox are the person's to read, so `hive transcript`, `hive events`, `hive jobs`, `hive detect` and `hive inbox` do not give them to a [session of an agent](concepts/needs-you.md#whose-an-answer-is).

Every surface can be narrowed to one or more projects: `--project a,b` on the command line, a filter that holds across the tabs of the web UI. See [Cockpit](concepts/cockpit.md#narrowing-to-projects).

### The command line

The commands of the binary are one table in its code (`crates/hive/src/cli/mod.rs`), and its parser, its help and its completions are made from that table. The table below is the same list. A row says whether the command is in the binary now. A command of a later block stands here with its phase and its block, and is not in the binary until its block brings it. A test holds the two lists equal: every command of the binary is a row that says it is, every row that says so is a command of the binary with that phase and that block and that line, and a command of phase 1 whose module its block has built is in the binary. A hidden command runs and is listed nowhere: it has no row here, and the help and the completions do not name it.

A look asks the daemon through the API and never opens the database. It takes `--project a,b` and `--json`, which prints the answers of the API as the daemon gave them, on one line of ASCII.

| Command | Phase | Block | In the binary | Shows |
|---|---|---|---|---|
| `hive status` | 1 | B15 | yes | What needs you, what runs, the limits and today's spend. |
| `hive inbox` | 1 | B15 | yes | What needs you, as a numbered list. |
| `hive runs` | 1 | B15 | yes | The runs, newest first, with their time, cost and state. |
| `hive tree` | 1 | B15 | yes | One run as a tree of cards, with their durations and cost. |
| `hive sessions` | 1 | B15 | yes | The sessions, newest first, with their state and placement. |
| `hive events` | 1 | B15 | yes | The log of events, and with --follow each one as it comes. |
| `hive cost` | 1 | B15 | yes | What the requests cost, by tier, role, project, account or day. |
| `hive accounts` | 1 | B15 | yes | The accounts in their order, with the observed limits. |
| `hive cache` | 1 | B15 | yes | Sessions about to go cold, and what a cold start would cost. |
| `hive daemon` | 1 | B14 | yes | Runs the daemon of the home, or starts, stops or asks it. |
| `hive completions` | 1 | B15 | yes | Completions of the commands, for bash, zsh, fish or PowerShell. |
| `hive hook` | 1 | B12 | yes | The hook that a harness runs: posts its input to the daemon. |
| `hive statusline` | 1 | B12 | yes | The status line that a harness runs. |
| `hive setup` | 1 | B22 | yes | Puts Hive in place for the user, or takes it out again. |
| `hive import` | 1 | B13 | yes | Reads the transcripts of past sessions into the log. |
| `hive telemetry` | 1 | B13 | yes | The helper of the headers that a harness runs before it exports. |
| `hive check` | 1 | B11 | yes | Checks the definitions of the home and of a repository. |
| `hive db` | 1 | B08 | yes | The event store: its backup and its checks. |
| `hive tui` | 1 | B16 | yes | The terminal cockpit. |
| `hive open` | 1 | B17 | yes | Opens the web UI in the browser. |
| `hive router` | 1 | B19 | yes | The router in shadow mode, and its report. |
| `hive detect` | 1 | B20 | yes | The findings of the analyser. |
| `hive rules` | 1 | B28 | yes | The interceptor's rules, in the order in which they are asked. |
| `hive doctor` | 1 | B22 | yes | Checks an installation and says what to fix. |
| `hive jobs` | 2 | B34 | yes | Hive's own jobs: what is due and what ran. |
| `hive why` | 2 | B36 | yes | The placement of a session, and what decided each part. |
| `hive secrets` | 2 | B29 | yes | The vault's handles, never a value; changes wait for the daemon. |
| `hive answer` | 2 | B33 | yes | Answers an item of the inbox. |
| `hive transcript` | 2 | B69 | yes | The conversation of a session, and with --follow as it goes on. |
| `hive proposals` | 2 | B37 | yes | What the optimizer finds in your instruction files. |
| `hive rotate` | 2 | B35 | no | Continues an agent in a new session. |
| `hive sanitize` | 2 | B30 | yes | The sanitizer, on a text. |
| `hive steer` | 2 | B38 | yes | Turns steer on or off, runs sessions and caps what they spend. |
| `hive project` | 2 | B27 | yes | Projects that moved or are gone, to confirm them. |
| `hive tasks` | 3 | B42 | yes | The tasks of the runs, and who has to tick what is open in each. |
| `hive plan` | 3 | B45 | no | A plan for a goal, before it runs. |
| `hive preflight` | 3 | B45 | no | The checks of a plan before it runs. |
| `hive run` | 3 | B43 | no | Starts a run for a goal. |
| `hive templates` | 3 | B46 | no | The templates of agents and swarms. |
| `hive node` | 4 | B53 | no | The node agent, a mode of the binary. |
| `hive nodes` | 4 | B54 | no | The nodes and their state. |
| `hive search` | 5 | B63 | no | Searches the knowledge base. |
| `hive related` | 5 | B64 | no | What the knowledge graph relates to a thing. |

Every command ends with one of these codes, the same in every command, so that a script branches on one meaning. The shims that a harness runs, `hive hook` and `hive statusline`, end with 0 whatever happens, since a harness reads their code as an answer about its own work.

| Code | Name | A command ends with it where |
|---|---|---|
| 0 | done | it did what it was asked, and a check that it runs holds |
| 1 | failed | it could not, for a reason that no other code names: the daemon refused, the daemon took the request and did not answer within its wait, an answer did not read, a file did not write, the `api.json` of the home is not the user's own, or a check that it runs does not hold |
| 2 | words | its words are wrong: no command, an unknown command or word, a value that does not read, two words that clash, or a word that names nothing on this machine, as a folder or a project |
| 3 | no daemon | no daemon of the home answers: no `api.json`, nothing at its port, a server there that is not the daemon of the home, or a daemon that the lock of the home says runs and that opened no port within the wait |
| 4 | not there | the daemon does not have what an id names: a run, a session, an event, a cursor of another store |
| 5 | version | the daemon speaks another major version of the API, does not serve the resource yet, or gave an answer of a later revision that this build does not read |

A command that looks waits up to ten seconds for a daemon that says that it starts, as one does that reads a long log or moves its store to a newer schema. Then it says how far the start is: "Hive starts: it has read 7680 of its 10789 events. Ask again in a moment." It ends with 1 where the daemon answered so, and with 3 where the daemon has no `api.json` yet. The door `look::started` gives the same wait to a command that finds the daemon by itself, and says how far the start is where the wait ends first. The wait lies before the command asks the person anything. Behind the door nothing waits for a start but the connection to a daemon that runs and whose port takes none yet: it is tried again for ten seconds at most, and then the command is sent once.

A command says that it waits once the wait lasts longer than a second, in one line on the standard error, and not with `--json`.

## 8. Code layout

One Rust workspace and one binary with modes (`hive daemon`, `hive node`, `hive tui`, and the CLI commands).

```text
hive/
  crates/
    hive-core/      domain types: ids, entities, events. No I/O
    hive-registry/  definition files: loading, the project tree, versions, checks
    hive-store/     event log, projections, blobs, full-text index
    hive-adapter/   the adapter contract and capability declarations
    hive-claude/    Claude Code: launch stream, hooks, status line, transcript importer
    hive-acp/       one generic adapter for agents that speak ACP
    hive-omp/       oh-my-pi: its RPC mode, for what ACP does not carry
    hive-router/    rules, placement, account order, shadow mode
    hive-orch/      runs, the planner, swarms, the workflow state machine, loops, scheduler, inbox
    hive-rules/     the interceptor's rule list, the sanitizer
    hive-analyse/   detectors, findings, proposals
    hive-vault/     handles, backends, brokered connections, the matcher for known values
    hive-kb/        indexing, relations and search
    hive-mcp/       the toolbelt
    hive-api/       HTTP API, live stream, and the export of traces and metrics
    hive-tui/       terminal UI
    hive-testkit/   tests only: a scripted fake harness, golden logs, the scenario runner
    hive/           the binary
  ui/               web UI, built and embedded into the binary
  plan/             the build plan's source: blocks, estimates, the scripts that render and publish them
  docs/
```

`hive-registry` and `hive-testkit` were added with the [build plan](plan.md). Neither changes a decision: definitions need one loader below the router and the orchestrator, and the test kit is never linked into the release binary.

The export of traces and metrics stands in `hive-api`, under `src/export/`: a module for each of its parts with the unit tests of that part, the tests of the exporter as a whole in `export/tests.rs`, and the tests against a collector on the loopback address in `tests/export/`.

Candidate building blocks, all existing and maintained as of December 2026:

| Need | Candidate | Note |
|---|---|---|
| async runtime, HTTP | `tokio`, `axum` | mature |
| terminal UI | `ratatui` | mature |
| embedded database | SQLite through `rusqlite` or `sqlx` | mature. Its full-text index covers the first knowledge base |
| MCP | `rmcp` | the official Rust SDK |
| ACP | `agent-client-protocol` | the official crate. Protocol v1 is stable, v2 is a preview |
| telemetry in and out | none: OTLP over HTTP as JSON, written by hand | the `opentelemetry` crates are not yet 1.0, and their SDK reads the real clock and makes ids at random. The daemon takes in what a harness sends, and the export sends traces and metrics |
| secrets | `keyring`, `age` | active |
| matching patterns in text | `aho-corasick`, `regex` | mature. Many patterns in one pass over a text |
| pseudo-terminal | `portable-pty` | for harnesses with no structured interface, and for the harness's own screen that block B71 shows the person. Hive never reads what is drawn there |
| git | the `git` command | simpler and safer than a library for worktrees |

## 9. Reuse

The request behind this project was to reuse as much of the existing harnesses as possible. The division:

| Kept in the harness | Hive adds |
|---|---|
| the agent loop, built-in tools, compaction, permissions, sandbox | nothing |
| sessions, resume, fork | the agent identity across sessions; rotation across accounts and harnesses |
| sub-agents and their definition files | roles rendered into those files; placement per worker; one tree |
| skills, in the open format | a registry, assignment, distribution to nodes, use statistics |
| MCP client and configuration | connectors rendered into it; the toolbelt; an optional gateway |
| hooks | one handler that asks one rule list |
| telemetry, status line, usage commands | one collector, one event shape, cost across the tree |
| in-session loops, timers and workflow scripts | durable ones that outlive a session |
| plan mode inside a session, and skills that interview the person before work starts | a plan before any session exists, with its questions in the inbox |
| permission rules that deny a path or a command | the sanitizer's deny rules, and a check of everything Hive sends or stores |
| the vendor's login | selection among profiles the person signed in. Nothing more |

### Prior art

A survey in December 2026 found three open-source projects close to parts of this:

| Project | What it is | The gap it leaves |
|---|---|---|
| a Rust session manager for several harnesses, built on terminal multiplexer panes and worktrees, with a terminal UI, a web UI and an API | closest in form | bound to a multiplexer that Windows lacks; one daemon per person and machine; no cost tree, no routing, no accounts |
| Rust viewers that watch one harness's transcript folder, hooks and status line and draw an agent tree with cost | closest to phase 1 | one harness, one machine, read-only; no identity across rotations; no routing, accounts or scheduling |
| a role-based multi-agent system with a task graph and telemetry export | closest in ambition | one harness at heart, multiplexer-bound, no cost, one built-in workflow |

Claude Code's own background-session view covers one harness on one machine, and it keeps improving. Hive's distinct ground is everything across: across sessions (rotation), across accounts (placement), across harnesses (adapters), across nodes (landscape), with money attached.

Two more findings shaped decisions:

- **Screen-scraping harness terminals is a dead end.** A well-known project built on it was archived. Structured streams and hooks come first, and a pseudo-terminal is the last resort. The screen of a harness that block B71 shows the person is no source of anything: Hive shows it and never reads it, so nothing is scraped.
- **The established durable-workflow engines each need a server or a server database.** A few young Rust libraries run in-process on SQLite. All of them were previews or below 1.0 in December 2026, and all define workflows as code. Hive's workflows are files, and they stand on its own event log. See [the engine](concepts/workflow.md#the-engine).

## 10. What this replaces

| Today | Does | In Hive |
|---|---|---|
| a status-line module with buttons | cache countdown, cost of the next message, limits; "Pack & Clear", "Handoff & Clear", "Use latest handoff"; holds prompts on a cold cache | [Cache](concepts/cache.md) as one projection; [Rotation](concepts/rotation.md); the cache guard as an [interceptor](concepts/interceptor.md) rule |
| a handoff guard | makes exit, clear and resume wait for a current handoff; fires near a usage limit | rotation policy |
| an idle-handoff timer in the coordinator's guard | asks an idle session for a handoff while its cache is warm | a [scheduler](concepts/scheduler.md) job |
| an account-switch tool | prices each session across a switch; builds packs with no model call | [Account](concepts/account.md), [Router](concepts/router.md), packs in [Rotation](concepts/rotation.md) |
| a session-restore tool | reopens sessions after a reboot, from a hook-maintained registry | runs and agents in the [event](concepts/event.md) log; `hive rotate` and resume |
| a hub skill with its guard and viewer | a coordinator that ticks on a timer, runs workers in worktrees, keeps briefs, mailboxes and a board, tiers its workers | [Swarm](concepts/swarm.md), [Agent](concepts/agent.md), [Task and checklist](concepts/task-and-checklist.md), [Router](concepts/router.md), [Cockpit](concepts/cockpit.md) |
| a relay convention for questions from sub-agents | carries a worker's question through the main session | [Needs you](concepts/needs-you.md), on a direct path |
| per-tool journals | each tool's own log format | [events](concepts/event.md) |

Existing data is imported, not thrown away: the handoff archive, coordinator state, the restore registry and old transcripts.

## 11. What Hive will not build

- An agent loop, a tool set or a compaction scheme.
- A new skill format, a new tool protocol or a new agent protocol. Agent Skills, MCP and ACP exist.
- A replicated transcript store, leases, promotion or failover.
- A peer-to-peer viewer, a remote terminal, a remote desktop or any media transport. Carriers that exist are used. The terminal of block B71 is none of these: it shows the screen of a harness that runs on the node of the daemon.
- A general workflow language. Six step kinds, and a script step for the rest.
- A policy language for secrets. Scope lists come first.
- A model in the path of a secret check. The sanitizer is code.
- A knowledge graph with a store of its own, or relations that a model inferred. The graph is a view over what is already recorded. See [Knowledge base](concepts/knowledge-base.md#relations-and-the-knowledge-graph).
- A plugin interface for Hive's own code. A script is the extension point. See [Template](concepts/template.md).
- A model proxy in the default path.
- A terminal multiplexer.
- A general telemetry dashboard. The data is exported in a standard format instead.
- Anything that copies, pools or proxies a subscription login.
- Multi-tenant or team features, before one person uses the first three phases daily. See [Later](later.md).
- Anything that changes an instruction file, a memory or a definition without a person accepting the diff.

## 12. Phases

```mermaid
flowchart LR
    S1["1 · See<br/>observe what already runs"] --> S2["2 · Steer<br/>placement, rotation, budgets"]
    S2 --> S3["3 · Launch<br/>runs, swarms, workflows, schedules"]
    S3 --> S4["4 · Spread<br/>nodes, landscapes, more harnesses"]
    S4 --> S5["5 · Know<br/>knowledge base, memory, brokered secrets"]
```

| Phase | Builds | Useful because | Done when |
|---|---|---|---|
| **1 · See** | daemon, event log, the Claude Code adapter in observe mode (hooks, status line, telemetry, transcript importer), cockpit in the terminal and the browser, cost, the router in shadow mode, the analyser's detectors | the hierarchy, model, effort, cache, cost and waiting time of every session become visible, with no change of habit | a real twelve-hour run with thirty-odd workers is drawn live, and its totals match a recount from the transcripts within 2 % |
| **2 · Steer** | interceptor rules with the sanitizer at the doors Hive owns, rotation with handoffs and packs, accounts in the person's order with their limits, the project tree and the project filter, the router enforcing tiers for workers, budgets, the inbox with answers, the optimizer | the patch-work tools can be switched off one by one | a week of real work ran with rotation through Hive only, including an account change, and the shadow report's predicted saving was checked against the measured one |
| **3 · Launch** | `hive run` with the planner in front of it, roles and swarms, workflows with gates, templates, loops, the scheduler, ticket triggers, the toolbelt, the analyser's diagnosis and proposals | work can start without a person at a terminal | one real ticket went from trigger to merged change through a workflow, a schedule fired overnight and caught up after the laptop slept, and a preflight stopped a run before its first session |
| **4 · Spread** | node agents, landscapes and routes with the landscape view, connectors that run where a system is reachable, the generic ACP adapter and the oh-my-pi adapter | work runs where it must: the build box, the machine behind the VPN, a second harness for independent review | one run had workers on two nodes, used a target through a route, and had its change reviewed by another harness |
| **5 · Know** | the knowledge base and navigator, relations and the knowledge graph, curated memory, brokered connections with the sanitizer in the tool gateway, the secrets view | sessions start from what earlier sessions learned | an agent in a fresh session answered "where did we decide this, and why" from the knowledge base, with the source |

A phase is finished when it is in daily use, not when its tests pass. The acceptance cells that matter (a locked-down corporate laptop, a full-tunnel VPN, a machine nobody is logged into) cannot be tested from a development machine. They are reached on real nodes of a test landscape from phase 1 on, and in full in phase 4, when a node agent runs on each. See [Testing](testing.md#real-machines).

The [build plan](plan.md) cuts each phase into blocks of work, with the order they can be built in and an estimate for each. Phases 4 and 5 have been [postponed](plan.md#postponed-phases) since 2026-12-24, until the person takes them up again.

## 13. Decisions

All twenty-five are decided, on 2026-12-05. Five were settled first, in review. Six followed: the workflow engine (D8), the handling of subscription accounts once the vendors' terms had been read (D11), and the four designs the first review had asked for (D15 to D18). The four designs of the second review (D19 to D22) were confirmed after the extended cockpit mock: the planner, the sanitizer with the stated limit of its promise, templates under that name with the rule "code before models", and the knowledge graph. Two came with the request for a build plan: the three operating systems (D23) and real machines for tests (D24).

The last eight were confirmed once the [build plan](plan.md#8-decisions-and-open-points) had named the first block that depends on each. Seven were taken as recommended: D3, D4, D6, D7, D9, D10 and D12. The eighth is the order of building (D25), decided with the instruction to put parallel work and speed first.

A decided row fixes the direction. The open questions at the end of each concept page still stand.

| # | Decision | Choice | Why | Status |
|---|---|---|---|---|
| D1 | Database | embedded SQLite, behind an interface | one person, a few nodes, no service to run. A server database can follow for teams | **decided** |
| D2 | Web UI | a Vue single-page app, embedded in the binary | mature graph and table libraries. The Rust-native UI frameworks are all between major versions | **decided** |
| D3 | Binaries | one, with modes | one thing to install, sign and update on every node | **decided** |
| D4 | Definition formats | TOML for configuration, YAML for swarms and workflows, Markdown with front matter for roles | each matches what its neighbours already use. Role files stay close to the harnesses' own agent files | **decided** |
| D5 | Adapters after Claude Code | the generic ACP adapter second, then oh-my-pi through its own RPC mode | ACP reaches several harnesses at once, oh-my-pi among them. Its own adapter then adds what ACP does not carry. See [Harness](concepts/harness.md#the-order-of-adapters) | **decided** |
| D6 | Harness bindings | Hive's own thin parsers, generated from published schemas where they exist | community crates exist, with one maintainer. Evaluate them, and do not depend on them without a fallback | **decided** |
| D7 | Phase 1: build or adopt | build the ingest in Hive; learn parsing and pricing from the existing usage tools | the event model is the product. A viewer bolted on from outside would be another patch | **decided** |
| D8 | Workflow engine | Hive's own small state machine on the event log | the mature engines need a server or a server database. The Rust libraries that embed are previews and define workflows as code, where Hive's are files. See [the engine](concepts/workflow.md#the-engine) | **decided** |
| D9 | Model gateway | none by default; a slot for an existing one on API accounts | placement achieves the routing, and the harness already meters | **decided** |
| D10 | Use by several people | not built until phases 1 to 3 are in daily use by one person. The seams for it are kept from the first version | it was the first design's largest source of weight. See [Later](later.md#several-people) | **decided** |
| D11 | Subscription accounts | selection among profiles the person signed in, nothing else. A move from one subscription account to another of the same provider is asked first, unless the person set otherwise. API accounts for unattended runs and wherever Hive is handed to others | vendors' terms forbid sharing or brokering their logins, and they do not say plainly whether one subscription may be used after another. They were read on 2026-12-05 and are read again before phase 2. See [Account](concepts/account.md#between-subscriptions) | **decided** |
| D12 | Relation to Roomler | a landscape provider and a route kind in phase 4, later a carrier for remote terminals and desktops. Through its command line and API only, with no code dependency in either direction | embedding was the first design's first mistake. See [Later](later.md#roomler-as-a-carrier) | **decided** |
| D13 | Names | "swarm" for a formation, "Hive" for the system; tier names `deep`, `standard`, `fast`, `bulk`, `max` | one word, one meaning. See the [glossary](../GLOSSARY.md) | **decided** |
| D14 | Licence | MIT | permissive. Anyone may use, change and embed it | **decided** |
| D15 | Account order | accounts are used in the person's order. The first with headroom gets new sessions. Running work drains, and long-lived agents rotate before the limit | moving a session has a price, so only new sessions move for free. The two thresholds are still to be measured, and D11 holds one step of the order for an answer. See [Account](concepts/account.md#the-order) | **decided** |
| D16 | Project hierarchy | a tree. Defaults can be replaced further down, limits can only be tightened, and a sealed project closes its subtree | inheritance without surprises, and a hard edge around client work. See [Project](concepts/project.md#the-project-tree) | **decided** |
| D17 | Knowledge across projects | one index per installation. Each entry is owned by a project, a node, a landscape or the person | a fact about a machine should not be learned again in every project. See [Knowledge base](concepts/knowledge-base.md#across-projects) | **decided** |
| D18 | Analyser and optimizer | they propose changes as diffs to definition and instruction files, and a person accepts. Nothing is applied automatically | a system that rewrites its own instructions unreviewed cannot be trusted with them. See [Analyser](concepts/analyser.md) and [Optimizer](concepts/optimizer.md) | **decided** |
| D19 | Planner | a pass before every launched run. Code matches the request to a definition, runs the preflight and estimates. An agent interviews the person or drafts the steps only when the brief has gaps or no definition fits. What was asked, assumed or drafted is approved by the person or by a standing rule | the cheapest moment to find a missing input is before the first session starts. See [Planner](concepts/planner.md) | **decided** |
| D20 | Sanitizer | code only, at the doors where text reaches a model or Hive's store. The vault matches known values, which are replaced by their handles. Patterns are masked. What cannot be rewritten is held or refused. The limit of the promise is a harness's own tool result that no hook may change | a model that checks a text for secrets has read them. See [Sanitizer](concepts/sanitizer.md) | **decided** |
| D21 | Templates, and code before models | planner, sanitizer, analyser and optimizer are definitions of one kind: a contract, a position, and a ladder of code, script and agent, tried in that order. Projects add their own. An agent is never put on a hot path | one list of what acts on a run, and one rule for when a model is called. See [Template](concepts/template.md) | **decided** |
| D22 | Knowledge graph | a view over relations that definitions, events and entries already record. No store of its own, and nothing inferred by a model | the first design's knowledge graph had to be kept true by hand. A derived one cannot drift from its sources. See [Knowledge base](concepts/knowledge-base.md#relations-and-the-knowledge-graph) | **decided** |
| D23 | Operating systems | Windows, macOS and Linux from the first release. Every change is built and tested on all three, and each phase is accepted on all three. Packages, service modes and updates follow what Roomler's daemon already does on them | the patch-work ran on one operating system, with one machine's paths inside it. See [Testing](testing.md#the-three-systems) | **decided** |
| D24 | Real machines for tests | the nodes of a test landscape, reached through Roomler: the person's own machines and throwaway virtual machines, listed and driven with its command line. Their names stay under `~/.hive/` | the machines that matter cannot be reached from a development machine or from a hosted runner. See [Testing](testing.md#real-machines) | **decided** |
| D25 | Order of building | parallel work and speed come first. Blocks are built in waves along their dependencies, as wide as the accounts' limits and the person's hours for gates allow, and switched on phase by phase. A block may be built once the phase two before its own is in daily use, so building runs one phase ahead of the phase being accepted. Nothing of a phase is switched on before the phase before it is accepted, with an exception of 2026-12-24: the days of use of phase 3 may run inside those of phase 2, and phase 3 is accepted after it. A second exception, of 2026-12-25, is the conversation with a live session: the blocks B70 and B71 of phase 3 [wait for the acceptance of no phase](plan.md#two-blocks-that-wait-for-no-phase). A third, of 2027-01-02, is about building alone: the blocks of phase 3 [may be built before phase 1 is accepted](plan.md#phase-3-is-built-before-phase-1-is-accepted), and the phase is switched on no earlier for that | against one phase at a time this order is worth more than a quarter of the plan's calendar. Building further ahead was computed as well and saves next to nothing: the days each phase has to be in use set the calendar, and those are what the first lesson protects. See [the build plan](plan.md#4-waves-and-phases) | **decided** |

## 14. Later

Use by several people, teleport and remote control are designed for and not built. [Later](later.md) describes each, and lists what has to stay true from the first version so that they stay cheap.

## Examples

Two real pieces of work, mapped onto this architecture:

- [An engineering programme](examples/engineering-program.md): an eighteen-phase rework of a product's media path, tracked in one public ticket.
- [A content production run](examples/content-production.md): a cartoon episode from script to finished film, with publication and promotion clips to follow, and one day's measured numbers.
