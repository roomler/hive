# Storage

> What Hive keeps, and where: definitions in files, history in a database, large bodies as blobs, secrets in the vault's backend.

Cluster: seeing and steering · Related: [Event](event.md), [Knowledge base](knowledge-base.md), [Vault](vault.md), [Node and landscape](node-and-landscape.md)

*The original list has "DB storage" beside the knowledge base. It gets its own page because the split below is a design decision in its own right.*

## The split

| Kind | Examples | Lives in | Why there |
|---|---|---|---|
| **definitions** | projects, roles, swarms, workflows, templates, routes, schedules, connectors, the sanitizer's patterns | files: `.hive/` in a repository, `~/.hive/` for what is personal or sensitive | reviewable, versioned, diffable, and they travel with the project |
| **history** | events, and everything derived from them: runs, agents, sessions, cost, cache state, inbox | an embedded database | queried, aggregated, appended to constantly |
| **bodies** | transcript copies, handoffs, packs, artifacts, large tool outputs | a blob store on disk, addressed by content hash | large, written once, rarely read |
| **index** | the full-text index over the knowledge base, and the [relations](knowledge-base.md#relations-and-the-knowledge-graph) between its entries and the things they are about | beside the database | can be rebuilt from definitions, events and entries. The knowledge graph has no store of its own |
| **secrets** | credential values | the [vault](vault.md)'s backend | never in the three above |

The rule in one line: **what you would review goes in a file, what happened goes in the database.**

Nothing is written to the database, to the blob store or to the index before it has passed the [sanitizer](sanitizer.md). A plan is history: it is recorded as events, and a drafted workflow becomes a definition only when the person saves it as a file.

## The database

```mermaid
flowchart LR
    subgraph N1["laptop: home"]
        D["daemon: single writer"] --> DB[("hive.db<br/>events · projections · index")]
        D --> BL[("blobs")]
    end
    subgraph N2["build box"]
        A2["node agent"] --> Q2[("local queue")]
    end
    subgraph N3["corporate laptop"]
        A3["node agent"] --> Q3[("local queue")]
    end
    Q2 -- "forward when connected" --> D
    Q3 -- "forward when connected" --> D
```

- **Embedded and local.** One file, no server to run. The daemon is its only writer.
- **Events are the source of truth.** Tables such as "runs" and "cost per day" are projections. They can be dropped and rebuilt from the events.
- **Nodes forward, they do not replicate.** A node agent queues events locally while it is offline and forwards them when it can. Each event has an id, so forwarding twice is harmless. There is no consensus protocol and no failover. If the home node is off, the other nodes keep working and catch up later.
- **Content stays near where it was produced.** A node forwards metadata by default. Large bodies are forwarded on demand or by policy. Handoffs and packs are small and are always forwarded, so that an agent can continue on [another node](../later.md#teleport).

## Retention

| Kind | Proposal |
|---|---|
| events | kept. After a set time, fine-grained steps are compacted into per-turn roll-ups |
| transcript copies | pruned after a set time. The pointer and the roll-ups stay |
| handoffs, packs, briefs | kept. They are small and they are the knowledge base |
| artifacts | pointers kept. Bodies follow the project's own rules |

Nothing grows without bound by default. Today's tooling already shows what happens otherwise: registries with over a thousand entries that nothing ever deletes.

## What is deliberately absent

- No replicated transcript store across devices, no leases, no promotion. An earlier design had them. They were most of its weight.
- No graph database. Relations are rows, rebuilt like any other projection.
- No server database in the first versions. The storage code sits behind an interface, so a shared database for a team can be added later. It is not built now.

## Open questions

- The embedded database is decided for one person on a few nodes. A team sharing one cockpit needs a server database. That is sketched under [Later](../later.md#several-people) and is not in the five phases.
- Should definitions that live in `~/.hive/` be a git repository of their own, so that personal configuration has history too?
- Encryption at rest for blobs on a laptop: rely on disk encryption, or encrypt per blob? Disk encryption is the proposal.
