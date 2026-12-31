# Optimizer

> The part of the analyser that examines what every session carries from its first request (instruction files, memory, tool and skill lists) and proposes how to make it smaller and more current.

Cluster: seeing and steering · Related: [Analyser](analyser.md), [Prompt](prompt.md), [Knowledge base, navigator and memory](knowledge-base.md), [Skill](skill.md), [MCP and connector](mcp-and-connector.md), [Cache](cache.md), [Cost](cost.md), [Template](template.md)

*Not on the original concept list. It was asked for in the first review of this design, as an optimizer for `CLAUDE.md` and memory.*

## What it is

Every session opens with text it did not ask for: the harness's base prompt, the tool definitions, the list of skills, the instruction files (`CLAUDE.md`, `AGENTS.md`), memory. That **opening block** is sent again with every request of the session.

On one measured day each worker session opened with about 62,000 tokens. Sent with each of 2,385 requests, the block added up to 148 million tokens, a third of everything the workers sent. See [the content production example](../examples/content-production.md).

Instruction files and memory grow by accretion. Every incident adds a paragraph, and nothing removes one. The optimizer does three things about it: it measures, it finds, and it proposes.

It is one of the [templates](template.md) that ship with Hive, and it follows the same order: code first. Measuring needs no model. Of the ten kinds of finding below, five need none either, and those are looked for first.

## Measure: the opening block, layer by layer

The first output is a table nobody has today.

| Layer | Owner | Tokens | Sent with | Shown as |
|---|---|---|---|---|
| base prompt and built-in tools | the harness | fixed | every request | a number that cannot be changed |
| tool definitions of each MCP server | the connector | per server | every request of sessions that have it | a cost per server |
| skill list | the skills assigned | one line each | every request | a cost per skill |
| personal instruction file | the person | measured | every request, in every project | a cost per day. No file is sent more often |
| project instruction files | the project and its ancestors | measured | every request in the project | a cost per day |
| memory | the person, the project, the node | measured | every request it applies to | a cost per day |
| brief | the run | measured | every request of one agent | a cost per agent |

Where a harness reports this breakdown itself, the adapter uses it. Otherwise Hive counts the files and definitions it knows were loaded, four bytes to a token. What the first request of a session holds beyond them is one row, since no one can divide it further.

## Find

