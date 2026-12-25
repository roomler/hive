# Needs you

> A **needs-you item** is a point where an agent cannot go on without the person. The **inbox** is the list of open items across all runs, ordered by what waiting costs.

Cluster: seeing and steering · Related: [Cockpit](cockpit.md), [Cache](cache.md), [Interceptor](interceptor.md), [Agent](agent.md), [Workflow](workflow.md), [Planner](planner.md), [Sanitizer](sanitizer.md)

## What it is

With one session, the person sees the question in front of them. With five runs and twenty agents, questions pile up in terminals nobody is looking at. In the measured day described under [Cost](cost.md), the person typed seven prompts, and a whole tree of agents sat idle for two hours in total waiting for them. On another day, a single open dialog held up everything behind it for forty-four minutes.

A needs-you item gives every such moment the same form and puts it in one list.

| Kind | Raised when |
|---|---|
| **permission** | a tool call needs a yes |
| **question** | an agent or a [loop](loop.md) asks something only the person can answer. A loop whose condition is a person's answer asks a question about that condition |
| **plan** | the [planner](planner.md) has questions before the first agent of the work starts, a plan waits for approval, or its preflight failed. One item for the whole interview. The needs that were not ready are in the plan's latest check |
| **gate** | a [workflow](workflow.md) reaches a step that needs a decision. The item names the step, its visit and its item |
| **done, awaiting you** | an agent finished its turn and nobody else is working |
| **limit** | an [account](account.md) is used up and the next step is the person's: a move to [another subscription account](account.md#between-subscriptions) of the same provider, or an order with nothing left and no rule for it. The item names, each where it is known, the account that is used up, the account that the work would move to, or none where the order has nothing left, and the window |
| **budget** | a [budget](cost.md) is reached. The item names the event that recorded it, `budget.reached`, with the place of the budget, its cap, its unit, the spend and the count of the requests of unknown cost |
| **failure** | a session crashed, a stop rule ended a [loop](loop.md), a check failed twice, or a use of a [template](template.md) failed. The item names what failed: the iteration that stopped the loop, the task and the item of the check, or the use |
| **review** | a [checklist](task-and-checklist.md) item that only the person may tick |
| **secret** | the [sanitizer](sanitizer.md) held a prompt it could not rewrite, or a secret reached a model through a door it could not close. The item names the handle to rotate, never the value |
| **firing** | a [schedule](scheduler.md) fired and a condition that matters did not hold. The item names the firing it holds |
| **handle** | the [vault](vault.md) asks for the person's yes before it delivers a secret. The use or the denial that follows names the item |

Most kinds stop an agent. Three do not. While a plan waits, no agent of the work starts, and a held firing starts nothing, so nothing is spent on either. An exposed secret stops nothing, and is in the inbox because every hour it stays valid has a cost.

Each item carries where it came from (run, agent and path in the tree), the question, the options with a recommended one where there is one, what the agent will do on each answer, and the context needed to decide without opening a terminal.

The API gives the words of an item with it: the question, each option with what the agent then does, and the answer in force where it was given in words. They are sanitised before the API gives them, as every text is that Hive stores and that may hold a secret ([Sanitizer](sanitizer.md)), and each text is bounded and says where it was cut. A second read gives the words of one item whole, up to a far larger bound, so that a surface can show a long call to its end before the person allows it. The words come from an agent, so every surface draws them as text alone: no markup, no link and no control character in them is acted on.

An answer in words is kept as the person wrote it, or not at all. Where the sanitizer would hold back or change a part of the words, the whole answer is refused, also the option that came with them, and the person writes it again without what looks like a secret.

The question of a permission shows the call as the session asked for it, since the person grants a call and not a tool. The item offers the yes only where it shows the whole call. Where the harness gave no call to show, where the sanitizer held it back or masked a part of it, or where it is longer than the API gives of one text, the question says so, and the refusal is the only option. The person then reads the call in the session and allows it there, or refuses it here.

The item of a permission goes once the harness decided the request, or once what asked has ended: the turn, where its own agent asked, the worker, where a worker inside the session did, and in each case the session. A worker in the background goes on after the turn that launched it, and so does the item of what it asks. Where the harness reports no end of a worker, the item stands until the session ends. Where Hive stops a session that it launched, the end of the session has the time of the stop. So the item of what the session asks after that, while its harness still shuts down, outlasts the end: it goes once Hive finds the harness gone, and where no hook had named the harness it stands until you put it aside.

