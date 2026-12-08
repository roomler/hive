# Knowledge base, navigator and memory

> The **knowledge base** is the indexed, searchable record of what was done and decided. Each entry belongs to a project, a node, a landscape or the person. The **navigator** is the search interface over it, for people and for agents. **Memory** is the small, curated part that is loaded into every session it applies to. A **relation** is a typed, recorded link from an entry to another entry or to a thing Hive knows. The **knowledge graph** is the knowledge base viewed as those things and relations.

Cluster: what agents can use · Related: [Storage](storage.md), [Rotation](rotation.md), [Prompt](prompt.md), [Tool](tool.md), [Skill](skill.md), [Project](project.md), [Optimizer](optimizer.md), [Vault](vault.md), [Node and landscape](node-and-landscape.md), [Cockpit](cockpit.md)

## What it is

After a few months a project has thousands of sessions, hundreds of handoffs, and decisions scattered over tickets and documents. Each new session starts knowing none of it. The knowledge base makes that record findable. Memory makes the most important part of it present without a search.

| Source | Indexed by default? | Note |
|---|---|---|
| handoffs and packs | yes | the densest record of what was done and why |
| briefs and run summaries | yes | what was asked, what came out |
| project documents and decision records | yes | from the repository |
| tickets and their comments | yes, where a tracker is bound | |
| skills | names and descriptions | so agents can find a procedure |
| landscape facts | yes | what exists and how to reach it |
| node facts | yes | what is true of one machine |
| transcripts | on the node only, after the [sanitizer](sanitizer.md) | they hold whatever a tool printed |

## Across projects

There is one index for the installation, not one per project. Each entry has an **owner**, and the owner decides who finds it.

| Owner | Holds | Found by |
|---|---|---|
| a **project** | handoffs, briefs, run summaries, decisions, tickets | sessions in that project's tree, up to the nearest seal |
| a **node** | what is true of one machine: its shells and tools, what is installed, what is broken, a GPU that two projects share | any session placed on that node, in any project |
| a **landscape** | what exists there and how to reach it: routes, jump nodes, which VPN has to be up | sessions of projects that may use that landscape |
| the **person** | preferences and working agreements | every session |

Without the second and third rows every project learns again that one machine has no working Python, or how the staging database is reached. Today such facts sit in one project's memory, or are copied into several skills.

A search ranks nearest first: the session's own project, then its ancestors, then the rest of its tree, then node and landscape facts. Each hit says who owns it. A [sealed project](project.md#sealed-projects) is a hard edge in both directions. Everything else is ranking.

An agent that learns something files it under the right owner. "The build needs this flag" belongs to the project. "This machine has no `python`" belongs to the node. The agent proposes the owner together with the entry, and the person confirms both.

## The navigator

One search, two kinds of user:

- a person, from the CLI, the terminal UI and the browser: "where did we decide the retry policy?", "which run last touched `export.rs`?", "what did the reviewer say about phase 3?";
- an agent, through the [toolbelt](tool.md): `kb_search` returns short hits with their sources, and `kb_get` reads one.

Every hit carries its metadata: owner, project, run, agent, time, files touched, ticket. Filters on that metadata do more for precision than any ranking trick.