| Finding | How it is found | Needs a model? |
|---|---|---|
| **stale reference**: a path, command or function that the repository held and holds no more | checked against the index and the history of the repository | no |
| **duplicate**: the same rule in two instruction files that one session loads, or twice in one | text comparison | no |
| **cache breaker**: a date, a counter or an id in an early layer, behind words that say that it moves | pattern | no |
| **unused**: a skill never loaded, an MCP server whose tools were never called, a memory entry that never applied | events: what each session [was given](#the-largest-lever-is-not-the-file), what it called and what it loaded. No event says that an entry of memory applied | no |
| **wrong owner**: the same fact in the memory of five projects, or a fact about a machine in a project's memory | comparison along the [project tree](project.md#the-project-tree) | no |
| **contradiction** between two layers | both are read together | yes |
| **procedure in the wrong place**: steps for one kind of task, loaded for every task | read and classify | yes |
| **rule for a few paths, loaded everywhere** | the paths it mentions | partly |
| **history told as instruction**: "in March we tried X" | read and classify | yes |
| **dated wording**: emphasis and repetition written for older models | a vendor's audit guide, where one exists | yes |

Two rules are the same where the words and the signs are, and only the blanks between them differ. What is merely alike is for a reader: one of the two may be the exception to the other. A row of a table is not compared, and neither are files that no session loads together, as those of two folders side by side or of two harnesses.

## Propose

Hive tells much and proposes little. Every finding is told, with its lines, what shows it and what to look at. By itself it proposes nothing: a line that looks needless may be the exception that somebody wrote down after an incident, and no code can tell. So code proposes a change in two cases alone, in which nothing is lost whatever the line means:

- **a path to a file that git says was renamed** is written anew, in the form in which the old one stood, where the item is plainly an instruction with that one path in it, as *read* or *see*. Behind the path stands nothing, *first*, what the file is for, or what somebody does before or when it is due, as *before you change* or *when adding*: anything else may say where the old path is still right
- **an item that stands twice in a row in one list of one file** stands there once, where nothing hangs on it

A proposal is a diff with a saving attached: tokens per request, times requests per day, times the price. What becomes of any other line is the person's to decide, or that of a session that the person asks. Moving is better than deleting:

```mermaid
flowchart LR
    L["a line in an<br/>instruction file"] --> Q{"what is it?"}
    Q -- "applies to nearly every task" --> K["keep, tighten the wording"]
    Q -- "a procedure for one kind of task" --> S["move to a skill:<br/>loaded on demand"]
    Q -- "applies to a few paths" --> P["move to a rule scoped<br/>to those paths"]
    Q -- "a fact or a piece of history" --> B["move to the knowledge base:<br/>found by search"]
    Q -- "true for several projects, or of a machine" --> U["move to the right owner:<br/>a parent project, or the node"]
    Q -- "refers to something gone" --> D["look why it went:<br/>the line may say it"]
```

Memory gets the same treatment within its size limit: merge near-duplicates, drop entries about things that no longer exist, promote an entry every session needs into the project prompt, demote a rarely relevant one to the knowledge base.

## Guard rails

Shortening an instruction file is the riskiest edit in a project. A line that looks redundant may record an incident. Without the history, deleting it looks like tidying.

- **Nothing is applied automatically.** Every change is a [proposal](analyser.md), accepted by a person and committed as a diff.
- **Pinned text.** A person can mark a line or a section as load-bearing. The optimizer never proposes to remove, shorten or move pinned text. It may still report what the text costs. The mark is a comment that no reader of the page sees. `<!-- hive:pin -->` pins the section in which it stands, from the heading above it to the next one of the same level, and the whole file where no heading is above it; `<!-- hive:pin start -->` and `<!-- hive:pin end -->`, each on a line of its own, pin what stands between them. A pin grows with every doubt: what looks like a mark and is none of these, a file with more than 256 marks, or a file with a mark in which Hive cannot tell for sure where a block of code or a section ends, is pinned as a whole, and Hive says why.
- **The commit is the diff that was shown.** It is made on the branch that was checked out, from what the repository holds, and nothing else that stands in the working copy goes into it. Where the file has changed since, is edited or staged, or another branch is checked out, Hive refuses and says so. It refuses as well where a hook of the repository would judge the commit, where the repository signs its commits, where git knows no name for the author, and where the file passes a filter: those are the person's to run or to set. While the change is made Hive holds the lock of the index as git does, so no other command of git can commit it, or its reverse, in between. Where Hive is stopped in between, the lock stays, and the same acceptance goes on from there.
- **A proposal names the repository of its file.** A project can span several repositories, and two of them can hold the same file at the same path. So a proposal names the first commit of its repository, which every clone and every worktree shares, and Hive commits it in no checkout that says that it is of another. What a person rejected in one repository may still be proposed in another. A shallow clone does not hold the first commit, so it cannot say which repository it is, and a proposal made there names none. Where the proposal or the checkout cannot say, the branch and the version of the file decide whether it can be accepted, and what was rejected holds in the whole project.
- **A file in no repository is written whole.** The person's own file mostly lies in none. The diff names the hash of the whole file, so that a change anywhere in it since is a reason to refuse, and the way back is the diff in the log, turned round.
- **Reading a repository runs nothing that it names.** No hook, no monitor of the file system, no diff program and no text conversion of its settings starts, since a session can write those settings.
- **Masked text is in no proposal.** A change that touches a line in which the [sanitizer](sanitizer.md) hid something is not proposed.
- **Moves before deletions.** Text that moves to a skill or a path-scoped rule is still there when it is needed.
- **Small batches.** One instruction file and at most five changes with forty lines in all, so that an effect can be traced to its cause.
- **Watched afterwards.** The version of each layer comes with what a session was given, which [no kind holds yet](event.md#what-no-kind-holds-yet). After a change the [analyser](analyser.md) watches failure and escalation rates for the roles that read the file. When they rise, that is told beside the change, and the person takes it back with the diff that the log holds, turned round.
- **The personal file belongs to the person.** Proposals for it never come from a project's agents or from a detector that a project added, and are never visible to anyone else.

## The largest lever is not the file

The base prompt and the built-in tools cannot be edited. Which MCP servers, skills and tools a role is given can. A reviewer that never publishes does not need the publishing connector's tool definitions in every request. Sets per [role](agent.md) usually save more than any rewording, and they carry no risk of deleting a rule.

Hive counts for each role of a project what its sessions were given and none of them used, over at least 20 sessions that were given it: the servers with the number of their tools, the skills and the tools, each with the requests that carried it. It tells them and proposes nothing. A session that Hive launched says what it was given. One that the person started by hand does not, and counts for nothing here, and neither does one that made no request. A server that did not connect brought no tool, so the sessions in which it did not are not counted for it. The harness may also say what a session was given before its servers are there. Such a session counts for none of them, and what it used of them later counts all the same.

Each doubt counts as a use, since a person takes a server away on the word of this count:

- A worker inside the session of another uses what that one was given.
- A server is used where one of its tools was called or one of its skills was loaded. Its name is compared by the letters and digits alone, as the harness writes it in another way in the names of its tools. A server whose name has none is told never.
- A call or a load that names nothing which a session of the project was given counts as a use of all that it may have been: of every skill, of every server with its tools, or, where its name is that of no server's tool, of every tool of the harness. So does a call for a skill that no load follows, and one that reads the resources of servers without saying of which.
- An event of a call or a load that this version of Hive cannot read counts as a use of everything.

One such use in one session can hold back every server and every skill of a role. So with what a role never used comes how many things a doubt held back, and which use it was: where nothing is told, that is not yet to say that nothing is unused.

Three things it does not see. Look at them before you take a thing away:

- what was used in a session that you resumed by hand under a new id, which the log holds as a session of its own
- a prompt of a server that you named yourself, which no event holds
- a session that began before the time over which it counts, or that does not say what it was given

The evidence is on every card of the execution graph: what an agent was given, and what it used. A server whose tools were never called shows there with the price of carrying it. See [Run](run.md#inside-a-card).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| harness commands that show context use, list memory or generate an instruction file | the same numbers over time, per layer and across projects |
| a vendor's guide for auditing instruction files, shipped as a skill in at least one harness | that guide run on a schedule, with its output filed as findings |
| instruction files, path-scoped rules, skills and memory, in each harness's own format | nothing in the formats. Proposals are diffs to those same files |

## Open questions

- Is a local token estimate good enough to rank layers, or must counts come from the provider?
- How is "this rule mattered" ever proven? A rule that prevents a rare failure shows no use in the events. This is why pinning exists, and why deletion needs evidence that the thing referred to is gone.
- Should a session ever start with a trimmed set of layers as a trial, with the full set as a fallback? It would measure the effect directly, and it changes behaviour without the person seeing it. The proposal is no.