The item of a question, or of a session that is done, goes with the end of its session, unless the harness reports that the session was taken up again, or a turn of it that started after the end, before the item came. Where a session goes on after its end and its harness reports neither, or late, such an item goes although the session runs. Nothing raises an item of these two kinds yet.

An item's options do not change once it is raised. The recommendation and the choice of an answer name an option by its place in the list, and rest on that.

## Ordered by what waiting costs

The inbox is not sorted by time of arrival. It is sorted by the cost of leaving the item open:

| Factor | Why it raises priority |
|---|---|
| agents blocked behind it | one answer may unblock ten workers |
| cache expiry | answering nine minutes late may cost a full rewrite of a large context. See [Cache](cache.md) |
| a deadline | a publish time, a maintenance window |
| a limit window about to reset | work that can use the old window should not wait into the new one |

A line in the inbox therefore reads like this: *"Reviewer asks whether to keep the retry. 3 agents blocked. Cache cold in 9 min. Late answer costs about $4."*

## The path of an item

```mermaid
sequenceDiagram
    participant W as Worker, any depth
    participant H as Hive daemon
    participant P as Person
    participant C as Coordinator
    W->>H: ask_person or permission request
    H->>H: record, rank, check standing rules
    alt a standing rule answers it
        H-->>W: answer, logged as decided by rule
    else needs the person
        H->>P: inbox item in the cockpit, terminal, phone
        P->>H: answer
        H-->>W: answer, to the worker that asked
        H-->>C: note that worker 3 was unblocked
    end
```

Two details matter:

- **The question goes straight up and the answer straight back.** It does not travel through the coordinator's conversation. A relay through the coordinator costs tokens, and an open dialog there blocks everything else the coordinator was doing. The coordinator gets a one-line note.
- **A message from another agent is never a person's consent.** Approval for a side effect is valid only when it comes from the person, through Hive, to the agent that asked.

## Standing rules

Not everything needs a fresh decision. A person can state rules:

- "Read-only commands in this project: always yes."
- "Decisions with a recommendation: take the recommendation after 30 minutes, and keep the item open so I can overturn it."
- "Anything that publishes, merges or deletes: always ask."

A definition file lies where an agent can write it, and an agent writes the recommendation of its own question. So a rule that answers, by a yes or by taking a recommendation, is in force only once the person confirmed it, in a question of its own that shows the whole rule. What is confirmed is the rules as a whole, in their order: an asking rule that is taken away or narrowed, a shorter wait and another order can each open what a confirmed rule then answers, so each is confirmed as well. Until then, what was confirmed stands, together with every asking rule, the old and the new. A rule that always asks is in force once Hive has read the file again, which it does every few seconds. The daemon does not take the confirmation yet, and until it does, no rule answers an item: its log names where each rule stands that waits for it, when it starts and when they change.

The API has its words already. It gives the declared rules with what differs from those that were confirmed last, and at each that waits for the next confirmation since it was confirmed why it does (`inbox.rules.declared`), and takes the confirmation of them as a whole by the hash of what it gave (`inbox.rules.confirm`), from the person alone. The hash is of what the rules say and not of the bytes of their files, so a comment that changed asks for nothing. Where a file changed since the person read, nothing is confirmed.

The person reads and confirms them in one of three places: at the foot of Needs you in the web UI, with the key `r` in the terminal UI (both in [Cockpit](cockpit.md)), or on the command line, where `hive steer rules` shows them and `hive steer rules --confirm` confirms them. All three say the same words:

