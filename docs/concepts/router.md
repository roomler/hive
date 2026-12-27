# Router

> The policy engine that chooses a **placement** for each session: the harness, tier, account, node and workspace, with the reason they were chosen.

Cluster: seeing and steering · Related: [Model, effort and tier](model-and-effort.md), [Account](account.md), [Cache](cache.md), [Cost](cost.md), [Interceptor](interceptor.md), [Agent](agent.md), [Analyser](analyser.md)

## What it is

Today a session's model and effort come from whatever the machine's settings say, and that is usually the most expensive option for everything. The router replaces that default with a decision that is made **per session**, **before it starts**, **from stated rules**, and is **recorded with its reason**.

The original concept list has a "model/effort router" among the agent roles. In this design the router is not an agent. It is a rules engine in the daemon, for three reasons:

- it has to decide before any agent exists;
- the same input must give the same decision, so that results can be compared;
- a model call that decides which model to call costs money on every spawn.

A small model can still help by labelling a free-text prompt as mechanical, standard or hard. That label is one input to the rules. It does not decide.

For a run that Hive launches, the kind and the size of each step come from its [plan](planner.md). The planner names them once, before the first agent of the work starts. The router decides, at every placement, from rules.

## Inputs and output

```mermaid
flowchart LR
    subgraph IN["What the router knows"]
        A["the request:<br/>role, task kind, size hints,<br/>files it will touch"]
        B["policy:<br/>project rules, budgets, pins"]
        C["state:<br/>account limits and headroom,<br/>node load, cache state"]
        D["capabilities:<br/>what each harness can do"]
    end
    IN --> R["Router:<br/>first matching rule,<br/>then constraints"]
    R --> P["Placement:<br/>harness · tier · account · node · workspace<br/>+ the reason"]
    P --> E[("event: placement decided")]
    P --> L["adapter launches or rotates the session"]
```

## Rules

Rules are ordered. The first match gives the tier, and a rule may name the harness. Where no rule names a harness, the default of the router's file gives it, as it gives the tier where no rule matched. Constraints then pick the account and the node.

The reason of a placement says, for each part, what chose it:

| Part | Chosen by |
|---|---|
| harness | a rule that names it, a [template](template.md)'s agent rung, a step of a [workflow](workflow.md), a member of a [swarm](swarm.md), the default of the routes file, the constraint capabilities, the parent of an in-session worker, or the generation before |
| tier | a rule, a role, a template, a step of a workflow, the default, an escalation, or a person |
| account | the order, the most headroom, the generation before, the parent, or a person |
| node | a step of a workflow, the constraint node, the parent, the generation before, or a person |
| workspace | the project's own on the node, one that Hive made for this agent, the parent's, or the generation before |

A part that the router did not choose, because it took the part as it found the session, as for a session the person started by hand, has no source. The account has none where no order of accounts is known, and a placement whose account has no source names no account. A placement may name the source of an account that is not known: a worker shares its parent's account and a rotation keeps its account, also where no harness has reported which account that is. The router names no actor of its decision: a person behind a placement is in the sources of its reason, and who asked for the launch or the rotation is the actor of the launch.

`hive why <session>` shows each decision for a session and for the workers that it hosts, with what chose each part, each budget that lowered the tier with its spend, and each account that was passed over with why.

A rule in a reason, whether it gave the harness or the tier or its ladder escalated, is named with the project whose router's file declares it, or none for one of the installation's own, since a pin of a parent holds in its children beside the child's own rules and a rule's name is unique only within the project that declares it.

```toml
# .hive/router.toml

# A pin: the requirement, stated once, in a place that enforces it.
[[rule]]
name  = "net-and-media"
pin   = true
match = { paths = ["agents/**/net/**", "crates/media/**"] }
tier  = "max"
why   = "networking and media: field bugs cost a release cycle"

[[rule]]
name  = "coordinators"
match = { role = "coordinator" }
tier  = "deep"

[[rule]]
name  = "reviewers"
match = { role = "reviewer" }
tier  = "deep"
ladder = ["max"]
harness = "other-family"        # not the harness that wrote the change

[[rule]]
name  = "researchers"
match = { role = "researcher" }
tier  = "standard"

[[rule]]
name  = "mechanical"
match = { kind = "mechanical" }  # renames, formatting, file moves, summaries
tier  = "fast"

[[rule]]
name  = "bulk-reads"
match = { kind = "bulk-read" }
tier  = "bulk"

[default]
tier = "standard"
harness = "claude-code"

# What a tier is on a harness, where this project wants it otherwise than the installation.
[tiers.claude-code]
fast = { model = "haiku" }

# A harness that Hive ships no tiers for has its tiers written where a rule names it.
[tiers.other-family]
deep = { model = "other-large", effort = "high" }
max = { model = "other-large", effort = "max" }
```

