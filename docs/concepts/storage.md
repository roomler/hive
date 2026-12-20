# Storage

> What Hive keeps, and where: definitions in files, history in a database, large bodies as blobs, secrets in the vault's backend.

Cluster: seeing and steering · Related: [Event](event.md), [Knowledge base](knowledge-base.md), [Vault](vault.md), [Node and landscape](node-and-landscape.md)

*The original list has "DB storage" beside the knowledge base. It gets its own page because the split below is a design decision in its own right.*

## The split

| Kind | Examples | Lives in | Why there |
|---|---|---|---|
| **definitions** | projects, roles, swarms, workflows, templates, the router's rules and tiers, prices, schedules, connectors, the sanitizer's patterns | files: `.hive/` in a repository, `~/.hive/` for what is personal or sensitive | reviewable, versioned, diffable, and they travel with the project |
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
- **On a local disk, in no synced folder.** The database is `hive.db` in the home, and the daemon refuses a home that lies on a file system shared over a network, or in a folder that a sync client copies elsewhere: SQLite keeps its journal whole only where the processes that open it share its memory, and a sync client copies a file that is half written. The folder is judged before the file opens. On Windows, a share is refused, also where a drive letter maps to it. On Linux, the file system of the mount is read, and `nfs`, `cifs`, `9p` and the like are refused, among them a drive of Windows under WSL. On macOS, a file system that the system does not call local is refused. On all three, a folder under a root that the system names for OneDrive, iCloud Drive or a client of the File Provider is refused, and so is one below a mark that Dropbox, Syncthing, Nextcloud or ownCloud keeps in the root of what it syncs. The message names the place and what was found there, and says to set `HIVE_HOME` to a local folder. Nothing overrides the refusal.
- **Events are the source of truth.** Tables such as "runs" and "cost per day" are projections. They can be dropped and rebuilt from the events.
- **Nodes forward, they do not replicate.** A node agent queues events locally while it is offline and forwards them when it can. Each event has an id, so forwarding twice is harmless. There is no consensus protocol and no failover. If the home node is off, the other nodes keep working and catch up later.
- **Content stays near where it was produced.** A node forwards metadata by default. Large bodies are forwarded on demand or by policy. Handoffs and packs are small and are always forwarded, so that an agent can continue on [another node](../later.md#teleport).
- **A backup is a copy of the database.** `hive db backup <file>` copies `hive.db` beside a running daemon, as it stood at one change. It holds the log and not the bodies under `blobs/`: in a home restored from it alone, a body whose reference the log holds and whose file is not there reads as an error of the store that names the reference. On Linux and macOS the copy is readable and writable by its owner alone from its making, as the home is. On Windows it takes the rights of the folder it is made in.
- **A migration comes after a copy.** Before an opening migrates `hive.db` to a newer schema, it copies the file beside it as `hive.db.before-<version>-<last change>`, where the version is the one that the file is migrated from. The copy is the log as it was written: the events, with the last change and its check. A copy under that name that holds the same last change and check is kept and not written again, so what the store holds beside the log, such as which bodies it holds, the names it holds claimed and its counts, may be older in a kept copy than in the file.

## Retention

| Kind | Proposal |
|---|---|
| events | kept. After a set time, fine-grained steps are compacted into per-turn roll-ups |
| transcript copies | pruned after a set time. The pointer and the roll-ups stay |
| handoffs, packs, briefs | kept. They are small and they are the knowledge base |
| artifacts | pointers kept. Bodies follow the project's own rules |

**A roll-up is an event.** The summary of a turn is appended as any event is, and the steps that it stands for are removed in the same transaction. A projection is a fold over the events, so it takes the summary as it took the steps, and a database made again from the events keeps the roll-up, where a table beside them would be a second source for every projection to read. The start of a run is never rolled up, and the record of every difference stays. A reader that took a position among the removed steps before the roll-up is told that the position is stale, and reads again from the start. A position that a read gives after the roll-up reads on, so a read from the start in pages of any size reaches the end, after any number of roll-ups. The store keeps the id of each removed step, and a text of one that comes again, from a queue that a node replays or from an import, is kept out as a repeat is, since the summary stands for it. The store has the roll-up and its tests. The kind of the summary is decided with the policy of when a roll-up runs, and until then nothing is rolled up.

**The policy is a job of the [scheduler](scheduler.md), `retention`.** Once a day, at 03:30 in the zone of the installation where `jobs.toml` names no time, it rolls up the oldest turns that ended more than the kept days ago, 30 where the file names none, at most 200 of them at a firing, so that the writer of the store is never held for long. It never takes a turn that is still open, nor the start of a run. A firing that a crash cut short leaves some turns rolled up and others not, and the next firing takes the rest. The turns that it reads fold with their group: when a group folds, each of its ended turns becomes a row of the store at the time of its end, and the job pages those rows oldest first beside the turns that memory holds, so that it takes the same turns whether their groups folded or not. The job is off where `jobs.toml` does not switch it on, and, whatever the file says, until the build reads the kind of the summary.

Nothing grows without bound by default. Today's tooling already shows what happens otherwise: registries with over a thousand entries that nothing ever deletes.

**The daemon's memory grows with what stands and with the world, never with the log.** What stands is a group of runs that has not ended, and a group that ended within the hold of one day. A run with a session that has no end stands. The world is what the person and the nodes define: the nodes and their last reports, the accounts and the windows of their limits, the projects, and the places of the workspaces. The store on disk grows with the log: the events, their indexes and the rows of folded runs. Memory does not, whether at rest or at the peak of a start, a rebuild or a request.

- **A group** is a run with every run absorbed into it, their agents, the sessions of those agents, the sessions that a lineage joins to them and the sessions that wait on a harness id of one of them. It has ended when every run and every session of it holds an end, and its hold runs from the latest of those ends and of the last event of each session. A group holds its parts apart from the record of its agent and run: a session that ended past the hold folds as a part of its own while the agent, the run or the lineage that it is of stands, and a small record of what stands stays in memory, so that an agent that works each day, a conversation resumed each day or a lead whose workers come over days holds no more on its fifty-sixth day than after its fourth day of work, by which its first parts have folded.
- **A group folds** once its hold has passed by the clock of the hub: on the tick of the ends, and at a batch once that clock has moved an hour since the last fold. Its answers are written as rows of the store, in the form that the API gives them, with the keys that find the group: its runs, agents and sessions, and the harness id of each of its sessions with the name of its harness. It writes no key of an event: the log keeps the run and the session that each earlier change of an id stated, and those find the group that held an event. A group folds in a unit of its own, so the answers of one group alone are in memory at a time, and a group whose answers fail, or whose write the store refuses, stands and blocks no other. A key finds every group that holds it, since two sessions of two groups may state one harness id. Each row carries the mark of the build, the price table, the zone, the version of each projection and the kinds that wrote it, by a number that the store keeps once for each mark, and rows of another mark are written again. The rows are a projection, dropped and rebuilt from the events as any other. A list over the rows that is narrowed to a project, a run, an agent, a session, a node, a name or the runs that ended since a time reads an index of the rows by that column, so that it reads the rows that it keeps and not every row of its family. At the end of each fold, whether or not a group folded, and after each page of a rebuild that folds, every projection that parts its state by group forgets what it holds of no group and no longer needs, so memory stays bounded in a home where nothing runs and no group folds.
- **A late event brings a group back.** An event that names a run, an agent or a session of a folded group brings the group back from the log before it is applied: the events of each of its runs and of each of its sessions, read through the indexes of the store. So does an event that names a harness id of the group, as a lineage that continues one of its sessions does; an event that comes again in place of an event of the group, which the run and the session at which the log held it before find; and a report about an event of the group whose envelope names none of it, through the event that it is about. The group then stands again, and folds again a day after its last event. A part comes back by its events, as a group does. A group whose record a projection keeps folds after the parts that fold beside it, with that record as a row, and comes back as the record and its own events, those of its sessions and those of its runs that name no session or one of its own sessions, never the events of its parts. A part comes back after the group whose record its events name, such as its run, so that the run never stands without its record. An event that comes again, which a parted projection cannot take in place, rebuilds every parted projection from the whole log, which brings every folded group back into memory: the rows of each go, as for a group brought back. A read takes a session from memory wherever memory holds it, and from the rows of the part or the group that folded it otherwise, so no read sees a session twice. The removal of its rows, and the check of the foreign key that SQLite adds to the removal of its own row, read the index of the rows of a group by the group and the mark, so it takes the same work however many groups folded beside it.
- **A rebuild folds as it goes.** The start, a refold on a new price table and every other rebuild of the projections read the whole log in one pass through one state of the store, and after each page fold every group whose hold has passed by the latest time that the pass has read, as the clock of the hub stood when the log was written, and on the last page by the clock of the hub at the call. A group whose rows of the current mark hold it as it stands, with no event of its runs or of its sessions after the change of its rows, is dropped from memory without being written again. A group whose rows were written at a change that the pass has not reached waits in memory until the pass reaches it, so a later event that names the group still brings it back. Every other group is written again, and the rows of the mark that no longer hold a group that stands are removed, as are the rows of another group at a position that the log no longer knows; two groups may hold one agent. Rows of another mark stand until the new mark is whole. At its peak a rebuild holds what stood at each point of the log, the groups of one page, and at a restart the groups that ended within about a hold of the pass. A group whose answers fail, or whose write the store refuses, stands and blocks no other, as in the fold. Where a read or a removal fails, every projection is reset, each group stands in the rows whole or not at all, and the next rebuild gives what a rebuild that never failed gives.

The store has the rows, the keys that find a group, the fold, the bring-back, the rebuild that folds as it goes, and the parts and the records, and their tests. The server of the API reads each list of runs, agents, sessions and placements a page at a time across memory and the rows, in one order and with one cursor, and builds the views of that page alone, and it reads a run, an agent or a session by its id from memory, from its row, or, where no row of the mark of the build holds it, from the events of its group through the indexes of the store. Until the daemon turns the fold on, no group folds.

## Measured

The database was measured on `ep-7`, the golden log of the twelve hours of content production that the test kit plays: 10,789 events and 5.06 MB of text, 469 bytes an event. The figures come from one machine under Windows, with the store built for release.

| Measure | Value |
|---|---|
| The file of `ep-7` after a checkpoint | 8.48 MB, 786 bytes an event. Batches of 1, 64 and 512 events give the same 2,071 pages |
| Where its bytes are | the table of events 7.34 MB, the index by run 0.34 MB, the index by session 0.33 MB, the index of ids 0.29 MB, the table of changes 0.15 MB, every other table one page |
| One twelve-hour day of `ep-7` | 8.5 MB, so about 250 MB for thirty such days, and about 490 MB if every hour of a month were as busy |
| A year of `ep-7` days | 3.9 million events, 3.1 GB of file, about 40 s for one rebuild of every projection |
| `ep-7` appended in batches of three, as hooks send them, through the writer thread | one batch at a time, so one commit each: 1,700 to 1,850 events a second, about 600 batches. Eight batches in flight, committed in groups: 4,700 to 5,800 events a second. Sixty-four in flight: 16,000 |
| A read of every event of `ep-7`, in pages of 512 | 120 to 140 ms, 11 to 13 µs an event. A read by run or by session takes as long for each event |
| A rebuild of every projection over a simulated week, 75,523 events | 0.75 to 0.85 s, through pages and through one state of the store alike |
| Each event compressed alone | saves 31 % with zstd, 35 % with deflate and 38 % with brotli |
| The whole log compressed at once | 6 to 8 % of its size |
| Fine-grained steps | `tool.called`, `tool.finished` and `model_request.completed`: 10,533 of the 10,789 events, 98 % of the bytes |

**Durable against a crash when answered, and against a loss of power once synced.** A job says what it asks before it is answered. A job may ask only that what it wrote be written, as the daemon hands the hook of a harness whose answer decides nothing: its group commits without a sync (`synchronous=NORMAL`) and is answered at once, and a crash of the daemon loses nothing of it, since the system keeps what a process wrote, however the process ends. A syncer of the store, with a thread and a handle of the journal of its own, syncs the journal behind the answer: once the queue of the writer is empty, which on an idle store is at once, and at least once every 64 groups of a stream. A loss of power may take the observations answered since the last sync, a tail of the commits and never one in the middle. A job whose answer decides, and every job that does not say otherwise, asks for a sync: its group's commit syncs the journal where it changed a row (`synchronous=FULL`), and on macOS the drive is asked to flush it as well, and the job is answered once the store is synced through that commit, so that what it rests on is on the disk with it, even where its group wrote nothing. The store says how far it is synced, so that what must not go before a commit is on the disk waits for it, as the removal of the file of a spooled hook that a job took, and the file of a body is removed only by a job that asks for a sync. A sync that fails turns every later group to one that syncs its commit, and a job that asks for a sync and whose group wrote nothing is then answered with an error, but where a sync that passed covers the commit before it. One commit for each batch, each synced, takes about 600 batches a second here, under the target of a thousand hook requests a second. With eight batches in flight, which the writer thread commits in groups, it takes 1,600 to 1,900 a second.

**No commit copies the journal.** A checkpoint copies the journal into the file and syncs the file, which a slow disk takes hundreds of milliseconds over, and SQLite by itself runs one inside a commit every 1,000 pages. The store runs it beside the writer instead, from a connection and a thread of its own, once for each 1,000 pages that the journal grows by. Beside a writer that never pauses, such a checkpoint never copies the whole journal, so from 10,000 pages the writer copies the rest itself. A read held open keeps the journal until it ends. The file of the journal is cut back to 8 MiB once the journal starts again.

**The writer's temporary storage is in memory.** Each job of the writer runs in a savepoint, and once the journal of a savepoint holds more than 64 KiB SQLite moves it into a temporary file. On Windows each such move took about 750 µs, on the path of a hook, and an append of the daemon that crossed the 64 KiB took 2.6 ms, and 0.34 ms with the writer's connection set to `temp_store=MEMORY`. SQLite empties that journal when the savepoint of the job is released, so in memory it holds one job at the most. The writer sets it once its opening is done: the opening's own work, its check, its migrations and its reread, keeps the default of SQLite, a file, since a later migration may build an index over the log. The drop of a mark of the folded rows keeps the default too: one statement deletes every row of the old mark, so its journal grows with the log. Outside a job it sets the default for its own group and memory again after it; inside a job it keeps the setting that its group began with, which SQLite fixes at the start of a transaction. A reader keeps the default, since the sort of a read may grow with the log.

**A fold writes a group with the same work however many groups folded before it.** The removal of the earlier rows of a group names the index of the rows of a group: with no statistics, SQLite plans a statement over a table `WITHOUT ROWID` that is not a `SELECT` through the primary key from the mark alone, and the folded rows of a store stand under one mark. The row of the group takes the change and the check of the fold in place, so the foreign key of the rows looks for none of them. Over groups of 208 rows, the write of a group took 1.3 to 1.5 ms over no other group and 108 to 168 ms over 2,000 groups, and now takes 2.9 to 5.6 ms over 2,000; written again over its own rows, it took 212 to 300 ms over 2,000 and now takes 3.0 to 5.5 ms. A test counts the steps of SQLite in the write of the first group and of the 2,000th, and holds them level.

**Event data stays JSON.**

- The store keeps each text byte for byte, so a binary form would be a second copy beside it, not a replacement.
- Compressing each event alone saves about a third.
- The growth is in fine-grained steps. Rolled up by turn, a day of `ep-7` keeps about 300 events: the 256 of other kinds, and a summary for each of its 41 turns.
- Every read measured is quick, and reads an index.

The figures are held by tests, since no code of Hive reads the real clock. On every change, `the_file_of_ep_7_stays_under_its_bound` holds the file of `ep-7` to at most a fifth above the size measured: the pages of a file depend on its texts and their order, not on time. A simulated week, seven days of `ep-7` with every id made anew each day, is three targets of fixed work in `crates/hive-store/src/sqlite/soak.rs`: `a_simulated_week_is_taken`, `the_reads_of_a_simulated_week` and `the_rebuild_of_a_simulated_week`. They are ignored on a change, and kept for the soak of [the testing page](../testing.md), which runs every night and times each from outside.

## What is deliberately absent

- No replicated transcript store across devices, no leases, no promotion. An earlier design had them. They were most of its weight.
- No graph database. Relations are rows, rebuilt like any other projection.
- No server database in the first versions. The storage code sits behind an interface, so a shared database for a team can be added later. It is not built now.

## Open questions

- The embedded database is decided for one person on a few nodes. A team sharing one cockpit needs a server database. That is sketched under [Later](../later.md#several-people) and is not in the five phases.
- Should definitions that live in `~/.hive/` be a git repository of their own, so that personal configuration has history too?
- Encryption at rest for blobs on a laptop: rely on disk encryption, or encrypt per blob? Disk encryption is the proposal.
