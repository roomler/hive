# Later: several people, teleport, remote control

Three things are wanted and are not in the five phases: use by several people, moving running work to another machine, and controlling a session from somewhere else. One part of the third is in the plan: block B71 attaches to a session of this node in phase 3. This page says how each would work, what today's design already carries toward it, and what has to stay true now so that it remains cheap later.

None of it is built before the phase it depends on is in daily use. The first Hive took on a team server and a remote viewer before it could show what one session cost. See [the two lessons](architecture.md#1-two-lessons).

- [What has to stay true now](#what-has-to-stay-true-now)
- [Several people](#several-people)
- [Teleport](#teleport)
- [Remote control](#remote-control)
- [When](#when)

## What has to stay true now

Each row costs little today and would be expensive to add afterwards.

| Seam | Kept from the first version | Serves |
|---|---|---|
| **an actor on everything** | every command and every answer records who gave it: a person, an agent, a schedule or a rule | several people, remote control |
| **the API is the only door** | every surface goes through it with a token, also on the local machine | all three |
| **ids are unique everywhere** | never a counter: an id of what Hive originates is random and ordered by time, and an id of what a harness reported is derived from what it reported | merging history, moving the home |
| **places are named, not assumed** | a workspace is recorded as a node, a path and the repository it came from. A brief holds no machine paths | teleport |
| **the handoff is complete, and at the home** | handoffs and packs are forwarded when they are written | teleport |
| **accounts are personal** | account files live under `~/.hive/`, never in a repository | several people |
| **secrets by handle** | a definition names a handle. Whoever runs it resolves the handle with their own grant | several people |
| **the project is the unit of sharing** | the [project tree](concepts/project.md#the-project-tree) and its seals | several people |
| **storage behind an interface** | the embedded database can be exchanged for a server database | a team home |

Three of these seams are held by tests of the domain types (`crates/hive-core/src/seams.rs`), each of which names every breach it finds:

- **An actor on everything.** The kinds of event that are a command or an answer every time are named in one place, each declares that its envelope names its actor, and an event of one without an actor is refused when it is made and kept unread when it is read. A kind that is a command only where its data says so, such as a session that a person stopped, holds the case in its own check. The list keeps a kind from losing its actor unnoticed, and whether a new kind is a command is its author's choice of who it needs, which no test makes.
- **Ids are unique everywhere.** Every id type is listed. A made id is a UUID of version 7 with its random bytes, a derived id one of version 8, and no id type is made from a whole number, has a default, or reads a number or a UUID of another version. A made id takes its random bytes from whoever makes it, and the test holds its version and variant, not where the bytes came from.
- **A brief holds no machine paths.** A brief holds its words as bodies, so it has no field that a path could go into. The path of a file that an event carries is a path inside a workspace, which names its workspace by id and refuses a root, a drive, a share, `..` and a backslash. The folders of a machine are carried by one kind alone, the record of a workspace, which is no brief, and a test holds that no other kind carries one. The test holds the fields that a brief has; a path written into the words of a body is a text the tests cannot read for its meaning.

## Several people

### Three shapes

| Shape | What it is | Needs |
|---|---|---|
| **a guest** | someone else watches one of my runs, or answers its questions while I am away | tokens with roles |
| **a team home** | one daemon for a team. Each person's machines are execution nodes that dial out to it | people and membership, a routed inbox, a server database |
| **linked homes** | everyone keeps their own Hive. Homes exchange what belongs to shared projects | an exchange format, and rules for conflicts |

The proposal is to build them in that order and to stop as early as possible. A guest is a small step from the API. A team home reuses the node model unchanged. Linked homes are the only shape that needs something new, and they wait for someone who needs them.

Definitions need none of this. A project's `.hive/` directory is in its repository, so two people who share a repository already share its roles, swarms, workflows and the rules of its router.

### A team home

```mermaid
flowchart LR
    subgraph T["Team home · a server"]
        D["daemon"] --> DB[("history")]
    end
    subgraph A["Ana's laptop"]
        NA["node agent"] --- PA["her profiles<br/>her accounts"]
    end
    subgraph B["Boris's laptop"]
        NB["node agent"] --- PB["his profiles<br/>his accounts"]
    end
    BX["build box<br/>API account only"]
    NA -- "dials out" --> D
    NB -- "dials out" --> D
    BX -- "dials out" --> D
```

- **An account belongs to one person.** A person's subscription runs that person's work, on that person's nodes, and nothing else. Work that belongs to nobody in particular, such as a schedule on the build box, runs on an API account with a budget. This follows from [what Hive does not do with accounts](concepts/account.md#what-hive-does-not-do).
- **Every run has an owner.** A needs-you item goes to the owner first, then to the project's other members by rule. A person claims an item before answering it, so that two answers cannot cross.
- **One driver per run.** Others watch. The wheel is handed over explicitly, and the handover is an event.
- **Roles are few:** owner, member, guest. Membership is per project. The tree and its seals decide what a member can find.
- **Content stays on the node that produced it.** The home receives events, which hold numbers and names. Prompts and transcripts are fetched on demand, and a run can be marked private to its owner.
- **Cost is reported per person** as well as per project.

Not planned: several organisations on one daemon, pooled subscriptions, two people typing into one session at the same moment.

## Teleport

**Teleport** is a [rotation](concepts/rotation.md) to another node that takes the agent's workspace along. The agent keeps its name, its tasks and its place in the tree, and continues as the next generation on the new node.

Reasons to move: the laptop is about to close; the work needs the build box or a GPU; a target is reachable only from another node; a node is going down for an update.

### What has to move

| Part | How it moves | What stays behind |
|---|---|---|
| **the conversation** | as a handoff, or as a pack when the session is already gone. The same carry-over as in every rotation | the full transcript and the prompt cache. The new session starts cold |
| **the workspace** | through git. The work in progress is committed to a private ref and sent to the new node as a bundle, over Hive's own connection. There it is checked out and the commit is undone, so that uncommitted work is uncommitted again. Nothing is pushed to the project's remote | ignored files, build output, anything outside the repository |
| **large files outside git** | listed with their sizes before the move. Copied when a rule allows it | whatever no rule covers. The handoff names it |
| **running processes** | not at all. A dev server, a render or a watcher is listed in the handoff, and stopped or left running by rule | all of them |
| **the account** | the same account if it has a profile on the new node. Otherwise the next in the [order](concepts/account.md#the-order) | pairings made in the harness |
| **reach** | checked, not moved. Every connector the agent uses must be reachable from the new node | |

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant D as Daemon
    participant A as Node A
    participant B as Node B
    P->>D: hive teleport developer-2 --to B
    Note over D: preflight:<br/>harness, profile, tools,<br/>reach, capacity, size
    D->>A: at the end of the turn, ask for a handoff
    A-->>D: handoff, and the list of running processes
    D->>A: freeze the workspace, bundle the work in progress
    A-->>B: bundle, relayed by the daemon
    Note over B: check out,<br/>restore uncommitted work,<br/>compare the manifest
    D->>B: start the next generation from the handoff
    B-->>D: first act: run the handoff's verification
    D->>A: release the old workspace
```

- **Preflight before anything moves.** If the new node lacks the harness, a profile, a tool or a route, Hive says which and moves nothing.
- **At the end of a turn.** A turn in progress finishes, or is interrupted first.
- **Copy, verify, then release.** The old workspace is kept until the new generation has confirmed that the files match and its checks run.
- **In-session workers do not move.** They end with their parent's session. A teleport waits for them, or the next generation starts them again. Workers with a session of their own stay where they are, because agents talk through the daemon and not through each other's processes.
- **A planned shutdown is the same operation for a whole node.** Every agent on it writes a handoff while its cache is warm, and is then parked or moved.

Two heavier forms exist and are not planned:

| Form | Why not |
|---|---|
| copying the harness's own session store and resuming it on the other node | the store is a private format. A resume on another machine is also likely to start cold, because the opening block names the machine. It is used only where a harness documents such a move itself |
| snapshotting a container or a virtual machine | not Hive's job. If work runs in a container, moving the container is the platform's task, and Hive follows the node |

## Remote control

Three different things are called remote control. They need different machinery.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    P(["person, somewhere else"])
    P --> L1["1 · ANSWER AND STEER<br/>inbox · prompt · stop · rotate"]
    P --> L2["2 · ATTACH<br/>the session's own terminal"]
    P --> L3["3 · OPEN THE MACHINE<br/>a shell or the desktop of the node"]
    L1 --> D["Hive API and daemon"]
    D --> AD["adapter"]
    AD --> S["session"]
    L2 --> NA["node agent,<br/>which holds the terminal"]
    NA --> S
    L3 --> C["a carrier that exists already:<br/>SSH · an overlay network · Roomler"]
    C --> N["node"]
```

| Level | Gives | Works for | Built from |
|---|---|---|---|
| **1 · answer and steer** | answer needs-you items, send a prompt, interrupt, stop, rotate, teleport | every session whose adapter can steer | the API and the web UI, reachable from outside, and a push or chat connector for the phone |
| **2 · attach** | the harness's own screen, to read and to type into | sessions Hive launched in a terminal it holds, and harnesses with an attach command of their own | a pseudo-terminal. For a session of this node Hive holds it beside the daemon, which is block B71 of the [build plan](plan.md#3--launch). For one of another node its node agent holds it, and the daemon relays it |
| **3 · open the machine** | a shell or the desktop of the node | anything else: a session the person started in their own terminal, a vendor's login in a browser, a program with no command line | a carrier that already exists. Hive does not build one |

Level 1 is worth the most and costs the least. On the measured day a tree of agents waited two hours in total for seven prompts. It belongs with the inbox in phase 2. Level 2 comes in phase 3 for the sessions that Hive launched on this node. For the sessions of other nodes it needs a node agent, and comes with level 3 after phase 4.

### Roomler as a carrier

Roomler is the sister project: a private overlay network between a person's machines, with remote terminals and remote desktop on top. It fits here in four places. Each uses only what Roomler offers to any caller, its command line and its API.

| Hive needs | Roomler provides |
|---|---|
| the list of machines, and whether each is reachable | its list of peers. This makes it a **landscape provider** |
| a way from one node to another across NAT and VPNs | its overlay. This is a **route kind**, and a transport the node agent can dial over |
| level 3, a shell | its remote terminal, opened on the node from the cockpit |
| level 3, the desktop | its remote desktop: for a vendor's browser login on a machine nobody sits at, and for programs with no command line |

In the other direction Roomler needs nothing from Hive. Its app can link to a run in the cockpit and show a needs-you item in a room, through Hive's API.

The rule from the architecture stands: no code dependency in either direction. Hive runs without Roomler, over SSH or any other overlay. Roomler runs without Hive.

### Rules

- **Every remote command is an event with an actor.**
- **Attach is a permission of its own**, separate from watching, and switched on per node.
- **Hive shows the screen of a session and never reads it.** What Hive knows of an attached session comes from hooks, the status line, telemetry and the transcript.
- **An open terminal is outside the interceptor's rules.** [Interceptors](concepts/interceptor.md) see what an agent's tools do. They do not see what a person types into a shell. An attached session runs the harness, whose own shell mode the person can use. What its hooks see there is what the first task of block B71 has to show, and whatever does not hold is said before the terminal opens. Level 3 is as powerful as the user account on the node.
- **The node agent dials out.** Remote control opens no port on a node.
- **Only declared carriers.** Hive uses the carriers a landscape names. Whether a remote terminal into a company's machine is allowed is that company's decision, and Hive does not route around it.
- **A harness's own remote control stays.** Where a vendor's app can continue a session, that keeps working, and Hive records the session like any other.

## When

| Topic | Depends on | Earliest |
|---|---|---|
| answer and steer from outside | the inbox, tokens on the API | phase 2 |
| a guest | tokens with roles | after phase 3 |
| teleport | node agents | after phase 4 |
| attach, to a session of this node | the launch of sessions | phase 3, block B71 |
| attach, to a session of another node | node agents | after phase 4 |
| open the machine | node agents, a carrier | after phase 4 |
| a team home | people and membership, a server database | after phase 3, when someone needs it |
| linked homes | an exchange format | not planned |

## Open questions

- A bundle between two nodes that cannot reach each other passes through the home. What is the size limit, and what happens above it?
- Taking over a session that the person started in their own terminal means resuming it in a new one, after the old process has stopped. Should Hive ever do that unattended? The proposal is no.
- Is a team home the same installation as a personal one, or does a person keep both and link them? This decides whether linked homes can stay unbuilt.
- Which carrier is the default when several reach a node?
