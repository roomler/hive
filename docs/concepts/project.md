# Project

> A named body of work that Hive manages: its workspaces, its tracker, its prompts, its policies and its knowledge.

Cluster: where the work lives · Related: [Node and landscape](node-and-landscape.md), [Run](run.md), [Prompt](prompt.md), [Router](router.md), [Knowledge base](knowledge-base.md)

## What it is

A project is the unit everything else is filed under. Runs, cost, knowledge and policies all belong to one project. It is deliberately not the same thing as a repository or a folder:

- One project can span several repositories, for example an application, its deploy repository and its docs. A commit or a pull request names the workspace in whose repository it lies, where its source knows it.
- One repository can be checked out many times. Each checkout is a **workspace**: a node and a path, with the repository it came from. The branch is what is checked out there. A git worktree made for one worker is a workspace too. A project declares its own checkout on each node in its file, and a session that the router places there says so in the reason of its placement.
- A project can have no repository at all, for example a media production that lives in a folder of assets.

A project has at most one **tracker** (GitHub Issues, Jira, or none). A **ticket** from that tracker can be linked to a run, and a ticket event can trigger one. **Tags** are free labels (`critical`, `lang-rust`) that routing rules, cost reports and cockpit filters match on.

## How it fits

```mermaid
flowchart LR
    P["Project"]
    P --> W1["Workspace<br/>laptop · main checkout"]
    P --> W2["Workspace<br/>laptop · worktree for worker 3"]
    P --> W3["Workspace<br/>build box · main checkout"]
    P --> T["Tracker"] --> K["Ticket"]
    P --> PP["Project prompt"]
    P --> PO["Policies<br/>rules · budgets · permissions"]
    P --> KB["Knowledge base entries"]
    R["Run"] --> P
    R -. "linked to" .-> K
    A["Agent"] --> W2
```

- The [router](router.md) reads the project's rules and budgets when it places a session.
- An [agent](agent.md) runs in exactly one workspace. Workers that edit in parallel each get their own worktree, so they cannot collide. A workspace that Hive made for an agent, a worktree of its own or a checkout on a node that the work moved to, says so in the reason of its placement.
- A run that is linked to a ticket can publish its progress there, as a single comment that is edited in place.

## The project tree