Every rule has a name, unique in its file, since a placement names the rule that chose it. A rule that an earlier rule of the file covers can never match, and `hive check` says so. The router tries the pins of a file before its other rules ([Rules across the tree](#rules-across-the-tree)), so a pin is said to be so only where an earlier pin covers it. Every tier that a rule or the default names, a rung of a ladder among them, has a dial on the harness it runs on, in the project's own file, in a file of a project above it, in the installation's or in the shipped one, and `hive check` says where one has none. `[tiers.<harness>]` says what each [tier](model-and-effort.md) is on that harness: a model and an effort. The file that Hive ships holds the default tier and the tiers of every harness that Hive ships an adapter for, so a file of the installation or of a project names a tier only to change it. A project's file comes before the installation's, and the installation's before the shipped one.

Which accounts a project may use is a limit of its [project](project.md) file, and the router's file names no account. Which of the allowed accounts comes first is the person's own [order](account.md#the-order). It is kept under `~/.hive/`, because a repository file should not name anyone's accounts.

The first rule deserves a note. A sentence such as "work on this subsystem always runs on the top tier" usually lives in a project's instruction file. There it states the requirement and enforces nothing. As a rule it is enforced, and it shows up in the reason on every placement it caused.

### Thirty example requests

The requests below are placed by the sketch above as the router's file of a project, with no file of the installation's own, so the dials that the sketch does not write are those that Hive ships. Each is a launch in that project, in one state: one node runs `claude-code` and `other-family` and holds the project's workspace, no account is listed, and no budget is set, so no price moves a row. A retry names the rule whose ladder it climbs and the tier that failed. An empty cell is a part that the request does not name, or that the placement does not have. The test `crates/hive-router/tests/page.rs` routes each row by the sketch, and fails where the router and the row differ.

| # | Role | Kind | Paths | Retry | Harness | Tier | Model | Effort | Tier chosen by |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `coordinator` |  |  |  | `claude-code` | `deep` | `claude-opus-5-6` | `high` | rule `coordinators` |
| 2 | `reviewer` |  |  |  | `other-family` | `deep` | `other-large` | `high` | rule `reviewers` |
| 3 | `researcher` |  |  |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | rule `researchers` |
| 4 |  | `mechanical` |  |  | `claude-code` | `fast` | `haiku` |  | rule `mechanical` |
| 5 |  | `bulk-read` |  |  | `claude-code` | `bulk` | `claude-haiku-5-5` | `low` | rule `bulk-reads` |
| 6 |  |  | `crates/media/src/lib.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 7 |  |  | `agents/edge/net/link.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 8 | `reviewer` |  | `crates/media/src/codec.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 9 | `writer` |  |  |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | the default |
| 10 |  |  |  |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | the default |
| 11 |  | `summary` |  |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | the default |
| 12 | `coordinator` | `bulk-read` |  |  | `claude-code` | `deep` | `claude-opus-5-6` | `high` | rule `coordinators` |
| 13 | `researcher` | `mechanical` |  |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | rule `researchers` |
| 14 | `reviewer` | `mechanical` |  |  | `other-family` | `deep` | `other-large` | `high` | rule `reviewers` |
| 15 |  | `mechanical` | `docs/readme.md` |  | `claude-code` | `fast` | `haiku` |  | rule `mechanical` |
| 16 |  |  | `crates/media` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 17 |  |  | `crates/mediation/src/lib.rs` |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | the default |
| 18 |  |  | `agents/edge/network/link.rs` |  | `claude-code` | `standard` | `claude-sonnet-5-6` | `medium` | the default |
| 19 |  |  | `agents/net/link.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 20 |  |  | `docs/readme.md`, `crates/media/build.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 21 | `coordinator` |  | `agents/edge/net/link.rs` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 22 |  | `bulk-read` | `crates/media/assets/clip.mp4` |  | `claude-code` | `max` | `claude-opus-5-6` | `max` | rule `net-and-media` |
| 23 | `reviewer` | `bulk-read` |  |  | `other-family` | `deep` | `other-large` | `high` | rule `reviewers` |
| 24 | `writer` | `bulk-read` |  |  | `claude-code` | `bulk` | `claude-haiku-5-5` | `low` | rule `bulk-reads` |
| 25 | `reviewer` |  |  | `reviewers` failed at `deep` | `other-family` | `max` | `other-large` | `max` | the ladder of `reviewers` |
| 26 | `tester` | `mechanical` |  |  | `claude-code` | `fast` | `haiku` |  | rule `mechanical` |
| 27 | `reviewer` |  |  | `reviewers` failed at `max` |  |  |  |  | no placement: the ladder of `reviewers` is done |
| 28 | `reviewer` |  |  | `reviewers` failed at `standard` |  |  |  |  | no placement: the ladder of `reviewers` is done |
| 29 | `coordinator` |  |  | `coordinators` failed at `deep` |  |  |  |  | no placement: the ladder of `coordinators` is done |
| 30 |  |  |  | `nightly` failed at `fast` |  |  |  |  | no placement: the ladder of `nightly` is done |

Row 8 is the pin at work: the request of a reviewer that touches the media code runs at `max` on the harness of the project, and not on the reviewers' harness. A retry climbs the ladder of the rule it names, whatever the request matches now, and a ladder ends at its last rung, at a tier that is not on it, and at a rule that has none. A tier that a ladder names again after its first place, as the rule's own tier written on its ladder, counts at its first place alone, so that every retry climbs and a climb ends within the length of the ladder.

### Rules across the tree

A request is placed by the router's files of its project, of every ancestor of its project up to the root, and of the installation's own. Where a project has several checkouts, the file of the request's own checkout is its project's, and for a project above the files of all its checkouts count: of two rules of one name, two defaults, or two dials of one harness and one tier, the first checkout's stands, in the order in which the registry lists them. The own checkout of a session's request is the checkout of its workspace, and where a request names none, or one whose file declares another project, the files of every checkout of its project count, as for a project above. A project that no file declares, as the one that the home keeps for the work of a folder that no project declares, is placed by the installation's file and the shipped one alone. A project whose parent no file declares gets no policy, and nor does one whose own checkout leaves it unknown: no project file of that checkout loaded, or none of any checkout declares the project any more. Nor does a project where a router file of its own, of a project above it or of the installation never loaded, so that no decision rests on a part of its files. A file that loaded once and then broke counts as it last loaded, as the registry keeps it.

Two project files can [disagree](project.md#sketch) about where a project stands, and a session can write such a file. Then there is more than one way up from the project, one for each place that a loaded file gives it or a project above it, and nobody knows which is the right one. On each way the router's files count that stand beside the project files of that way, so a file that disagrees brings its own rules into its own way alone. Hive places the request by each way, and the lowest tier holds: `bulk`, `fast`, `standard`, `deep`, `max`. The right way is one of them, so a wrong parent lifts no request, and it may lower one until the files agree. Where Hive keeps [the place that the project had](#a-project-that-moved-or-is-gone), a way that gives it another place counts for nothing, as one by the file of a worktree that names another parent than the file of its main checkout.

A launch waits until the files agree where nobody can say what the lowest tier runs on: where two ways of that tier name different harnesses, or where the ways do not all give the tier the same dial. It waits too where no way is left, and a retry waits where one of the ways has no further rung for it. A way with a parent that no file declares, or with no dial for its tier on the harness of the work, is passed over. Where that last one is the right way, another may answer with a higher tier than it names: on its own it would place the work nowhere. In shadow mode a session of such a project is decided as its launch would be placed, and where that would wait it is not decided until the files change.

A router file in reach that never loaded may hold a pin, and a session can write one into its own checkout. So a launch waits for it, whether the project files agree or not, and the reason names the file: the rules above it are not taken in its place. For the same reason a launch waits where the project's only parent is one that no file declares, and where the own checkout of the work leaves its project unknown: the reason then names the project file of that checkout. It waits as well for [a project that moved or is gone](#a-project-that-moved-or-is-gone). In shadow mode such a session is not decided until the files change. The home keeps which checkouts Hive has read, so a restart of the daemon ends no such wait, and it knows a parent that another checkout declares before a session starts there. A checkout that does not answer after a restart, or whose drive is away, is still one: work in it waits until it is read. So does work elsewhere of the project that its file declared last, or of one whose parent it declares, where no other project file declares that project or that parent. The reason names the project file of that checkout, or the parent. Where another file does declare it, the work is placed by the files that are read, without the router file of the checkout that is not. The daemon says at its start how many checkouts it could not read, and names the first.

There are limits. A checkout on another machine, as on a share, is not asked for by a start: it is read again with the next session there, and what waits for it waits until then. It is never found to be gone, so the home keeps it for good. Where such a checkout will not come back, the person takes its entry out of `checkouts.json` in the home while the daemon is stopped, and no work waits for its file any more. Work of a project that this checkout alone declared waits on, for the word of the person that [the project is gone](#a-project-that-moved-or-is-gone). A checkout that stands and lost its project file stays one too, since a session can take that file away, and work in it waits until the file is back. Where the person took the file away for good, as to have the folder belong to the project above it, that entry is taken out in the same way, and a new session there is then of the project above. A session that starts while a checkout gives no answer, in another folder that only the project file of that checkout names, is filed as unfiled work and stays there. A checkout whose folder is gone, with the folder above it still there, as that of a mount that is away, is forgotten at a restart, and its project is then one that no file declares: its work waits no more for that file, but for the word of the person that the project is gone. While the file in which the home keeps the checkouts cannot be read, all work waits, and the daemon says so and reads the file again at each scan. And where that file holds no list of checkouts any more, the daemon takes them from its log, which does not know a checkout that lost its project file, nor which project one declared, nor where the projects stood. The work there then waits no more, and a project that waited for the word of the person has the place that its files give it. The daemon says so where its log names a checkout.

A session that started while the project file of its checkout did not load, or while the project files disagreed about its project, is filed as unfiled work and waits too, also once the files are mended: a new session there is filed by what they say then. Where nothing decides between two clones that [disagree](project.md#sketch), as where one of them stands on an older branch, each new session in either of the two is such a one, until the person has the files agree or lists the folder in the home. So it is where one of two clones takes a new id and keeps the name and the parent, since two projects then stand at one path: the person's word [that it moved](#a-project-that-moved-or-is-gone) is taken and no project is listed any more, and new sessions in both wait until the other clone has the new id too or one of the two has another name. A folder that became a checkout only after a session began is none of its checkouts, unless the project tree had no place for its project as the file came: where the file did not load, disagreed with one of a clone, or named a parent that no file declared. A home without any router's file waits for none of this, since the file that ships with Hive places its work. It waits for a project that moved or is gone all the same. A worker that a session spawns waits wherever a launch there waits, where Hive enforces ([Where enforcement actually happens](#where-enforcement-actually-happens)). The two differ in some states, among them these. The checkout of a worker is the nearest one at the folder of the session or above it, also one that lost its project file. So it is for what shadow mode decides of a session that runs. A launch that Hive makes is asked by the nearest one that has its file. So where the home lists a repository for a project, and that repository lost a project file of its own, Hive still launches sessions there, and each worker of theirs waits: until the file is back, or, where it was moved into the home for good, until the person takes the entry of that checkout out of `checkouts.json` while the daemon is stopped. And where a folder that the home lists is in no repository, or has a project file of another project, its workers wait for a folder above it that lost its file, and no launch that Hive makes does. Where the limits of a project are not known, since a file of it does not read, a launch is refused and a worker goes on, held to the rest. And what the home keeps of the checkouts is asked for a worker in the checkout of its work alone, and not for work elsewhere.

The router does not read the [project tree](project.md#the-project-tree). Hive puts the rules of those files in one order, and the router takes the first that matches:

1. the pins of the installation's own file;
2. the pins of the projects, from the root down to the project of the run;
3. the other rules of the projects, from the project of the run up to the root;
4. the other rules of the installation's own file.

Each file keeps its own order, and the file that Hive ships holds no rule. So no project overrides a pin above it, and of two plain rules the nearer wins. A rule is named by its name and the project that declares it, so two rules of one name in two projects are two rules, and of two of one name in one project the first stands.

A seal does not stop a rule. A [sealed project](project.md#sealed-projects) stops content, and the accounts, landscapes and secret handles of the projects above it, but a rule is the person's own policy, and a requirement that ended at a seal unseen would be lost where it matters most. So a pin of a parent holds in a sealed child and below it.

The default tier and the default harness are those of the nearest file that names one, then of the installation's own, then of the shipped one, and the default tier is `standard` where none names one. Of the dials of one harness and one tier, the installation's own stands over those of every project. The file of a project is written by whoever wrote its repository, so it cannot change what a tier of the person's own file is, and a pin of that file places its tier on the model and the effort that the file gives it. A tier that the installation's file does not define is defined by the nearest file of a project that defines it, and else by the shipped one. Each dial stands whole, its model with its effort.

### A project that moved or is gone

The pins of the projects above a project hold for its work, and a session can write the project file that says which those are. So Hive keeps the place that each project had, by the projects above it: the first one that [the project tree](project.md#the-project-tree) gave it, where the file of a main checkout goes before those of its worktrees and nothing decides between two clones. Where no file gives the project that place any more, its work waits. So does work in a checkout that declared the project and whose file names another one now, also where another checkout still gives the project its place: a worktree, a clone or the main checkout. A person who gives a project a new id by hand says so in the same way, once for the checkouts whose files name the new id by then. A worktree or a clone that takes it later waits again and asks for a word of its own, and the last of them asks whether the project is gone, since no file declares the old id any more. A worktree that is made of the changed checkout meanwhile waits with it, and so does any other checkout of a project that Hive did not know before that one named it. It waits no longer than one that declared the old project names the new one. So a session that gives that file back frees the worktree as well, without a word: it is a new project then, as any new worktree whose file has a new id. The work that is filed under the project itself goes on while one file gives it its place. A checkout is here what it is for a [project](project.md): the nearest folder with a project file at the folder of the work or above it, with git or without. A project that is renamed has not moved, and neither has one below a renamed project. One below a project that moved has moved as well.

The wait ends in one of two ways. The files say again what they said, or the person says that the project moved or that it is gone. The API gives each project that waits so, with the place that it had, what the files say now, the pins in each place and a hash of all this (`project-moves.list`). Where another checkout keeps the place of the project, what the files say now is the place of the project that the changed file names, so the person sees which pins end there. The word is then for the checkouts that name that project, and the kept place of the old one stays as it is. Where several checkouts name several projects, the entry shows them one after the other, one whose place can be confirmed first. Of a checkout that gives no answer, as one on a drive that is away, the entry says so beside its file: that project has its place again once the drive is back. While a drive neither answers nor fails, the list waits for it. The API takes the word of the person with the hash (`project-moves.confirm`), and reads the files again before it does. Where they say something else by then, or could not be read to their end, nothing is confirmed. Hive keeps the new place from then on. A project that is gone is kept no more, and work in its checkout is placed as in any folder without a project file. In a terminal `hive project moves` shows the same, and with `--confirm` it asks the person and sends their word. The two routes stand only while the setting `steer` is on.

The word is the person's alone. Hive refuses one that a process of a session sends, by the check that holds for [the answers of the inbox](needs-you.md) and for its standing rules, and one of which it cannot tell whose it is while a session runs. Four things pass that check:

- a process that left the tree of its session without the variable by which the harness names itself, as one that a timer of the system starts, or one whose starter took the variable away;
- on macOS, a program that the system protects, whose environment it shows to nobody;
- a session that the daemon does not know, as one of a harness without its hooks;
- a program that writes the file of the home itself, which belongs to the user that a session runs as.

So Hive stops a session that edits its project file in the course of its work, and one that sends the word itself. It does not stop a program that sets out to leave its session.

**With several worktrees of one repository** the place is held for the project and not for each folder, and the file of the main checkout says which it is, as it does for [the project tree](project.md#the-project-tree). Hive reads that file with the first worktree, also where no session ever started in the main checkout. So a worktree whose file names another parent, or none, moves nothing. Where the file of the main checkout names another place, the project has moved, also while a worktree still says what all of them said. A home may keep a place that a worktree alone gave, from before Hive read the main checkout as well. The project then waits like any other that moved, and the person sees both places. Between two clones nothing decides, so the project has its place as long as one of them still gives it. Two clones that disagreed since Hive first read them have none yet, and a session that has its file agree with the other one gives the project its first place, without a word of the person. A checkout that has a new id when Hive first reads it is one of a new project: its work is placed without the pins of the old one, and nothing waits. That holds for a copy of the files in another folder and for a new worktree, as one of a branch whose file has the new id, unless Hive knows that id only by a checkout that waits because it names it. It holds too for a checkout whose folder was gone at a start of the daemon or at the last scan before it and that comes back with a new id, since that start forgot it.

There are more limits. A project whose parent no file declares has no place yet, so Hive keeps none for it: a session that takes the parent out of the file then ends the wait for that parent, and nothing is said. A project file that comes in a folder below another project's makes a project of its own there, and work that starts in that folder is placed as of that one. A project file elsewhere that Hive reads does the same by a `[[workspace]]`: with one that names a folder in the checkout, and with one that names the checkout itself where the folder of that file comes before it in the order of their paths. Later work there is then filed under that other project, without the pins, and nothing waits. A listing in the home goes before both. And the kept place holds the decisions of shadow mode alone so far. A worker and a launch are not asked by it yet, and after a restart of the daemon the budgets of a project that this one left hold its work no more.

## Constraints the rules cannot override

| Constraint | Effect |
|---|---|
| **cache affinity** | a warm session is not moved to another model or account unless the gain outweighs the rewrite. The tier binds at start and at [rotation](rotation.md). A part that a rotation keeps from the generation before says so in the reason |
| **account order** | the first account in the person's [order](account.md#the-order) that has headroom and a profile on the node. A move between two subscription accounts of one provider is [asked first](account.md#between-subscriptions), unless the person set otherwise. If the order is used up, the run waits for a reset or raises a [needs-you item](needs-you.md) |
| **capabilities** | a role that needs a capability (a blocking hook, a permission callback) is placed only on a harness that has it. Where only one harness has what the role needs, this constraint chose the harness |
| **node** | the workspace, the harness, the profile and any [route](node-and-landscape.md) the work needs must exist on the node. Of the nodes where they do, the one that runs the fewest sessions is taken, and of two with the same load the one whose id comes first, so the choice does not depend on the order in which the nodes are listed. This constraint then chose the node |
| **accounts allowed** | the accounts that the file of the [project](project.md) allows, and that of each project above it, up to the nearest sealed one. No placement names another account, and a sealed project that lists none may use none. [Which account takes the work](#which-account-takes-the-work) says what holds for an account that is not known |
| **budget** | what is left of each [budget](cost.md) that holds the work, less what it holds for work that was placed and has not spent yet: those of the run and of the runs above it, those of the day of the project and of the projects above it, and those of the day of the account that the placement names, and of no other account. Where one is reached, the work is refused, also where no harness has a dial of its tier. Else the least that is left binds: a tier that costs more is lowered, and the work is refused where no tier fits. A tier whose model has no price costs what the dearest model of its family does, and a refusal says whose price that is. Where nobody knows a price of that family it costs more than every budget: the answer says then that the price is missing, since no higher cap would help |
| **pin** | a budget never lowers the tier that a pin gave. The work is refused, and the refusal names the pin beside the budget, since the person changes one of the two. A retry on the ladder of a pin is refused by the budget alone, as every retry is, since a lower tier would only fail again |

### Which account takes the work

A launch goes to the first account of the person's order that the project may use, that has headroom and a profile, and whose budget takes the work. An account whose budget takes the work no more is left out, and the next one is asked, so the budget of an account refuses the work only where no account is left. A tier that the first account can take only lowered is lowered there, and the work does not move on for it.

A rotation keeps its account where the cache of the session before is warm and the budgets of that account leave the tier that it ran at. A session that the cache keeps goes on with the model that it ran on, so the price of that model has to fit in each budget, and not the one of the model that its tier has now. Where a budget has to lower the work to the tier of the cache, both have to fit. Where they do not, or the project may no longer use the account, the cache is lost, the rotation takes its account as a launch does, and the answer names the budget that lost it. A worker inside a session runs on the account of that session alone, and is refused with it.

Where a list or a seal restricts the accounts, one that is not known is not used either. A launch with no account listed is refused, and a rotation does not keep an account that no source has reported. A worker whose session has not reported its account is placed, since a refusal would stop work before the account can be known, and the person is told that the list could not be asked.

A project's file that does not read has lost its list and its seal, and that is never taken for "every account". Where the file read before, the last definition that it gave holds. Where it never did, and so it is for the file of each project above, a launch and a rotation are refused with words that name the file, also where a seal stands between, since the budgets above a seal hold the work too. A worker is placed on the account that its session runs on already, and the person is told which file it is. The lists and the seals of the projects below that file hold it all the same: a list only tightens, so an account that one of them rules out stays ruled out, whatever the file above says. No list above the file holds the worker: the file may seal its project, and nobody can read whether it does. The caps above it do, since a cap crosses every seal. Where another checkout of the same project reads, all that it says holds, and so does what stands above it, since a [checkout alone](project.md#sketch) leaves no list aside.

No account is passed over in silence. The answer names each one that was left out, with the budget that did it, or that the project may not use it, or that it is used up and when it resets, and the budget that lowered a tier. A refusal names a budget that binds: with that one out of the way the work would be placed, or that one refuses it with no other beside it. Where the accounts that are left are used up, it says when the first of them resets.

What a budget [holds](cost.md#what-it-is) for work that has not spent yet is gone in a while, so it counts for less than what is spent. It lowers a tier, and a launch goes on to the next account for it, and the answer says of each that it was the hold alone. It moves no rotation off a warm cache, and it refuses nothing for good: work that would be placed were nothing held is asked for again, and the answer says since when the money is held, and how long that lasts at the most. Any other refusal is the one that the work would get with nothing held.

## Tiers

The [tiers](model-and-effort.md) have no order of their own, since the mapping of a tier to a model is configuration. Which of two tiers costs less is the router's to know. On each harness a tier costs what one million output tokens of the model of its dial cost at the time of the decision, by the row of the [price table](cost.md) that prices them with no condition and no threshold, and nothing else counts. Two dials of one model cost the same, and a change of price takes effect on its date.

A budget that the routed tier would exceed lowers it, on the same harness, to the dearest tier that costs less and fits the budget, and of two that cost the same to the first in the order `deep`, `standard`, `fast`, `bulk`. Nothing is lowered to `max`. A model that the table does not price costs more than any price, so it is never the tier that a budget lowers to.

## Escalation

Cheaper first is safe only with a check behind it. A rule can name a ladder:

1. run at the routed tier;
2. verify: tests, a script, a reviewer;
3. on failure, retry at the next rung of the ladder, with the failure attached, and so on for each failure, one rung at a time;
4. on a failure at the last rung, raise a needs-you item.

The router places a retry and is told no more than the tier that failed. Whoever starts the retry, the coordinator or the step of a workflow, attaches the failure to its brief. A retry beyond the budget is not lowered: it raises the item at once, and so does a failure at a tier that the budget had lowered off the ladder, where the item names both tiers.

What is judged is the cost per **completed** task. A cheap attempt that fails and is redone at full price costs more than starting at full price. Hive measures the escalation rate per rule, the retries that its ladder placed over the first tries that it placed, so that rules can be corrected. A [rotation](rotation.md) of a session is neither. The [analyser](analyser.md) turns that rate into proposals for the router's file.

## Three levels of control

| Level | What Hive does | Needs |
|---|---|---|
| **shadow** | computes what it would have chosen for every session it sees, and reports the difference in cost | observing only. This is the first phase |
| **advise** | shows the placement to the person or the coordinator, who applies it, and refuses a worker or a launch where a budget is reached | a hook that can hold a spawn, for the refusal of a worker |
| **enforce** | sets the model and effort at launch, generates each worker's definition with its tier, and rewrites a native spawn through an [interceptor](interceptor.md) | an adapter with launch or blocking hooks |

A session's record holds the chosen placement where the level is enforce, and else what its start and the reports on it observed. A resumed session that names a placement replaces it. A decision at shadow or advise never enters the record, and neither does the decision for a worker that the session of another agent hosts: it is for the worker alone, and the record of its host stays as it was.

Shadow mode comes first on purpose. It shows whether the rules are right before they change anything.

The table `[router]` of the installation's [file of rules](interceptor.md) says the level, and without it the level is shadow. At `advise` and at `enforce` the daemon answers the router's rule for each worker that a session asks for, where Hive launched that session in a version of its harness that it was tested with. It answers nothing for the workers of any other session, and they start as they were asked for, whatever the table says. For now write `advise` in a home with several projects. `enforce` rests on Hive knowing the project of each piece of work, and one that moved or lost its file can still be counted in the wrong one. At `advise` the budgets count by the same projects, so a cap may lack work that was counted elsewhere.

**A launch that the person asks for** names no model, so the router places it at every level, with the routes of its project and its role, in a folder that the project's files declare on the node. The person may name the folder and the tier. A tier that they name stands above every rule and every pin, and a budget lowers it as it lowers that of a rule.

- **In shadow** the routes alone choose. No money is held, and the decision is recorded once the session has started, as that of every other session is. No budget is asked in shadow, neither before a launch nor before a worker, so a cap would be without effect and nobody would say so. A launch that a budget holds is therefore refused, with the two lines for the file of rules that switch the router on, at the level `advise`.
- **At `enforce`** a budget lowers the tier or refuses the launch, as it does a worker.
- **At `advise`** a budget lowers the tier too, and one that is reached refuses the launch. So does one whose rest is all held for other work, since the session could spend nothing, and the launch can be asked for again once that work has spent it or ended. Where another has too little left for any tier, the routes alone choose. The words with the launch say that a worker of the session is stopped by a reached budget alone.

At `advise` and at `enforce` the decision is recorded with the launch, and the price of the session is [held](cost.md#what-it-is) from that moment until its first request, its end or the end of the hold's time. So of two launches at once only one takes the last of a budget. What is held is kept in memory, so a daemon that starts again holds nothing for what it launched before. A refusal says which budget it is, what was spent of it and what helps. A budget that refuses a launch is recorded as one that refuses a worker is, without the run that the launch would have opened. A cap that a launch gives the run that it opens is written beside the start of that run. It holds the launch already, and the words name it where it is what refuses.

At every level a launch is refused that nobody can judge: where its files make it [wait](#rules-across-the-tree) or do not read, where no file declares a folder for its project on the node or several do and none is named, and where the files were not read in time. One declared folder that is not there now is none to start in, and no other is taken for it. So is a launch refused while the daemon runs without the person's file of rules, since that file was refused when it started: the file may set the level, and nobody knows which. The words name the file that is to be mended, and nothing is placed by a guess.

Where a budget holds a launch, the daemon needs to know where the runs of the day work, since a file there may name a project above. While it still reads that, the launch is refused and can be asked for again in some seconds. At `enforce` a launch into a run waits so too where no budget is known to hold it, since a file that is still being read may give that run one. The words name the project whose folder is being read and not the folder, since they are the answer to a command, and a run of its own where that waits for nothing. At `advise` such a launch goes and says that a folder is still being read. A place whose folder nobody knows, since its path holds a value of the vault, holds up no launch, though its budgets may lack what was spent there. The words with the launch say so, and what helps: a session that works in that folder again, or work in a folder without such a value in its path. They never say the value.

A run above the one that a launch joins may have a cap that a file of its own project gives it. Where the daemon has read no file of that project, it looks in the folder of that run again before it places the launch, since the folder may be there by now, or have its file. Where it still finds none, nobody knows whether there is a cap, so at `enforce` the launch is refused. The words name the project and the folder, and what helps: a file there that declares the project, or a launch into a run of its own. That folder may be on another machine, whose files the daemon does not read, or nobody may know it, and the words say that instead. Where the path of that folder holds a value of the vault, the launch goes and says so, as beside a run that works in such a folder. At `advise` the launch goes and says that it was not held to such a cap. So it does in shadow, where the daemon does not look.

While no account is listed, the session starts on the person's own profile. Nobody knows which account that is, so no budget of an account can hold a launch yet. At `enforce` a launch is therefore refused where a budget stands on an account, and so is one into a run above which stands a run that the log does not hold, which may have a budget. The words say what helps. At `advise` such a launch goes, and its decision names the budget among those that nobody could weigh. What a launch is not held to, for this reason or for one above, is said in words with it, to whoever launched it. So is it at every level where no budget holds the session at all, since nothing stops then what it spends. The answer of the API has no place for these words yet, so for now the daemon says them in its log. While the vault [cannot be asked](sanitizer.md#rules), nobody can say whether a value of it stands in what is said with a launch, so fixed words stand there: which kind of reason it is, and that `hive secrets check` says why the vault does not answer. Hive starts none on another account yet, so a launch that the order of the accounts places on one is refused, and says so.

### Shadow mode

Hive decides each session that it sees once, when it takes the start of the session, from what is known then, as the router decides a launch before it starts: the project of its run, the role of its agent, and the harness, the node and the workspace that the session was found with. The decision is a `placement.decided` at the level `shadow`, at the time of the start. It names the source of its tier and no other, since the router chose nothing else of a session that it found, and it changes nothing in any session: the record of a session never takes a decision in shadow. The next session of a rotation is a new session, with a decision of its own. A resume in place is the same session and gets none, so a placement that a resume names is the business of the record of the session alone. A worker that a harness starts inside the session of another agent, as Claude Code starts its native workers, has no session of its own, and Hive decides it once all the same, when it takes the start of the worker, from the facts of the session that hosts it and the name that the harness reported for the worker: so there is one decision per session, and one per worker hosted in a session. The decision of such a worker is a `placement.decided` of the session that hosts it whose agent is the worker, and the route of the router gives it beside the session's own. Its requests count in the session of its host and are priced at the worker's own decision, and the requests of the host's own agent at the host's. A request of a worker that has no decision is priced at no decided model, so that the saving leaves it out. Where the rules give a tier that has no dial on the harness of the session, the router decides nothing for it, and the session counts with those that have no decision until the policy changes or the daemon starts again. So does a session that has no policy, as one of a project that the tree does not hold, until the files change. The first decision of a session or of a worker stands, by its time and then by its id, and a session or a worker decided twice in shadow is a fault: the ledger counts them, the tests read the count, and the daemon says the count in its log each time it rises above what it last said.

The daemon writes the decisions, in a pass of its own that it runs after it answered the hook that started a session or a worker. A pass decides every session and worker that came to wait since the pass before, so a hook never waits for the router, one pass decides what many hooks started when they come fast, and what a pass costs does not grow with the log. A start is kept before its decision, so a daemon that stops between the two leaves the session undecided until it starts again. At its start the daemon decides once over the whole log, which decides the sessions that ran while it did not. The policy of a session is the one that the files of the registry give its project as they stand when the pass runs, with the router file of the checkout of its workspace as its own: the daemon asks the registry for the checkout of each workspace once, before it decides the first session there, so a session that the start decides after a restart is decided by the files of its checkout, as one decided at its hook is. The log leaves a value of the vault out of the path of a folder, so after a restart a session in such a folder waits until a hook names that folder, and the pass after that hook decides it. The sessions that the router refused, and those that had no policy, are kept in memory and asked again after a restart or when the files change. A session whose launch would wait, since nobody knows which rules hold for it ([Rules across the tree](#rules-across-the-tree)), is shown with the reason and the file to mend, and `hive router` says how many sessions wait for it.

A session that the person started by hand has no plan, so nothing names the kind of its work, and no model is asked to label it. One fact of its start says it: the name that the harness gives a worker that it started natively, such as `Explore` or `Code Reviewer`, which the [agent](agent.md) keeps as the kind of worker that the harness reported. It decides such a worker by that name, whether the harness gives the worker a session of its own or hosts it in the session of another agent, as above. The router takes that name as the kind of the request, each capital letter made small and each space made `-`, so `Code Reviewer` is the kind `code-reviewer`. A name that is no name after that, such as one with a letter outside ASCII, gives no kind. Every other session, the person's own session in a terminal among them, has no kind: its kind is unknown, and no rule on a kind matches it.

## Where enforcement actually happens

- **A session Hive launches**: flags and environment at start. Hive sets effort in one place and removes any machine-wide setting that would override it.
- **An in-session worker**: the worker's definition file is generated from the [role](agent.md) with the routed tier. Where the coordinator names a model or an effort itself, a hook rewrites the spawn, since both win over the definition.
  - **What a call can name.** The call of a spawn names a model by a short name, such as `opus`, and an effort. Which model a short name gives is a fact of the harness: it changes with the version, and where the agent that spawns runs on a model of the same family, the worker runs on that one, also where it is older. The adapter says it for each tested version (`crates/hive-claude/src/versions/worker.rs`), and says nothing of a name of the family of that agent where the agent is known by a short name alone, since nobody knows then which version it runs on. So a call names the model of a tier only by a short name that gives that model, and the decision is recorded at `enforce` only then. In every other case the placement is advised, the worker starts on the model that it was asked for, and the coordinator reads why the tier is not applied. A definition that Hive wrote names its model by the full id, so it is the exact way: the call then names neither, and the definition stands.
  - **What ran** may still be another model: an organisation may not allow the newest one, and the harness steps to another where one cannot answer. The harness says the model that ran in the result of the call.
  - **A worker on a model that no rule chose** is weighed at the level enforce as a tier is: the price of the model that it starts on has to fit in each budget. A short name is weighed as the model that it gives. Where the call names no model, the worker starts on the one that the definition of its type names, or on the one of its agent where that names none. Hive reads the definitions where a budget holds the work, in the order of the harness: the ones of an organisation, beside its managed settings, then the folder `.claude/agents` of the folder that the session runs in and of each folder above it in the checkout, and then the one of the person. A file or a folder of them that does not read may define any type, and the next place may name a cheaper model than the one that runs. So nobody knows then which model a type has that no nearer place defines, and the daemon says how many there are. One of a plugin or of the command line is not read, so the model of a worker of such a type is not known, and the worker is refused. Where a call names a model by a short name and nobody can say which one that gives, as for a name of the family of an agent that is known by a short name alone, the worker is weighed at the price of the dearest model that a call by that name starts today, and the coordinator reads which that is. What the worker then spends is counted by the model that its requests name, and [estimated](cost.md) where that model has no price. A model by its id that has no price is weighed by its family too. The worker is refused for a missing price only where nobody knows even the family, or no model of it has a price, and the coordinator reads the reason and what lets a worker through. The log holds nothing of such a refusal yet, since what it says of a missing price is of the model of the tier. A fork goes on with the conversation of its agent and runs on the model of that agent whatever its call names, so its placement is advised at each level and it is weighed at the price of that model. The harness reads the name of a type without its case, its blanks, its dashes and its underscores, and letters of full width as those of ASCII, by what its release 2.1.332 does. So `Fork` is a fork, and Hive reads it so. Where the type of a call is no name that reads, as half of a character, nobody can say which worker the call starts. Its placement is then only advised as well, and the coordinator reads why.
  - **A rule of the person on a model** is asked after the router, and reads the call as that one left it. At `enforce` the call names the model of the tier then, so a rule that denies that model refuses the worker, nothing is held for it, and the log holds no placement. Where the call names no model and stays as it is, the rule reads the model that the worker starts on, as far as anybody knows it (the [interceptor](interceptor.md)).
  - **In a version of the harness that Hive was not tested with** nothing is asked at all: Hive observes such a session and steers nothing in it. So no rule and no budget holds a worker there, also where a budget is reached. The daemon says so of each session that it launched in such a version, once, at the first hook that finds the router at the level advise or enforce.
  - **What nobody could ask** is no reason to stop a worker: where a file of its project does not read or disagrees with another one, or nobody knows the account of its session or a run above it, it starts, held to the rest. The decision records which of these it was, and the coordinator reads what the worker was not held to, also beside a call that was rewritten. A daemon that has just started still reads the places of the other runs: until it has, the router judges a worker by what it knows, and the coordinator reads that the budgets may lack what was spent there. A place with a value of the vault in its path is read once a hook has named it.
  - **A worker that nobody could judge** is another matter, since it may start past a reached budget: the log does not hold its session yet, what was spent does not read, or the files were not read, or the rules gave no answer, in the time that the call has. So it is where nobody can say which files hold the work: the log does not hold the folder of the session, or that folder is gone and nothing says what held it, or a value of the vault stands in its path, which the log leaves out, and no hook has named the folder since the daemon started, or the vault does not hold that value any more. A new session in that folder helps there, since the log takes its folder anew, and the reason says so. And so it is where the id of the agent that makes the call cannot be read, since nobody knows whose call it is then. At `enforce` such a call is refused, and nothing is started or held. The coordinator reads why, and that the same call may be made again in some seconds. By then a slow file is read and the log holds the session, so the second try is judged. At `advise` the worker starts, the coordinator reads that nothing holds it, and what it is about to spend is held in the budgets where the daemon can say it, so that the next one finds less left. In a session that the person started by hand none of this is asked.
  - **A worker that the router has no tier for**, as where its harness has no model of it, starts as it was asked for, and the coordinator reads why. Each budget holds it all the same, and so do the accounts that the project allows.
  - **A worker of a project whose files make a launch wait** ([Rules across the tree](#rules-across-the-tree)) waits as well: a file of routes in reach never loaded, its own checkout leaves its project unknown, also where the session took the project file away, no file declares the parent, or the project files disagree and no way can be taken. At `enforce` it is refused with the reason, which names the file or the parent, and the same call starts it once that is mended. At `advise` the coordinator reads the same and the worker starts, and so does a fork at both. A budget that is reached and the accounts are asked before that. A run that is filed under no project, as one that began while the project file of its checkout did not load or disagreed with another one, is filed for good. A session can write any project into that file, and into the one of the main checkout of its worktree, so its worker waits as its launch does, whatever the files say by then, and a new session there goes on. The daemon does not ask yet for a worker, nor for a launch that Hive makes, by the place that the home keeps of the project. So work of a session that takes the parent out of the only project file of its project goes past the pins of the projects above, and so does work elsewhere of a project whose only file is gone. What the home keeps of the checkouts is asked for a worker in the checkout of its work alone yet: work elsewhere of a project whose checkout is away after a restart is placed by the files that are read, and so is that of a project which no file declares, while `checkouts.json` cannot be read. A call of a script that starts workers goes on, since it names no worker that a route could place, unless a budget is reached.
  - **A reached [budget](cost.md)** refuses the worker, with a reason that the coordinator reads, at the level advise as well, whatever else holds: it is a cap of the person and no choice of the router. The log names the budget and the tier of the refused worker. Of a worker whose routes nobody knows it says that the budget is reached, and holds no event of the refusal, since nobody can say the tier.
  - **A worker of a session on an account that the project does not allow** is refused at the level enforce, since it runs on the account of its session, and at advise the coordinator reads it.
  - **When the coordinator reads an advice.** The harness shows it beside the result of the call, so the worker has started by then. The coordinator applies it to the next worker, or stops this one.
  - **In the harness's auto mode** a call that a hook changed may be refused, since the harness reviewed it before the change. The releases before 2.1.353 refuse it once each time. The coordinator then asks again.
  - **A worker that runs in the cloud**, as a call may ask for by the isolation `remote`, leaves its requests in no transcript of this machine, so no budget counts what it spends. Where a budget holds the work, Hive refuses such a call at the level enforce, and the coordinator reads that the same call without that word asks for a worker here. At the level advise the coordinator reads the same, and the worker starts. Where no budget holds the work nothing is said of it. Nobody can say that the call sets a model and an effort there, so its placement is only advised.
  - **What a session writes in its worktree** takes no limit off. The project file of the main checkout stands beside the one of the worktree, at the folder that the work runs in and at each folder above it. Where the two disagree about the project, its name or what stands above it, each project that one of them gives holds the work, by its caps and its lists, and what the work spends counts towards each. A project that a file named above another one, and names there no more, goes on holding the work until the daemon starts again, and the daemon says so on its standard error. Where the folder of the work leads to another machine, as by a link that a session put in its place, the daemon asks nothing of that machine ([Project](project.md)), and the main checkout holds the work as where the folder is gone.
  - **After a start of the daemon** it reads the project files of each checkout whose work may count in a budget, as it begins to serve. A worker that is called before that reading ends is weighed by what is known by then, so the work of a checkout that is not read yet may be missing in the budget of a project above it. Of a checkout that stands no more nobody knows what is above its project, so the work of the day there may be missing in the budget of a project above it. The worker that such a budget holds starts, held to the rest, and the coordinator reads which project that is, where no file that Hive has read gives that project.
  - **The other ways by which a worker starts** make no call that names a type or a model, and the router places none of them. A call of `Workflow` starts as many workers as its script asks for: a reached budget refuses it as it refuses a spawn, and so does an account that the project does not allow, by the level as for a spawn. In every other case it goes on as it is, and where nobody could ask what holds the work of its session, the coordinator reads that. A skill that runs in a worker of its own starts it with no call of a spawn, and a message wakes a worker that had finished, on the model that it ran on. Neither is held back: what they spend counts in each budget by their requests, and a budget that they reach refuses the next spawn.
- **A session the person started by hand**: nothing is changed. The router reports.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| per-session and per-worker model and effort settings in each harness | one policy that sets them, with reasons |
| a harness's plan-on-a-big-model mode, advisor pairings, vendor guidance | rules that apply them where they fit, and the measurement to check |
| routing proxies that choose a model per request | routing per session by placement, which keeps the cache |
| provider-side fallback | drift detection when the answering model differs from the one asked for |

## Open questions

- How does the router learn a task's kind and size for a prompt a person typed? Hints in the prompt, the role, the files named, an optional cheap classifier. The proposal: start with role and paths only.
- Should the router ever lower the tier of a running agent? The proposal: only at rotation, and never without a rule.