- **What is confirmed is what was shown.** The command makes the hash itself, of what it shows. Where the daemon gives another one, writes the rules in another version of their form, or says anything that this build does not know, nothing is sent, and the command says so.
- **It says where a rule answers now.** A rule is in force as it was confirmed only where it answers in every project in which it holds. Where one of these is new, changed or stopped, the rule says in which projects it answers and in which not yet, and the project says so too. One that holds everywhere names only those in which it does not.
- **It says what a yes does before it asks:** which rule begins to answer or answers in more places, which one asks no more or goes out, in which projects a rule may answer more by that or by another order, and which folders are no longer listed as they were confirmed, each with the project that it leaves and the one whose rules answer there then, or with the words that none does, that it stays with its project, or that the daemon does not say which. It says which projects are confirmed and which are left out, or that nothing changes. The question itself says how many such folders there are, where a rule may answer in one of them. Each rule stands there by its number in the list, with its name, and with its file where two have one name. Above that stand what was confirmed and counts no more and why, what a rule or a project said before, which file or folder does not load, and where another project now stands at a path that was confirmed. Where another branch of a repository says another project at the place of one, that folder stands with the project, with the id and the path in its file, and is confirmed as it is shown. Last stands how a yes is taken back.
- **The yes is the person's.** The rules stand screen by screen, and the question asks for four digits that are drawn anew each time. So no single key answers it, and no text that was typed or copied before the question stood. A script has no terminal and is refused, unless it names two things that the person read: the hash of the rules with `--hash`, and with `--seen` the confirmation that stood then, by its event, or `none`. Neither the digits nor `--hash` keeps a session out by itself: both rest on the daemon's look at [who sends](#whose-an-answer-is). `hive steer rules` prints that whole command last, where a script may confirm. Without the second a hash that a script kept would confirm again what the person took out since. Neither of the two says where a folder goes that is no longer listed as it was confirmed, so where there is one the command refuses the script, and the person confirms at a terminal. At a terminal the command reads the rules once more after the digits. Where anything that it shows changed meanwhile, it shows what differs and then all of it, and asks again. The yes names the rules, the confirmation that stood, and where each folder goes as they were read. Where one of them changes after that, the daemon refuses it, and the command shows them as they are now and sends nothing by itself.
- **The words of a file are data.** Each stands behind `| `, and a row that goes on with a long one behind `: `. A row behind neither is Hive's. A sign without width, a mark of direction, a control character, a character of private use or of no known meaning, and a blank that looks like another one are written as escapes, as `\u{202e}`, and the rule or the project that holds one says so. The names of rules and of nodes stand so as well, since a rule may be called `nothing`. A letter that only looks like another one, as a Cyrillic letter like a Latin one, is not found: a path or a pattern that matters is compared with its file. The command writes UTF-8 and does not look at how the terminal reads it. One that is set to another encoding can show letters as others and is not covered: read the rules in a terminal of UTF-8, or in the web UI.
- **To take a yes back,** the person takes the rule out of its file: it answers nothing from then on, and waits for a new yes if it is written again. To take it back for one project, the person confirms the rules again without that project.

A project is what the files of its folders say, and a session can write those as well. It could write the id of another project into its own file, drop the project above its own, or name a folder that is not its. So what the person confirms names the projects, each with the projects above it and with its folders, and a rule answers in those alone, also one that holds everywhere. It names each project with a folder in or below a folder of a project in which a rule holds as well, also where no rule holds in it: where its file goes, no rule of the project around it, or of another one that names the same folder, answers there.

- **Three projects are one** where a rule answers: the one of the run, the one to which Hive files the folder of the session as it asks, by all files together, and the one that the person confirmed for that folder. The projects above it are the confirmed ones too. Where one of these differs, or Hive cannot tell, the person is asked. That holds for a yes and for a recommendation as it is taken.
- **A folder is compared by its exact path.** A new clone of a repository waits for the next confirmation, as does a folder that did not stand when the person confirmed. A folder of no project always asks.
- **A new worktree asks for nothing.** A git worktree of a confirmed folder is covered with it, where the worktree and the repository name each other, where the confirmed folder still lies in the repository with which it was confirmed, and where the project file of the worktree passes the same. Where what was confirmed names a project at that place or further down there, and its file is gone in the worktree alone, the person is asked there. One principle holds for all of this: to answer, the worktree and the repository have to name each other, and to ask, or to lapse a rule, the `.git` file of the worktree is enough, whatever its repository says back. That file counts also where a session made another repository in a folder of the worktree. So a worktree that lies in the folder of its own project, on a branch without the project file, asks. A new worktree of a branch that the person was shown changes nothing in what the rules answer. The list itself may change, where a worktree brings a project that was not there into a folder of a project in which a rule holds, or is on a branch with another project. A rule that asks holds in each folder of its project, so a worktree that drops one from its own copy still asks.
- **A confirmed folder that does not load stops the answers** in its project and in those under it, also where it is gone, since a rule that asks may stand in it. So does a file of the project that does not read, wherever it lies. The list names the folder or the file. The person brings back a folder that is gone, or confirms the rules again, which leaves it out. A file that does not read is mended first, since nothing can be confirmed until then. So is a project file that names a folder of this node on another machine, as a share on Windows is: the standing rules ask the disk only for what is on this node, or on the share on which the file itself lies. A drive to which a share is mapped and a link to a share do not say so in their path, and are asked for as any folder is. Where a file from elsewhere claims a project or its folder, the list names that file.
- **A folder of two projects asks.** Where the files of two projects give one folder, no rule answers there, whichever of the two the person confirmed for it. A session could take the file of the one away, and the rules of the other would answer in its place.
- **A project that moved waits for the person.** Where a confirmed project has another name or another id, or stands under another project, each rule that was confirmed in it or under it lapses, also one that holds everywhere. It stays lapsed when the project is back where it was, until the person confirms the rules again, since a session could undo a move of the person by putting the old file back. A project has moved where a file in one of its confirmed folders, or in a worktree of one, says something else of it than was confirmed. One such file is enough, whatever the others say and whatever stops the project beside that. It has moved as well where any file gives its id another name, or its name another id, and no file vouches for the confirmed place any more: none says what was confirmed, or a confirmed folder is gone. A file in a clone that was not confirmed moves nothing while the confirmed folders say what they said.
- **The price of that is a confirmation more.** Hive cannot tell who wrote a file. A new worktree, a switch, a bisect or a rebase that comes over a commit in which the project had another name or another id lapses the rules of that project, and with them those that hold everywhere. So does another project whose file comes into a confirmed folder, and a confirmed folder that goes while a clone elsewhere says another name.
- **Two branches may be two projects.** Where a worktree holds the project file of another project than the checkout does, the list that the person confirms names that folder beside the project, with the id and the name in its file. Then neither is a move of the other. Each folder keeps to what was confirmed for it: a confirmed folder that is turned into the project of the other branch has moved. A worktree that its repository does not name back stands for itself alone, so one more worktree of its branch is a move, once.
- **What only went comes back.** A project of which the file or the folder only went lapses nothing: the person is asked there until it is back exactly as it was confirmed, and then the rules answer there again. So an answer is taken back by taking out the rule, or by confirming the rules again without the project, and not by taking the folder away. A clone that was confirmed and is deleted for good stops its project until the next confirmation. What the person reads names the folder that is gone, and they bring it back or confirm the rules again without it. A rule that asks and that nobody confirmed yet may name a project that the confirmed list does not hold. Where the file of that one goes, every rule that answers lapses, as where the rule itself goes, since the folder may fall to the project around it.

These limits stay:

- Who can write in the repository of a confirmed folder can add a worktree to it.
- Another folder that is put at the same path with the same project file is not noticed.
- A project that is made in a confirmed folder after the confirmation is held apart from the one around it only while its file stands, until the person confirms again. The same holds for a git worktree inside a confirmed folder: once its project files are gone, and its own `.git` file is gone as well or names another repository, it is a folder of the project around it like any other.
- A repository that is kept elsewhere than in its checkout, as that of a submodule is, is not known as the one of a confirmed folder. A worktree of it asks, and once its project files are gone it is a folder of the project around it.
- Two files may only name one folder, and neither stands in it. What the person confirms shows the folder with one of the two projects, and the list names the file of the other. Once that file claims the folder no more, the rules answer there as they were confirmed.
- Hive looks at the files every few seconds. A rule, or a project, that leaves its place and is back before the next look is not noticed.
- A move in a worktree that the list does not name is seen by the `.git` file of the worktree. Where that file is gone, or names another repository, Hive cannot know that the worktree was one of the project, and a move there lapses nothing.
- A folder of a project that the list does not name, because a folder of the list stands for it at the same place of its repository, may be taken out of its worktree and get another name, parent or id. Wherever it lies then, but at that same place of the repository, Hive takes it for a copy, and no rule lapses. The same holds for a place that the file of a project names. A person who wants the rules to end changes the project in a folder that the list names.
- A worktree that the list does not name may go to another branch whose project was confirmed at the same place, and back. That lapses nothing. A session gets the same by adding a worktree of that branch.
- The folder of a session is the one that its hook states. A hook that states another folder is judged by that one.

The wait of a rule passes on the clock of the daemon. The time that a hook states dates what happened and moves no wait and no deadline, since an agent can send a hook with any time. The person also sees an item before a rule takes it: when the daemon starts, and when the rules changed, no rule takes anything for its own wait or for 15 minutes, whichever is less, so what gathered while the daemon was off is in the inbox first. An item that the person put aside is taken once it is back, where the wait has passed by then. An item of a run whose project Hive no longer holds at hand, as of a run that ended more than a day ago, is taken by no rule and stays the person's: a rule of that project may ask about it.

A rule never answers a review, a reached budget, an exposed secret, the yes for a credential, or a loop that a stop rule ended. Those stay with the person: a yes for a credential is the person's, and a rule that answered a stopped loop would undo its stop rules. A rule may answer a held firing and a failed template.

An item answered by rule is still recorded, with the rule that answered it. The second example is how long programmes actually run: decisions are taken at the recommendation, and each stays open to being overturned.

## Where items come from, and how answers go back

| Harness surface | In | Out |
|---|---|---|
| permission hook, or a permission tool on a launched session | permission | the decision, returned to the harness |
| idle and waiting signals | done, awaiting you | a prompt sent into the session |
| the [toolbelt](tool.md)'s `ask_person` | question | the tool's return value |
| a [loop](loop.md) whose condition is a person's answer | question | the iteration, which names the item |
| workflow engine | gate | the step's result |
| the [planner](planner.md) | plan | the answers, one by one, and then the approval after which the first agent of the work starts |
| the [sanitizer](sanitizer.md) | secret | the prompt sent again with a handle in place of the value, or the handle marked as rotated |
| a harness with no way to answer from outside | any | "attach to this terminal", with the exact command |

A permission that a [rule](interceptor.md) refuses raises no item: the harness has its answer and asks nobody. One that a rule holds is left to the person, so its item stands, and its question names the rule and says the reason that the rule gives, before the call itself. The reason stands in no event, so a daemon that was started again between the hold and the request says none. In a session that Hive launched, the harness asks on its stream, which names the call, and its hook asks as well, which names none. So a hold of the call as it is about to run is said at the request of the stream and not at that of the hook, and a hold of the hook's request alone is said there and not at the request of the stream. In a session that the person started no rule acts, so no question says a reason. Where the refusal came after the hook had stopped waiting for it, the harness asks in its own terminal, and the item is raised once the daemon takes the hook from the [spool](interceptor.md). In a session that Hive launched, a request whose call no hook has told of waits half a minute for that hook. Then its item is raised from the stream alone, and the daemon's log says so. Where the line of the request does not read whole, the item says what the line holds, and no answer from Hive reaches the harness: the person interrupts or stops the session. Where such a request closed before anybody was asked, or its session ended, there is no item, and the daemon's log says that nobody was asked. Where the hook handler itself refused such a permission, an item that the daemon raised for it is withdrawn.

In a session that Hive launched, the harness asks twice for one permission: on the stream of the session, by the id of the call, and through its hook, which names no call. Two calls of one tool can stand side by side, and what the hook says may then be taken for the other call. The answer goes to the request of the stream. So in such a session only the stream raises an item, and the item shows only what the stream says of the call. A session that Hive launched stays one after it ended. Where the person takes it up again by hand in a terminal, it has no such stream, so it raises no item for a permission, and its own terminal asks.

Items are answered from the terminal (`hive inbox` lists them, `hive answer` answers one), the terminal UI, the browser, and later from a phone through a push or chat connector.

### Answered on the command line

Nobody grants what they were not shown. `hive answer <item> <answer>` shows the item before it sends anything: its number, its run and its agent, where it stands and the answer in force, the question, and each option with what follows it. Then it asks once, and sends the answer only where a line says yes. The person reads the whole first: a long item stands screen by screen, laid out for the width of the terminal, and what was typed before the question answers nothing. It asks on a terminal alone. With none, and on one that does not say how large it is, it sends nothing. Where the home is not the person's default one, it names that home right before the question. `--yes` leaves the question out for an item that is named by its id, and grants nothing where words of the item were not all shown. Words that are longer than the item gives are read whole before they are shown. A permission whose question or options Hive does not hold, or cannot give to their end, is not granted here at all: it can be refused, and the person allows it in the session itself. `hive answer <item>` alone shows the item, with every row of its words.

- **The words of an agent never look like Hive's own.** Each line of them stands behind `| `, and a row that goes on with a long line behind `: `. A line behind neither is Hive's. Words that the daemon does not hold, and words that it cut, are said to be missing or cut at their place and once more right before the question.
- **Each word has one meaning.** `yes` and `no` alone answer a permission and nothing else, by what its option says that it does. Where Hive holds no words of the options, `no` takes the last one, which is the refusal by the order in which Hive raises them, and `yes` takes none: no place grants anything. `--option <n>` chooses an option of any item, with no words beside it. All other words are the person's own. No single word takes a recommendation.
- **What is said afterwards is what is known.** An answer that the daemon took is recorded, which does not yet say that it reached the one who asked. An answer that got no reply may be recorded, and the command says how to look.

### Whose an answer is

Only the person answers an item, and only the person prompts a session: a prompt into a session that waits is an answer to "done, awaiting you" by another door. An agent runs as the person's user and can read the token that the command line uses, so Hive asks the system which process sent an answer or a prompt, and refuses it in four cases:

- The process is one of a session, or was started below one, at any depth. A process counts as a session's from the moment a hook or a record of the harness names it as the one that runs the session, and until it ends. No later hook takes that back, and no reported end does. It has to run the program of a harness, so a hook that names the person's terminal makes it no session's. The home keeps each of them, so that a daemon that starts again still knows them.
- The system names no process that sent it.
- The session that asked, or that the prompt goes to, still runs, and Hive does not know its process: no hook and no record has named the process of its harness since the daemon started, or the one that was named has ended and the session may go on in another. That is also so where the person took the session up again with a harness that names no process, or that another program runs, as `node` runs some installations of Claude Code, and where that start reached the daemon late, since it was down or too slow to take it. Until the daemon has taken that start, an earlier harness that still runs makes the session known with its next hook. From then on no process that acts in the session makes it known, also after a new start of the daemon and after an hour without a word: only a later start that names its harness does. Where a harness that names no process still runs beside the new one, its next hook makes the session unknown again, until the next such start: a hook that Hive's command hands to the daemon live and that names no process, in a session of which another hook named one, is of another harness. The status line says nothing of it, and neither does a hook that the harness posts itself, since neither names a process whichever harness it is. From that hook on, an answer to that session and a prompt into it are refused from a terminal, so such a harness gives itself no answer there. The items of other sessions and the way to a page stay open to it, as below. What it does between the new start and that hook is still taken for the person's, and the harness does not wait for the hook of a call of a tool, so the first call after the start may come before it. So is what a program does that it started before that start, and what it does where its hook waited in the spool. A session whose hooks never named a process, and that the record of its harness makes known, stays known. The end of the session ends that, where no harness that names its process reported it. Where a hook that Hive's command hands to the daemon live reports it, it does so also where an earlier harness goes on in the session, whose next hook makes it known. An end that waited while the daemon was down names no process, whoever reported it, and neither does that of one of two harnesses that name none: another harness that ran the session before and still runs then makes it known with its next hook. Where the system does not say what the process is that a start names, the session stays known by the earlier one for as long as that runs. What the file of the home says of a process is enough to refuse an answer, and never enough to let one through. While the daemon cannot read that file, it knows only the sessions whose start named a harness since, and those that Hive launched. A session that Hive launched is known without a hook, as the process that keeps it wrote down which one its harness is, and it stays known for as long as that harness runs, unless a hook of another harness says that it acts in the session beside that one and names no process. Then it is not known until that other harness reports its end, or until a start that names its harness. One that is killed reports none, and leaves the session unknown until such a start.
- The system does not say what started the process, refuses Hive its environment, and does the same for the process of a session that runs now. That session has more rights than the daemon of Hive, which always has the least, as one that the person started in the terminal of an administrator. What it starts has more rights as well, so the process may be that session's.

A program that starts another one often ends before it, and then the system no longer says what started the other. Everything that `timeout`, `env`, `nohup` or `xargs` starts in Git Bash on Windows is left so. Where the system names no session above a process, Hive therefore looks into its environment for one variable, the one in which a harness names its own process to what it starts. If that process runs a session, the answer is that session's. The system gives an environment only as a whole, so Hive reads all of it, looks for that one variable and keeps nothing else. An environment that it cannot read refuses nobody, but in the fourth case.

A page of the web UI holds a credential of its own, which only the person's browser has, so its answers are the person's. No session makes itself such a page: `hive open` run by a process of a session is refused, and so is the code that it makes for the browser where a process of a session hands it in first. The fourth case holds for both as well.

The person always has a place to answer from. A page opens for everyone whom the system does not place in a session, also for a browser that the system cannot place at all, but in the fourth case. There a terminal that the person opened as administrator is mostly refused as well: what started it has ended and Hive may not read its environment, so nothing tells it from what that session starts. The same command works once it is typed by itself in a terminal that was not opened as administrator, with no program such as `timeout` around it, and so does a page in a browser that has no more rights than usual. A command from a terminal whose own starter has ended is taken as the person's, and the log of the daemon says that its sender was not placed. Not every place is one: a terminal or a browser that a session opened counts as that session's while its harness runs, also after the person took it over. So a refusal names the process and the session that it lays the answer to, and says where to answer instead: in a terminal that no session started, or in the web UI. Ending that session helps as well. While steering is off, nobody answers or prompts, but the way to a page is guarded all the same, since a page also shows the conversations.

This is a guard against an agent that answers in an ordinary way. It is no wall between the processes of one user, and it does not stop:

- a process that left the tree of its session on purpose and carries no sign of it: one that took the variable of the harness out of its environment first, or one that a service of the system started for it. On macOS that includes the system's own programs, of whose environment macOS says nothing
- a session with more rights than the daemon that leaves its own tree on purpose, so that its command looks as if it was typed by itself. On Linux a command that it puts into the background and that outlives its shell looks so too, as the system hands it to its first process. On macOS Hive knows no process of such a session, and the next point but one holds for it
- what a session leaves running after its harness ended. It is the person's from then on
- the way to a page for a session of which Hive knows no process: one that no hook named since the daemon started, one whose harness runs as a program that Hive does not know, one in which a harness that names no process acts, and one in WSL or in a container, whose processes the system of the daemon does not see. Its own items stay refused to every terminal until a hook names its harness, and are answered in the web UI. The same way is open to a session on Windows that Hive knows, where it sends the request through WSL: no process that Windows names sent it, which refuses an answer and not a page.
- a session that names another harness than its own in the header of its hooks, from its first hook on, or a program that sends such a hook for it or one that reports the end of a harness that still runs. A hook that comes later than an honest one gains nothing, as the process that was named first still counts
- a session that Hive launched and that rewrites what its keeper wrote down, before a hook names its process
- a session that changes the file of the home that says which process runs which session, and then restarts the daemon. Until the next honest hook of that session it can open a page, or answer the item of another session. Its own item stays refused until a hook names a process
- a program of the person's that acts for the agent: a terminal multiplexer that types into another window, a browser that the agent steers and in which a page of Hive is open, an editor that runs code for the agent, or a proxy between the browser and the daemon
- a process that reads the credential of a page out of the browser's own storage

The check stands before the answers of the inbox, before a prompt, before the way to a page and before the command that sets a [budget](cost.md), and before nothing else. With the token, a session can still launch, interrupt and stop a session, stop the daemon, and send a hook. A launch gives a brief to a new session, and no go-ahead to one that waits.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| a permission prompt in each terminal | one list across terminals, harnesses and nodes |
| a harness's own list of sessions that wait | priority by cost of delay, and answers from one place |
| a relay convention that carries a worker's question through the coordinator | a direct path |
| notifications that say "something needs you" | the question itself, with options, answerable where it is shown |

## Open questions

- How much context should an item carry so it can be decided on a phone? The proposal: the agent writes its question to stand alone. That is already the rule for a brief.
- Which kinds may ever be answered by rule? The proposal: never anything that publishes, deletes, spends beyond a budget or touches production.