Projects form a tree. A project has at most one parent. A parent can be a plain grouping with no workspace of its own: a client, a product, "everything personal". Above all roots sits the **installation**: what belongs to the person and to no single project. A project that gets another parent inherits other settings, so its work waits until the person confirms the move, and sees the pins of both places for that ([A project that moved or is gone](router.md#a-project-that-moved-or-is-gone)).

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    I["INSTALLATION · the person's own<br/>nodes · landscapes · accounts · vault<br/>personal prompt and memory · skill library · price table"]
    I --> S["studio"]
    I --> K["clients"]
    S --> S1["studio/app"]
    S --> S2["studio/site"]
    S --> S3["studio/films"]
    K --> C["clients/acme<br/>SEALED"]
    C --> C1["clients/acme/shop-backend"]
    C --> C2["clients/acme/shop-web"]
    K --> D["clients/borealis<br/>SEALED"]
```

Two things travel along the tree, in opposite directions.

**Settings go down.** A project starts from what its parent says. There are two kinds of setting, and they behave differently:

| Kind | Examples | A child may |
|---|---|---|
| **default** | the swarm to use, a tier per role, the roles and workflows on offer, connectors, skills, most [templates](template.md) | replace it. The nearest definition wins |
| **limit** | a pin, a budget, the accounts allowed, the landscapes allowed, a permission rule that says "always ask", the [sanitizer](sanitizer.md)'s patterns | only tighten it |

A pin set at the top holds all the way down. A child's budget is spent inside its parent's.

A child that writes a wider limit widens nothing, since every limit above it holds as well. So that nobody believes that it counts, `hive check` says it as an error, `wider_limit`, at the value and with the nearest file above that allows less: a budget that is higher than one above, and a landscape or a handle that a list above does not allow. The file loads all the same, and its other values count. A list of accounts is not judged so, since an account has several tags and has to be on each list.

**Numbers go up.** Cost, runs and open needs-you items add up toward the root. `hive cost --project studio` is the sum over everything below `studio`.

The same tree is what a person narrows a view by. Every tab of the cockpit and every command takes one or more projects, and a parent stands for everything below it. See [Cockpit](cockpit.md#narrowing-to-projects).

### Sealed projects

A project can be **sealed**. Then content does not cross its edge, in either direction:

- knowledge and memory inside are not found from outside, and a session inside does not search outside;
- the [analyser](analyser.md) compares runs only within the seal;
- the accounts, landscapes and secret handles it may use are listed in its own file. It inherits none from above;
- nothing inside is promoted upward without the person.

A list above a seal reaches nothing below it: it grants nothing there, and it tightens nothing. A budget is no such list. It crosses every seal, so a sealed project spends of what the projects above it may spend. A sealed project whose file has no list of accounts, of landscapes or of handles may use none of them, and what lies below it uses what its file lists.

Of a project with several files, one that says `sealed` is enough to seal it. The lists of handles and landscapes above it are left aside only where the file in your home says so. A session that seals the project in the file of its own checkout is therefore given no handle and no landscape more. The lists of accounts above it are left aside where every loaded file of the project seals it, also where only repositories do. Where the files leave open what stands above a project, where the file of one of its checkouts or a kept file above it did not load, or where no file declares it, no handle is given to its work.

An empty list of accounts, of landscapes or of handles is refused in a file that does not seal the project, as [the notes on the file](#sketch) say. An empty list of roles, workflows, templates, connectors or skills among the defaults reads as no list: a child that shall have fewer than its parent lists the ones that it keeps, and an empty list does not switch the parent's off.

A project that only a repository declares hands no default to the projects below it that your home keeps, and none from above it.

A handle of the [vault](vault.md) has to pass twice: the lists of the project files let it through, and the scope that the person gave the handle names the project or, where a seal stands above it, one between the two. Without a seal, a scope of any project above it or of every project lets it through too.

**A repository claims, and the person accepts.** Whoever writes a repository writes its project file, and can name any project of yours as its parent, or copy the id of one. So for handles, landscapes and content such a file may take away and never add. Until your home keeps a project and every project above it, its work is given none of them, by nobody's word, and no search leaves it or reaches it. The home keeps a project by a file under `~/.hive/projects/` that holds its id and names the folder of each checkout in a `[[workspace]]`. The lists of accounts are the exception: a repository that seals itself still leaves those above it aside.

**The folder says whose the work is.** Of all folders that your home lists, for whatever project, the deepest one at or above the folder in which the work runs decides, and only its project works there. So `/home/you/clients` may be listed for `clients` and `/home/you/clients/acme` within it for the sealed `acme`, and work in the second is never that of `clients`, whatever a project file there says. A project below `clients` that shall work somewhere has that folder listed for itself. Work in a folder that no listing covers, or that two projects list, is given nothing. List a whole path, the one to which its links lead: a listing with `~`, by a relative path, by a link or with a `node` does not count here. A worktree beside its checkout needs a line of its own for now.

**A transcript in a folder that gives no answer.** A drive or a share can be away while a transcript names a folder on it. Where the daemon has read that folder since it started, what the folder said last counts. Where it has not, nobody knows whose the work is, and Hive does not guess: the project of a session is never changed afterwards. The transcript is left as it is and read once the folder answers. So are those of its workers, as each names the folder of its own and the first one that is read says whose the session is. The others are read meanwhile. Where the system gives an error instead, as for a share that timed out, nothing more is waited for: the session is filed at once by the folder as the transcript names it, and where a link leads there, by the path of the link. Of a folder that answers, what the daemon read within the last minute counts as what stands there.

**A session in a folder that gives no answer.** So it is with a session that starts there. It goes on as ever, and each of its hooks is answered. The daemon keeps what comes of it and files it once the folder answers, also after a restart. Until then no list shows the session. The daemon says in its log that it waits, and `hive status`, `hive doctor` and `GET /v1/installation` tell how many wait, for which folder and since when. It runs all the same. So [what only the person may send](needs-you.md#whose-an-answer-is) is refused while Hive does not know its process, until an hour after its last hook. That is later only where the clock of the machine was ahead as the hook came, or where the file of the session does not read now, which counts until it does. The refusal names the folder as the log would, with no value of the vault in it. One session keeps 64 MiB at most and all that wait 256 MiB, and what has no room is lost and counted.

It is so too where the folder itself answers and something above it does not: the checkout that holds it, a project file there, or the main checkout of a worktree. The project of the session comes from all of these, so it waits for them. A session in a folder that was just cloned, or in a worktree that was just added, is filed by what stands there as it begins. A checkout that was gone and is back is read again before its first session is filed, by the next look of the daemon at its files. That takes a few seconds, and longer where that look stands still at another drive that gives no answer. No look comes any more once one of them failed inside the daemon, which its log says. Then the session waits until the daemon starts again, and for a day at most. Only a folder that some other project file names holds up nobody: while it gives no answer, it counts as it was known last, and where the daemon never knew it, by its path as the file spells it. So where a link on a drive that is away leads to a folder that is there, and the daemon never knew where the link leads, a session in that folder is filed as if no file named the link.

**Where the disk answers that nothing is there, the wait has an end.** A link can lead to a drive that is out, or to a folder that is gone for good, and the disk does not tell the two apart. So it is with an error of the device, as a broken disk gives it for the folder, and with everything else for which a session waits while the drive itself does answer. Such a session waits for a day from its first hook, or until it has kept as much as one session may, or all that wait as much as all of them may. A drive that falls silent after such an answer is waited for again until it answers. When the wait is over the session is filed without a project, also where a checkout around its folder has one, nothing of it is lost for this, and the daemon says so once in its log.

While a project file in your home never loaded, the folders in it are not known, and one of them may be the deepest. So the work of every project is given nothing until you mend that file, and the refusal names it. A file that loaded once keeps its last word.

Totals still add up across a seal. Content does not. The reference of a body counts as content, although the log holds it and not the words: it is made from the text alone, so the same text has the same reference in every project. Whoever sees a reference from behind a seal learns that both sides hold the same words, and can guess a short text by trying. So a reference does not leave its seal, in a search, a comparison or an export, and an export that leaves one out says so. The person's own cockpit shows it.

Client work is what this is for. What an agent learned in one client's repository must not surface in another client's session. The person's own instruction file and personal memory still apply inside a seal, which is one more reason to keep project facts out of them.

### A child project, or a run?

A project is long-lived and has rules. A run has a goal and ends. An eighteen-phase programme is a run that starts further runs. It is not a project. A new project is warranted when the work has its own budget, its own accounts, its own boundary or its own people.

A run belongs to one project. Work that needs two sibling projects runs in their common parent.

## What is shared across projects

Some things belong to the installation and to no project. A project uses them, within what its own file allows.

| Thing | Defined | A project |
|---|---|---|
| [nodes, landscapes and routes](node-and-landscape.md) | once, under `~/.hive/` | names the landscapes it may use |
| [accounts](account.md) and their order | once, under `~/.hive/` | narrows the list by tag |
| the [vault](vault.md) and its handles | once per backend | is granted handles by name |
| [connectors](mcp-and-connector.md) | once per external system | switches on the ones it needs |
| roles, swarms, workflows, [templates](template.md) and [skills](skill.md) | shipped with Hive, in a personal library, and in each project | uses the nearest definition |
| the [knowledge base](knowledge-base.md) | one index for the installation | owns its entries, and searches its own tree |
| the personal [prompt](prompt.md) and memory | once | receives them in every session |

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| git repositories and worktrees; harness flags that create a worktree per session | the workspace registry: which checkouts exist on which node, and which agent holds each |
| the harness's own project file (`CLAUDE.md`, `AGENTS.md`) | nothing. It stays where it is and remains the project prompt |
| a harness that finds instruction files by walking up the folders | the same inheritance for projects that are not nested folders, and for settings that are not prompts |
| the tracker's API, CLI or MCP server | the link between a ticket and a run, a trigger on ticket events, progress published back |

## Sketch

Definitions are files, so they are versioned and reviewable. A project that may not carry Hive files in its repository (client work) keeps the same files in a folder of its own under `~/.hive/projects/`, whose path below that folder is the project's path in the tree: `~/.hive/projects/clients/acme/` holds what a `.hive/` folder holds, for the project `acme` below `clients`. A grouping has no repository, so its folder is always there.

The `id` is the project's id, which stays when the project is renamed or moved. Hive never writes it into the file: `hive check` gives a fresh id to write for a file without one. Every checkout of a repository holds its `.hive/project.toml`, and checkouts whose files give one id, one name and one parent are one project: each checkout is a workspace of it, and it is sealed where any of them says so. A folder of the home may keep the project of a repository too, with the same id at the same path. Then its file and those of the checkouts are the files of one project, and what any of them seals or limits holds.

Two project files can disagree: they give one id two names or two parents, or one path two ids, or they lie in the home and in a repository and declare one project. A branch that renames its project does this, and a session can write anything into the file of its own worktree. The project is not lost for that. Of two files that disagree, the first of these says which one goes before the other:

1. The file that the home keeps goes first.
2. The file of a main checkout goes before the files of its own worktrees, also where another file goes before it or nothing decides about it. A repository inside of a main checkout, as a submodule, is a checkout of its own. So the submodule in a worktree does not give way to the one in the main checkout: where a branch renames the project of a submodule, nothing decides between the two files, and that project is left out until they agree.
3. The file of a folder that the person listed goes before the file of a folder that Hive only found, as the one in which a session started. The person lists a folder with a `[[workspace]]` that names no `node`, in a project file that the home keeps. That counts for the project of that file and for those below it, and for no other project. It counts for the folder at that path, and not for one to which a link at that path leads. A `[[workspace]]` in the file of a repository does not count here, since a session could list its own folder.

The listing in the home also decides where the runs of that folder are filed: under the project of the home's file, whatever the file in the folder says, since the home is the word of the person. So a folder that the home lists for `clients` files its runs under `clients`, also where the file in it declares `clients/shop`. Where two files of the home list one folder, the runs go to the project whose path comes first. `hive check` gives a warning for a folder that the home lists for one project while the file in it names another. It gives none where the home lists the folder by a link that leads there, though the listing files the runs all the same.

A file stands where no other goes before it. One that gives way is a problem, and it neither seals a project nor gives one a workspace. `hive check` names it with the file that goes before it, says what it gives otherwise, and says where a run in its folder is filed, unless a listing in the home decides that: under the project of the file that stands in its place. That one may have to be looked for further on, since the file that goes before a third one may give way itself. Where it makes no project of the tree, the run is filed under neither. The limits of a file that gives way hold all the same, as below. Without a folder the command loads the home and the repository of the current folder alone, so it says what two repositories disagree about only where both are named: `hive check <folder> <folder>`.

Where nothing decides, as between two clones, neither file stands: the project is left out of the tree with everything below it, and a run in the folder of either is filed under no project of the person, until the files agree or the home lists the folder.

A listing has one limit. A session in a folder that is listed for one project can write the id of another project into the file there, with a place below the first. The other project then stands at that place, unless the home keeps it or the folder is a worktree of its main checkout. The runs in its own folders are filed under it as before, and those in the listed folder under the project for which that is listed. The way out is to put the project file in the listed folder right, or to delete it. To list the folder of the other project as well is no way out, since its runs are then filed under the project of the home's file.

Hive knows a worktree by its file `.git`, or by the one of a folder above it. It does not read one of more than 4 KiB, where git writes one line. What the daemon knew stays while it runs, so a session that takes the file `.git` away changes nothing. A start forgets it: a worktree without that file is then a checkout like any other, or a part of the main checkout where it lies inside of that. In the same way a repository inside of a main checkout whose `.git` went before the start counts as a part of that main checkout. A folder of a main checkout that becomes a repository while the daemon runs keeps the rank of the main checkout until the next start.

The daemon reads the file of a main checkout with the first worktree of it, also where no session ever started there. Where that checkout gives no answer then, or stands on another machine, the file of the worktree is alone, and stands. That reaches the projects below: where the worktree gives the project another name, one below it has no parent, and its runs are filed under none; where it gives the path another id, one below it stands below that false project, and its runs are filed under it as before. Both end once the main checkout is read, as with the next session there, and not before, also where the home lists that folder. A project that the home keeps is spared this.

To rename a project, change the file in the main checkout. Each worktree whose file still has the old name is a problem until it has the new one. Its runs are filed as before, and what its file says of a seal and of workspaces does not count until then.

```toml
# .hive/project.toml
id = "0193a5b2-7c00-7abc-8def-0123456789ab"
name = "shop-backend"
parent = "clients/acme"
tags = ["lang-rust"]

[tracker]
kind = "github"
repo = "acme/shop-backend"
trigger_label = "ready-for-agent"

[[workspace]]
node = "laptop"
path = "C:/dev/shop-backend"

[defaults]
swarm = "feature-delivery"

[limits]
budget_per_run_usd = 40
```

```toml
# ~/.hive/projects/clients/acme/project.toml   (a grouping, and sealed)
id = "0193a5b2-7c00-7abc-8def-0123456789ac"
sealed = true

[limits]
accounts = ["tag:acme"]
landscapes = ["acme"]
handles = ["vault:acme/*"]
budget_per_day_usd = 80
```

The limits of every loaded checkout of a project hold its work, whichever of them it runs in. The file of a checkout tightens what the others say and never loosens it, as a child does: an account has to be on each list, the least cap binds, and the list of a project above is left aside only where each checkout seals the project. So a session that edits the file in its own worktree gains nothing while another checkout is loaded, and a limit that the person raises counts once every loaded checkout has it. A checkout whose file never loaded, as where it was broken before Hive started, may hold such a limit as well. The home keeps which project it declared last, so Hive launches nothing into that project or one below it, in any checkout and at any level of the router, until the file is mended or the checkout is removed. A worker of a running session starts, held to the limits that are known, and the coordinator reads which file is not. A checkout of which the home keeps no project holds nothing. Nor does one that has given no answer since Hive started, as on a drive that is away, hold work in another checkout while another file declares the project, and the parent that it names ([rules across the tree](router.md#rules-across-the-tree)). Where the loaded checkouts give a project another name or another parent, or two projects stand at one path, Hive launches no new work of it until the files agree, at any level of the router, and a worker of a running session is held by what stands above each of them. The same holds where the one that differs is a worktree beside its main checkout. The project then stands where the file of the main checkout says, and the limits of the other file hold as well. The refusal names the file that disagrees, and its words name the other. Where a worktree is the only checkout that is loaded, its file stands alone, so whatever places work at `enforce` loads the main checkout of the repository beside it. The routes are another matter: a request is placed by the [router's file](router.md) of its own checkout, and while the files of two clones disagree by [the lowest tier](router.md#rules-across-the-tree) that a place of the project gives it.

In a folder under `~/.hive/projects/`, the folder gives the name and the parent, and a `name` or a `parent` written in the file must agree with it. Such a file may name an account by its name, which a file in a repository may not: there an account is named by a tag, since a repository file names nobody's accounts.

A file without `accounts`, `landscapes` or `handles` under `[limits]` restricts none of them, unless it seals the project. An empty list would read the same, though it looks as if it allowed nothing. So `accounts = []`, `landscapes = []` and `handles = []` are each an error in a file that does not seal the project, and the file does not load: leave the key out, name what is allowed, or seal the project with `sealed = true` at the top of the file to allow none. In a file that seals the project an empty list stands, and says the same as no list. A Hive that runs goes on by what the file said last. One that starts with a file that does not load knows none of its limits. Hive then launches nothing into the project that the file declared last, or into one below it, in any checkout, until the file is mended or the checkout is removed. A worker of a running session starts, held to the limits that are known. So run `hive check` before a restart, and first mend each file that it names. It says the line and what to write.

The file is named `project.toml`, in lower case. A file whose name differs from that by its case alone, or a folder of that name, declares no project, and the problem names it. While Hive runs it reads the files again. A file that loaded once and no longer does holds by what it last said, and so does one whose folder can no longer be listed, as after a change of rights or while a drive is away: the problem names the folder. Of a file that never loaded nobody knows what it says, so Hive launches nothing in its checkout, nor in another checkout of the project that it declared last. The refusal says what is wrong with the file, with the line and how many problems more it has, and `hive check` shows them all. A definition goes once a listing of its folder no longer has it. A checkout that was deleted is gone, and so is a file under a mount point that is left as an empty folder, since that reads like a folder that was emptied.

A definition file of any kind has bounds, since whoever wrote a repository decides how large its files are, and a session that starts there waits for them. A file holds at most 256 KiB and 8,192 entries, its keys and the items of its lists together. The names above an entry count with it, so a very long name over a long list reaches a bound of its own. The rules of one router file may name so many long patterns that comparing them reaches one too. A file over a bound is refused whole, as `too_large`, and never read in part: the problem names the bound, what the file said last holds on, and a file that never loaded does not hold. Of one file `hive check` says the first 100 problems, and one more, `left_out`, says how many there are beside them.

The definition files of a checkout have a bound together as well. Hive reads at most 512 of them, and no more once those that it read hold 4 MiB or 65,536 entries together. It reads the files of a fixed name first, as `project.toml`, and then those of the folders by their paths, and counts the text of each with one character for the end of a line, so the same files are left out wherever the checkout is read. Each file that is left out is `too_large` too, and counts as one that does not load: the problem names the bound, and what the file said last holds on. The files of `~/.hive/`, those of its projects among them, have no such bound, since they are the person's own. There as in a checkout Hive looks for no more once it met 4,096 files, and in a checkout a link that ends in no file counts as one: a warning names the folder, and none of the files that it did not meet.

A repository is content of somebody else, so a link in it is followed within its checkout alone: Hive learns where a link leads from its text, and asks nothing of a place outside the checkout, also while it looks for the checkout that holds a folder. A folder that the person names on the command line is followed where the system leads, links and all. The checkout that holds a folder is the nearest folder at or above it whose `.hive` holds `project.toml` or leads out of that folder: a folder whose own `.hive` leads out of it is a checkout of its own, whose `.hive` is an error, also where a folder above it is a checkout and the link leads into that one. A folder whose `.hive` goes round a loop of links, or through more than 40 of them, is a checkout too, with the error `unreadable`, since nothing is known of where it leads. The person's own folder is never a checkout, whatever home `HIVE_HOME` names: its `.hive` is the name of the default home, `~/.hive/`, and no repository keeps its definitions there, so Hive looks past that `.hive` while it looks for the checkout, and goes on above. A repository whose checkout is the person's own folder is therefore not checked, and `hive check` says of a folder in it that it lies in no repository. Nor is the folder whose `.hive` is the home that Hive uses, whether that `.hive` is a link or not, since the home is no project. A link that leaves the checkout is an error at the top of `.hive/` and in the folders that a kind of definition reads, under any name. A link whose text is written from the root of the volume is within the checkout where the text begins with the checkout, by its canonical path or as Hive was given it, which may be through a link or by a short name of Windows such as `RUNNER~1`; a text that names the checkout in a third way is taken to leave it. A chain of more than 40 links is an error too, since it may hide where it leads. So is each link past the first 16,384 steps that Hive takes along the links of a checkout together, where each name in the text of a link is a step: 512 links with 30 names each come to no more, and yet a few links may name the same folders some thousand times over. The files of a fixed name take their steps first. The links of `~/.hive/` are the person's own, and are followed wherever they lead.

A checkout may lie inside another repository, which then holds its folder, so a pull of that repository may put a link in the place of the folder or of one above it. Hive walks the way to each checkout that it knows, one name at a time, before it reads there again, and it follows no link that lies in a repository, not to a place on this node either. While such a link is there the checkout is gone, as one that was deleted, and Hive reads it again once a folder stands there. `hive check` names the link and the repository where a folder that it is given is reached through one. A folder lies in a repository where it or a folder above it holds `.git`, `.hg`, `.jj` or `.svn`. The person's own folder is no repository for this, also where they keep it under version control. Every other link on the way is the person's, as where they moved a folder and left a link in its place, and Hive follows it wherever it leads, to another drive or to a share too. Where such a link lies on a share, Windows follows it or refuses to, and Hive does not see whether a repository holds the folder to which it leads. That the letter of a drive names a share Hive does not see either: it follows a link there by its text, as on a drive of this node.

A file of a repository holds paths as text too, and the same rule holds for them: no text in a file makes the daemon contact another machine. A path that a file names is asked of the file system only where it lies on this node, or on the share or the machine on which that file itself lies. On Windows this node is a drive, or a distribution of WSL: a share is asked for only beside a file that lies on that same share, and never the path of a device, or one with a name that Windows reads in two ways, as one that ends in a blank. On macOS and Linux, and in a distribution of WSL, it is every path but one below a folder where the system mounts a machine by its name, as `/net`, or below one that the kernel reads in a way of its own, as `/proc`. Hive reads the path first and asks afterwards, one name at a time from the top, and reads each link on the way as one more path that a file names. A path that is not asked for is compared by its spelling, as a folder that is gone is. So it goes for the files with which git leads from a worktree to its repository, `.git` and `commondir`: where they name a repository on another machine, Hive records the workspace with no checkout and no repository. So a worktree on a drive has none while its repository lies on a share, and neither has one whose repository lies on another share than its own. A folder below a name that Windows reads in two ways has no checkout and no repository either, also in a distribution of WSL that Windows asks for: its own could be read as another folder, and one that lies further up is not its own. And so it goes for the path of a `[[workspace]]`, for the configuration directory of a profile in the [accounts file](account.md#sketch), which is judged beside the home and beside the person's own folder, and for the folder of a session that Hive reads from its [transcript](session.md#the-import). The folder that a session on this node reports itself is asked for as it is, since its program works there already. And one file is the person's word: the list of the folders whose transcripts Hive reads, in the home, may name a folder on a share, which is opened as it stands. Three limits stay, since a text does not show them. A drive that the person mapped from a share, a folder where they mounted one and a map of their own for an automounter are read as folders of this node. A folder that a program replaces by a link in the moment between the look and the question is followed. And Windows does not read the links of a distribution of WSL, so below one a link is followed.

A `[[workspace]]` whose `path` Hive may not ask for by its text is a warning of `hive check`, `elsewhere`, at the line of the path. Hive knows a session there by the spelling of its folder alone, and the rest of the file stands.

## Open questions

- A project with several repositories: one workspace per repository, or a named set that is checked out together?
- Should worktrees for workers be created by Hive or left to the harness's own worktree flag? The harness flag is less code. Hive's own gives one naming scheme across harnesses.
- May a project have two parents? The proposal is no. The tree carries inheritance, and tags carry everything that cuts across it.
- Should a grouping be able to say "every child of mine is sealed"? It would make the safe case the default for client work.
- Where does the project live that Hive keeps for a folder that no project declares? Every run has a project, so an adopted run in such a folder gets one of Hive's own (see [Run](run.md#adopted-runs)). The proposal: its folder lies under `~/.hive/projects/`, sealed, in a grouping for unfiled work, so that nothing of one such folder is found from another, and the person files it later by moving the folder.