A search can be narrowed to one or more projects, as every view of the [cockpit](cockpit.md#narrowing-to-projects) can. For a person that is a filter. For an agent it is already decided: its session belongs to one project, and a seal is a hard edge.

## Relations and the knowledge graph

*Asked for in the second review: a view of the knowledge base that also shows how facts relate to each other.*

An entry rarely stands alone. A decision replaces an older one. A handoff came out of a run. A fact about a machine is about that machine. A connector needs a handle and runs on a node, and that node reaches its target over a route. Each of these is a **relation**: a typed link from an entry to another entry, or to a thing Hive already knows.

| Relation | From | To | Recorded by |
|---|---|---|---|
| **owned by** | an entry | a project, a node, a landscape, the person | the entry itself |
| **produced by** | an entry, an artifact | a run, an agent, a session | the event that created it: `artifact.produced` for an artifact, `session.launched` for a handoff or a pack, `agent.started` for a brief, and for an entry that an agent or a person files an event of a kind that the block of the knowledge base adds |
| **about** | an entry | a node, a connector, a file, a ticket, a template | the entry's metadata |
| **supersedes** | a decision | an older decision | the person or the agent that filed it |
| **refers to** | an entry | an entry, a file, a ticket, a run, a handle | exact identifiers found in its text, by code |
| **needs** | a connector | a handle | the connector's definition |
| **runs on** | a connector, a session | a node | the definition, the placement event |
| **reaches** | a node | a node, by a route | the landscape's definition |
| **used by** | a handle, a connector, a skill, a template | a run, an agent | events. A loaded skill is [not a kind yet](event.md#what-no-kind-holds-yet) |

**Every relation has a source: a definition file, an event or an entry. None is inferred by a model.** "Refers to" is found by matching exact identifiers, such as a path, a ticket number, a run's name or a handle. It is not found by reading for meaning. This keeps the graph cheap, and it keeps it honest: a line in the graph can always be traced to the place that says so.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    D2["DECISION<br/>retry exports three times,<br/>then fail the job"]
    D1["DECISION, older<br/>retry until it succeeds"]
    RUN["RUN<br/>export-214"]
    HO["HANDOFF<br/>developer-2, g2 to g3"]
    CON["CONNECTOR<br/>reports-db"]
    HAN["HANDLE<br/>vault:client/reports-db"]
    N1["NODE<br/>corp-laptop"]
    N2["TARGET NODE<br/>reports database"]
    F1["NODE FACT<br/>corp-laptop has no python"]
    D2 -- "supersedes" --> D1
    D2 -- "produced by" --> RUN
    HO -- "produced by" --> RUN
    HO -- "refers to" --> D2
    CON -- "used by" --> RUN
    CON -- "needs" --> HAN
    CON -- "runs on" --> N1
    N1 -- "reaches, over the VPN route" --> N2
    F1 -- "about" --> N1
```

### What the graph answers

Some questions are about the lines and not about the text. A search does not answer them:

- **What is touched if this secret is rotated?** The handle, the connectors that need it, the nodes they run on, the runs that used them last week.
- **Why can this node not reach that system?** The routes from the node, what each needs, and the node fact that says the VPN client is not installed there.
- **Where was this decided, and what did it replace?** The decision, the run that produced it, the one it supersedes, the handoffs that refer to it.
- **What does this run stand on?** Its plan, definitions, prompts and templates with their versions, its connectors and handles, its nodes.
- **What stops working if this node is down?** The connectors that run on it, the routes through it, the schedules bound to it.

### How it is shown

In the browser, the **Knowledge** tab is a search with the graph drawn under it. A hit is drawn with what it relates to, two steps out, and any thing in the drawing can be made the centre. The view can be narrowed by project, by owner and by kind. A handle appears as a thing like any other. Its value does not appear anywhere. See [the secrets view](vault.md#the-secrets-view).

On the command line, `hive related <thing>` prints the same as a list.

For an agent, `kb_get` returns an entry together with its relations one step out, so that a decision arrives with the note that it has been superseded.

### What it is not

- **It has no store of its own.** Relations are rows beside the full-text index. They are rebuilt from definitions, events and entries, as the index is. A relation whose source is gone is gone at the next rebuild.
- **It is not an inventory to maintain.** Nobody draws this graph. The first design had a knowledge graph that had to be kept true by hand, and that weight was part of what sank it. A derived graph cannot drift from its sources, and it knows no more than they do.
- **It is not a model of the world.** A repository, a cluster or a database appears when a definition, an event or an entry names it. Hive does not go and discover what exists.

## Retrieval, and the question of RAG

```mermaid
flowchart LR
    Q["question"] --> F["filter by metadata:<br/>project, time, run, file, ticket"]
    F --> L["lexical search<br/>full-text index"]
    L --> H["short hits with sources"]
    H --> A["the agent reads the sources<br/>it judges relevant"]
    L -. "later, if recall proves poor" .-> V["vector search<br/>beside the lexical index"]
    V -.-> H
```

The position:

- **Retrieval, yes. Stuffing, no.** The agent searches and then reads. Hive does not paste retrieved chunks into a prompt on the agent's behalf. An agent that chooses what to read uses its context better than a pipeline that guesses.
- **Lexical first.** Code and engineering notes are full of exact identifiers: a function name, an error string, a ticket number. Full-text search with metadata filters finds those. It is also cheap, local and explainable.
- **Vectors when measurement asks for them.** Embeddings help with "something like this" questions. They add a model dependency and an index to maintain. They are added beside the lexical index when recall is shown to be the problem.

## Memory

Memory is deliberately tiny: a bounded file per owner, loaded at the start of every session it applies to, after the project prompt. It holds what nearly every session needs and cannot derive from the code.

A session loads the person's memory, then the memory of each project from the root of its tree down to its own, then its node's. The sum is bounded as well, because all of it is sent with every request.

Rules:

- **Bounded.** A size limit, enforced. A write over the limit fails visibly and forces something older out.
- **Frozen per session.** A session reads the memory once, at its start. That keeps the prompt cache stable.
- **Proposed by agents, accepted by a person.** An agent may propose an entry, with its evidence. Nothing enters memory unreviewed. An agent that can rewrite what all future agents believe is a risk.
- **Pruned on evidence.** The [optimizer](optimizer.md) proposes what to merge, drop, promote or move out, and a person accepts.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the harness's own memory files and project instruction files | nothing in their format. Hive can render memory into them |
| the repository's documents, the tracker | one index across them, with the run that produced each item |
| search inside one harness's session history | search across harnesses, projects and nodes |
| handoffs as loose files keyed by folder name | handoffs as first-class records keyed by project, run and agent |
| links between notes that a person keeps by hand, and graph stores that a pipeline fills from text | relations taken from definitions, events and exact identifiers, with a source for each |

## Open questions

- Transcripts in the index: valuable and sensitive. The proposal is to index them only on the node where they were produced, to pass them through the [sanitizer](sanitizer.md) first, and to make this a setting per project.
- How far out should the graph be drawn? Two steps by default. Beyond that a drawing of a real project is a tangle, and a list serves better.
- Should relations count in ranking? An entry about the node a session runs on is likelier to matter than one that only shares a word. The proposal: not at first. Rank by owner and text, and measure.
- "Supersedes" and "about" depend on someone saying so when an entry is filed. An agent proposes them with the entry, and the person confirms. How much of that confirmation is one click too many?
- Who curates memory when there are several people? Out of scope until there is more than one. See [Later](../later.md#several-people).
