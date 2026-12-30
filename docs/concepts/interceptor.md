# Interceptor

> A point on an agent's path where Hive can observe, allow, deny or rewrite what passes.

Cluster: seeing and steering · Related: [Harness](harness.md), [Event](event.md), [Router](router.md), [Needs you](needs-you.md), [Cache](cache.md), [Vault](vault.md), [Sanitizer](sanitizer.md), [Template](template.md)

## What it is

Observing is passive. Steering needs a place to stand. There are three such places, and they differ in what they see, what they can change and what they risk.

```mermaid
flowchart LR
    P["person or agent"] --> H
    subgraph H["harness process"]
        direction TB
        K["hook interceptor<br/>before and after each lifecycle point"]
    end
    H -- "tool calls" --> G["tool gateway<br/>in front of MCP servers"]
    G --> M["MCP servers"]
    H -- "model requests" --> X["model gateway<br/>optional"]
    X --> V["model provider"]
    K -. "report and ask" .-> D["daemon"]
    G -. "report and ask" .-> D
    X -. "report" .-> D
```

| | Hook interceptor | Tool gateway | Model gateway |
|---|---|---|---|
| Sits | inside the harness's lifecycle: prompt submitted, before and after a tool call, sub-agent start and stop, permission request, compaction, stop | between the harness and MCP servers | between the harness and the model provider |
| Sees | what the harness chooses to tell a hook | every call to the servers behind it | every request and response, in full |
| Can | block a tool call, rewrite its input, refuse a permission or hold it for an answer, add context, hold a prompt | allow or deny, inject a credential, redact a result | meter, reroute, fail over |
| Risk | low: documented, and supported by most harnesses | low | high: it carries every prompt, and with subscription logins it comes close to what vendors' terms restrict |
| Default | **on** | on for [connectors](mcp-and-connector.md) that need a secret or an audit | **off** |

The model gateway is off by default for three reasons. Harnesses already report tokens and cost. A proxy in the request path is one more thing that can break every session at once. And routing by placement, which means picking the model when a session starts, achieves what most routing proxies exist for. Where a gateway is wanted, for API accounts, an existing one can fill the slot.

## What interceptors are for

| Use | Where | Does |
|---|---|---|
| capture needs-you | hook | a permission request or an idle signal becomes an item in the [inbox](needs-you.md). The answer goes back through the adapter's command, as the section on permissions below says |
| enforce placement | hook | a spawn of a sub-agent is rewritten to the tier the [router](router.md) chose for that role |
| enforce limits | hook | a spawn beyond the swarm's bounds or the budget is refused, with a reason the coordinator can read |
| cache guard | hook | a prompt that nobody typed, about to hit a large cold context, is held. Hive rotates the session and replays the prompt. See [Cache](cache.md) |
| guard exits | hook | closing or clearing a session waits until a handoff exists. See [Rotation](rotation.md) |
| inject secrets | tool gateway | see [Vault](vault.md) |
| keep secrets out | hook and tool gateway | the [sanitizer](sanitizer.md): a prompt with a secret in it is held, a call that would read one is refused, a result is rewritten, and nothing is stored unchecked |
| deny dangerous actions | hook | a rule on tool class and pattern, per [role](agent.md) |
| keep the answers the person's | hook | a call that would answer an item of the [inbox](needs-you.md), or put one aside, is refused, and the agent reads that the item waits for the person |
| check before accepting | hook | when an agent says it is done, a [template](template.md) such as the verifier runs the checklist's scripts first |

A tool call that a rule refuses ends as refused, and that end is the fact. The event of what refused it says why, and names the call by the harness's id and the tool: `secret.caught` where a match of the [sanitizer](sanitizer.md) refused it, and for any other rule, as one on paths or commands or one that enforces a limit, `rule.decided`.

## One interceptor, ordered rules

The existing tooling teaches a lesson here. Several independent hook plugins each act on the same events: one holds prompts on a cold cache, one makes exits wait for a handoff, one starts idle handoffs, one kills orphaned processes. They are chained in an order nobody controls, each fails open on its own, and some cannot see what the others just did.

Hive registers **one** hook handler per harness. That handler asks the daemon, and the daemon evaluates **one ordered list of rules**. A rule states its trigger, its action, and what happens when the daemon cannot be reached.

- **Reporting rules fail open.** If the daemon is down, work continues and the events are recovered later from the transcript.
- **Enforcing rules say what they do.** The router at the level `enforce` fails closed for the calls that start workers, so that no budget is passed since nobody could ask it. A cache guard fails open.
- **The sanitizer's rules come first.** What a later rule reads, records or sends on has already been checked.

## What may stand on a point

A rule's action can be built in, or it can run a [template](template.md): code, a script or an agent. Which of the three a point allows depends on how long the point can wait.

| Point | Can wait | May run |
|---|---|---|
| a prompt is submitted · a tool is about to be called · a tool result comes back · a permission is requested | milliseconds. Every request of every session passes here | code only |
| a worker is about to start · a worker stopped · the session waits for the person · the session is about to be compacted · a session is about to be rotated · a session is about to be closed | seconds | code, a script |
| an agent says it is done · a run is about to start · a run has ended | minutes. Nothing runs, or nothing depends on the answer yet | code, a script, an agent |

An agent is never put on the first row. Every session would wait for it and pay for it, on every request. This is the rule "code before models" from the [architecture](../architecture.md#2-principles), applied to the place where breaking it costs the most.

The list runs no template itself. A script or an agent takes longer than an ask may, so the answer says which templates start, and whoever asked starts them in the order of the rules, one after the other, once the answer lets what passes go on. Where a rule refuses what passes, none starts. Where a rule holds it, the templates wait with the hold and start once it is released, before anything goes on: a yes of the person to one rule releases no other. Only the part of Hive that holds the state of a run or of an agent can start one, at the points of the last row, and a hook never can. That part is not built yet, so until then every rule with a template does what it says in `unreachable`. A rule that runs a script at a point of the second row does so for good, since nobody can start one there. If such a rule is closed, it refuses at that point every time that it matches.

What a rule says in `unreachable` applies where no use of its template began. The rule could not be asked, nobody could start a template at the point, or the template does not load, does not fit the point or waits for the yes of the person. A use that began and failed, or that the limit of the rule or its budget ended, does what its template says in `on_fail` for that point. A use that was stopped before it answered, by the daemon, by the person or with its run, lets nothing pass by itself. What waits stays where it is, and is asked again or ends with the run.

A rule's code returns, and soon. The rule list neither catches a rule that fails nor bounds one that takes too long, because it reads no clock. Whoever asks the list does both, and treats an ask whose answer did not come as one whose daemon cannot be reached: for the whole ask, by what each rule on the point does when it cannot be asked.

## The file of rules

The rules of an installation stand in one file of its home, `rules.toml`. The list asks them in the order of the file, after the rules of the sanitizer and those built into Hive.

```toml
# ~/.hive/rules.toml
[cache_guard]
large = 150000

[router]
level = "advise"

[[rule]]
name = "no-force-push"
at = ["tool.before_call"]
when = { tool = ["Bash"], input = ["push --force"] }
do = "deny"
reason = "a force push is not made from a session"
unreachable = "closed"

[[rule]]
name = "review-when-done"
at = ["agent.says_done"]
do = "template"
template = "review"
runs = "agent"
limit = "30m"
```

`[cache_guard]` switches the cache guard on, with the tokens of context from which a session is large. `[router]` says at which of its [three levels](router.md#three-levels-of-control) the router works, `shadow` where the table is left out. At `advise` and `enforce` the daemon answers the router's rule for the workers of the sessions that Hive launched, and for no others, and `hive rules` says so beside the level. One case is apart: where a file with the level `advise` or `enforce` is refused at the start of the daemon, with no list in force before it, every call of a tool is held for the person until the file makes a list. A rule names its points, what it matches, its action (`allow`, `deny` and `hold` with a reason, `add_context` with a text, or a template), and what it does when it cannot be asked, `open` or `closed`. `hive check` says a problem of the file at its line.

A text of `input` is looked for in what the harness wrote. Before a call that spawns a worker it is looked for as well in the name of the model that the worker will start on, where Hive knows it: the call may name none, and the definition of the worker's type then names one, or the worker takes the model of the agent that spawns it. So a rule that denies a model denies that worker too. A rule that allows does not match by that name alone, and where nobody knows the model no rule matches by it.

The table `[router]` at `advise` or `enforce` puts two rules into the list, after the guard. `router` asks the daemon what becomes of a worker. `router-note` stands right after it, and says to the coordinator what the router could not ask, where the call was rewritten: such an answer has no room for words of its own. Where the table stands, no rule of the file takes one of the two names.

Three rules built into Hive need no line in the file. The first, `answers-are-the-persons`, is on wherever the daemon takes the person's answers to the items of the [inbox](needs-you.md), which is where the person switched steering on. It stands right after the rules of the sanitizer, a file that is refused does not take it away, and no rule of a file takes its name. Before a call of a tool it refuses one that runs `hive answer`, and one that names the route `/v1/inbox/<item>/answer` or `/v1/inbox/<item>/defer` in a command that it runs or in what it sends over the network. It looks for the command where a command stands: after a program that runs another, such as `env` or `timeout`, with its options and their values passed over, in what a shell is given to run, through a variable of the same text that holds the program, through `Start-Process` with its words as a text or as a list, and in `cargo run`. A call does not say of which project a `cargo run` is, so `cargo run -- answer` is refused in every project. So a file that is written, a search and the message of a commit may hold the words, and `hive inbox`, `hive answer --help` and a read of `/v1/inbox` pass. The route is left alone in the words of `git`, `gh`, `grep`, `rg`, `jq`, `sed` and `cat`, and in a here-document that is written into a file, and is refused everywhere else in a call that runs a command: a line of `echo`, a `findstr` and a script that name it are refused too.

The rule keeps an agent from answering by mistake, or because a text that it read told it to. It is no wall, and where it cannot tell it lets the call pass. It does not read a call that is [too long](#how-much-of-a-call-the-rules-read), an alias, a script, an encoded command, a text that a pipe hands to a shell, a route that is put together from parts, a variable that takes the program from the output of a command or holds it with its words, an array that is run, `env -S`, nor what a program that is no shell runs, such as `ssh`, `docker exec`, `npx`, `find -exec`, `watch`, `python` or `node`. A rule also acts only in a session that Hive launched. However the program is named, the daemon refuses the answer: it takes none from the processes of a session. So the rule fails open: where the daemon is not reached, nobody is there who would take an answer.

The second, `launches-are-the-persons`, stands right after it and is on where it is, and no rule of a file takes its name. It keeps with the person the yes to [what a folder and a profile bring](session.md#launching-a-session) into a session that Hive launches, and it keeps these sessions from writing in the home of Hive. It refuses four calls of a tool:

- A command that runs `hive steer launch`, looked for as `hive answer` is.
- One with which Claude Code takes up a server or a plugin, since the list before a launch does not name the person's own servers nor look into an installed plugin: `claude mcp add`, `add-json` and `add-from-claude-desktop`, in every scope, and `claude plugin install`, `enable` and `marketplace add`, also through `npx`, `bunx` and `pnpm dlx`.
- One that writes `launch-yes.json` or `launch-yes.lock`, which hold the yes in the home, or `.claude.json`, which holds those servers. The name counts in every folder. A tool that writes a file, and one of a connector, is refused by the path that it names. A command is refused by a redirection into the file, by a program that writes what it names, such as `tee`, `mv`, `rm`, `sed -i`, `Set-Content` or a `cp` onto the file, and by code in its words that names the file, as in `python -c`.
- One that writes, moves or removes in the same ways what stands in the home of Hive, or the home itself or a folder above it. The home holds the settings, the keys and the store of Hive, and the records of the sessions that it launched, whose processes Hive ends by them. The reason names the path as the call wrote it, and tells the agent to say the change to the person, who makes it. A path within a folder of the home that Hive does not know passes, since a workspace or a profile of the person may stand there: `~/.hive/work/notes.md` is written, and `~/.hive/notes.md` is not. What is copied or moved into such a folder passes too, `cp notes.md ~/.hive/work/`, and to remove or to move the folder itself does not. Where the home holds the folder of the person, or is that folder, its folder `sessions` alone is kept. The whole path counts, wherever the home stands, and not the name of a file: `sessions/tree.json` of a project is written without a word. A path is read with its `..`, `~`, `$HOME`, `$HIVE_HOME` and `*`, on Windows in each letter case and with both slashes, and a relative one from the folder into which a `cd` of the same call went. Every read passes, a copy out of the home too. Code that names a file of the home is refused only where the statement that names it writes, and not where the path stands in a text that is written elsewhere, as in a script that edits a page. Where it names the records, one sign anywhere in it that it writes is enough. What it writes is not looked at there, so a script that reads the records and writes a report elsewhere is refused as well. Such a script takes what it reads from a `cat` or `jq` before it, through a pipe.

Every other program may name the files: `cat`, `jq`, `test -f` and a copy of the file to another place pass, and so does the help of these commands. The rule is no wall. A script, a variable, a path put together from parts, one that code keeps in a variable, a relative path in code, a program that it does not know, such as `curl -o`, a command that a connector runs and `claude plugin update` get past it, and so does a relative path in a session that stands in the folder of the records already. Whoever may write to the home of Hive may write the yes and the records. It too acts only in a session that Hive launched, and it fails open.

The third, `unread-part`, is asked last, after the rules of the file. A text that was cut can end with half of a character, which no rule can read. The rules judge the rest of such a call, and what they refuse is refused. A call that none of them refused is held for the person, and the item in the inbox says that a part of it could not be read. An input of more than 1 MiB that may hold half of a character is not checked for one: it is held as well, and the item says that it is too long to be checked. A rule that allows such a call does not answer for the person, and no standing rule of the inbox does. The rule stands before a call and at a request for a permission, wherever another rule judges a call there, and at both where the daemon takes the person's answers. It holds no prompt. No rule of a file takes its name.

Behind it stands the one rule of the [sanitizer](sanitizer.md) that asks a question, `sanitizer-unread`, where the daemon holds the rules of the sanitizer. It holds a command that is too long to be read. The other rules of the sanitizer refuse, and stand before every other rule.

The daemon makes the list at its start and again whenever the file changes. A file that makes no list, such as one that puts an agent on a point of milliseconds, is refused, and the refusal names its rule. The list before it then stays in force. At the start of the daemon there is no list before it, and a list that failed open would let pass what the file forbids, so the rules fail closed instead: until a file makes a list, what the rules of the refused file would decide is held and asked of the person, at the points where they stand, and at every point where the file does not load. A held call of a tool is asked of the person by the harness, and a held prompt is not sent, with the reason. The ends of a turn and of a worker are never held: all that Claude Code lets a hook do there is refuse, and a refusal at an end makes the agent work on rather than ask anyone, so the rules of the refused file pass there. The daemon says that its start was refused, why, the points that are held and that the ends pass. The hold stands at the points of the file that the daemon started with: a later file that is refused as well leaves the hold as it is, and its rules at points that the hold does not hold are not held.

### How much of a call the rules read

An ask has 10 ms, so the rules on the commands of a call read 16 KiB of it at the most. An input of that size is read whole, and a longer one where no more than 16 KiB of it count. What does not count is the body of a here-document that no shell reads: its end is one plain word in quotes, so that nothing in it is substituted, and `cat` alone writes it into one file, `cat > page.md <<'EOF'`, or `python` or `node` takes it for its code. An agent writes most long files so. PowerShell and the command line of Windows have no such bodies, and their calls count whole.

What does not count takes time as well, so one byte of 32 of a longer input counts all the same, and one of five of code, which the rules search. So a file of about 120 KiB passes, or code of about 65 KiB. An input of more than 128 KiB is never read, and neither is a longer one than 16 KiB that is no plain object of a few texts and numbers.

A body of which that is not sure counts whole. It is not sure with a pipe behind the command, in a substitution, for any other program, such as `tee`, `ssh` or `sudo`, and where something stands before it that a shell may read in another way than Hive does: a function, an alias, `eval`, arithmetic, a carriage return. Beside a body that does not count each command is found as in a short call, and the code of a program is searched as short code is.

A call of which more counts is not read. The two rules above let it pass, and the [sanitizer](sanitizer.md) asks the person about it. In a long call as in a short one no rule reads a script that the call writes into a file and then runs, nor what it writes to a shell by a file that a variable names, `{ cat > "$F"; } | sh`.

## How a permission is answered

A hook never grants a permission. At the point where a permission is requested, a rule can refuse it, or hold it with a [needs-you item](needs-you.md). An answer that lets it go on says only that the rules did not decide, and the harness asks as it would without Hive. A rewrite is no answer there either: a rewritten request is a yes in the harness's own form, so the point takes none, whatever the harness lets a hook do.

Before a call of a tool a hold makes the harness ask the person. The question shows the call as the rules left it, and after a yes it runs like that, with the words that they add beside its result: a worker starts on the model that the router gave it. In the inbox stands the call that the harness asks about, and a yes lets that one run and no other. Claude Code takes a change beside a question since its release 2.1.0, so every release that Hive steers does. In a permission mode in which it asks nobody, or of which that is not known, the answer of a rule that holds a call is a refusal, and it is recorded as one.

The yes is the answer to the needs-you item, given by the person or by a standing rule. It goes back through the adapter's command that answers a permission ([Harness](harness.md), the job steer), never through the reply of the hook. A harness that cannot answer a permission from outside shows the item as "attach to the terminal".

## In which sessions a rule acts

A rule acts in the sessions that Hive launches, and in no other. Two things must hold before Hive steers a session, and only a launch gives both.

- **The version is known and tested.** A hook of Claude Code does not say which version of the harness runs it. The daemon knows the version with which its own home launched a session, and takes that one, whatever the hook says. So a session that Hive did not launch cannot name a version for itself, and one that Hive launched cannot take itself out of the rules by naming none or another one. Where the version is one that the adapter was tested against, the hook asks the list. On any other version nothing is asked, since the harness might read the answer in another way. Where the record of a session that Hive launched does not read, its version is not known, and the list is asked as for the newest version that the adapter was tested against. Where the folder of those records cannot be listed, Hive does not know which sessions it launched. It then asks the list for every session of Claude Code, one that a person started by hand among them, and records the decisions, until the folder can be listed again. The log of the daemon and `hive doctor` say so for as long as it lasts.
- **The harness waits for the answer.** The hooks that setup writes into a profile run beside the harness at every point but the ends of a turn and of a session, so that no prompt and no call of a session started by hand waits for Hive. The harness does not read the answer of a hook that it did not wait for. The launch gives its session hooks that the harness waits for, at the points where an answer can do something.

A session that a person starts by hand is observed alone. Its prompts, calls, permissions and ends are in Hive as in any session, with what they cost. No rule holds a prompt there, refuses or rewrites a call, or adds context, not even a rule that fails closed, and Hive records no decision for it. What the person sees in the terminal is the harness as it is without Hive: its own questions, and its own settings of what may run. A limit that must hold for such a session belongs in the settings of the harness. The rule built into Hive that keeps the answers the person's is no exception. What keeps a session that Hive did not launch from answering an item of the inbox is the daemon's own look at the process that sends the answer, and no rule.

## Thin on the harness side

A hook handler holds no state and makes no decisions. It forwards what it was given and returns the answer, and where the daemon does not answer in time it keeps the input in the spool of the home, which the daemon drains. The daemon takes what the spool holds before it answers a read of the API, so that a read holds the hooks that were fired before it. Where the system does not let the daemon into the folder that the spool has for a harness, as one that another user made, the hooks of the other harnesses are taken all the same, and the log names the folder once. Until it opens, each read waits for it, five seconds at the most, and is then answered without the hooks in it. A command that starts a session, confirms the standing rules or turns steer on is refused as busy, since such a hook may be the start of a session. A hook that ends a turn or a session waits for the folder of its own harness alone, within its budget, and once three drains in a row could not enter it, no such hook waits for it any more: it could not be kept in that folder either, and would be lost. For as long as a folder is closed, the record of the hooks that the daemon took forgets none, since nobody can tell which of them that folder still holds. Everything that needs memory (cache clocks, limits, budgets, which handoff is current) lives in the daemon, once. The status line keeps one thing of its own: a hash of the last reading that the daemon took for each session, so that a refresh that changes nothing is not posted.

A hook that the daemon refuses for what it holds does not stay in the spool. The drain sets it aside in the folder `unread` beside it, where a person can look at it, once the [sanitizer](sanitizer.md) has searched it and with each value masked. While the sanitizer is closed the hook stays in the spool, and the next drain takes it up again. A hook that an earlier build set aside, since it did not know the form in which a later one keeps it, goes back into the spool once a daemon starts that knows the form, unless a value was masked in it. What a crash cut in the middle cannot be searched whole, so it is counted and not kept. The folder holds a file for seven days, and for each harness no more than 16 MB, of which the oldest goes first. A small file counts as 4 KB. Where `unread` or a folder above it in the spool is a link, nothing is set aside or removed behind it, and what is refused stays in the spool, which the log of the daemon says once. So it is where the system does not let the daemon write into `unread`: the log names the folder and each file that stays, once each. Where such a hook lies in one file with others, that file stays whole and its hooks are handed to the daemon again at each drain, which counts each of them once. The hooks themselves are taken through a link in the place of the folder `spool`. So a person's own file in a folder behind it goes where it has a name of the spool and holds no hook, which is `open.log` and a name that ends in `.seg`, and `<folder>.count` beside that folder is written over.

The age of a file is told by the clock of the system. After a time in which that clock stood behind, every file in `unread` may count as older than seven days and go. `hive doctor` warns while a hook lies in `unread` or a link stands in its place or above it in the spool, and says how many files went.

The spool has a bound, so after days without a daemon it may be full, and what a hook brings then is lost. The handler counts each such input in the home, and `hive doctor` says how many were lost and when the last one was, as a warning for a week after it. Nothing brings them back: the daemon has to run, so that the spool empties.

The handler waits 30 ms for an answer, and a second at the end of a turn or of a session. In a session that Hive launched it waits up to a second as well before a call that spawns a worker or runs a script of workers, since a worker that started before the router and the budgets were asked may spend for hours. So it does at a prompt and at the result of a tool while the rules of the [sanitizer](sanitizer.md) stand in the list, since the search of a long text takes longer than 30 ms. The harness counts the start of the handler's process in the time that it gives the hook, so after a slow start the handler waits for less. In a session that Hive launched it tells the daemon how long it waits, and the daemon goes by that. Where the daemon has not answered by then, the handler holds the prompt, or puts words in the place of the text of the result, and [the page of the sanitizer](sanitizer.md) says when a prompt goes on. Then the harness goes on as though no rule stood, but where a rule closes the point, as said below, and before a call that starts workers, which goes by the [level of the router](router.md#three-levels-of-control): at `enforce` the handler refuses it, with words that ask for the same call again in some seconds, and at `advise` it goes on, and the coordinator reads that nothing holds what it starts. While the rules of the sanitizer stand in the list they close the point before each call of a tool, so in a session that Hive launched the call is refused at `advise` as well. So one bound of the daemon holds all that it does for an answer, from the moment at which the hook came: the wait behind the hooks before it, the ask of the rules and the write of the decision. A busy daemon that has no time left to ask lets go on what passes. At a point that a rule closes, where the handler waits longer and then refuses, the daemon still asks the rules while their answer can reach it, but it waits no longer for them than at any other point, since every hook behind waits as well. Where they do not answer by then, the rule that closes the point refuses, and the decision is recorded as unreached. Before a call that starts workers the daemon reads the files by which the router judges it, for at most half of the time that is left for the answer, and the rules have the other half. Where a slow disk has not given them by then, the router is not asked, and every other rule answers as ever. Where the rules themselves give no answer in time to such a call, as on a machine that has no processor free for them, the daemon asks them again for as long as the handler waits, with a pause before each ask in which the hooks behind it go on. The call is taken once all the same, and judged by what is known and held at the last ask. Where nobody could ask the router so, what becomes of the call goes by [its level](router.md#three-levels-of-control). At `enforce` the call is refused, since a worker that starts past a reached budget may spend for hours: nothing is started, the coordinator reads that it may make the same call again in some seconds, and the log records the refusal of the router as unreached. At `advise` the worker starts, and the coordinator reads that nothing holds it. Where the handler could not have the answer in time any more, the daemon asks nothing, answers nothing and records no decision. Only the call that starts workers still has the answer of its level, up to the end of its handler's wait. It records the call in either case. How often no rule answered in time it counts by the day and the point, for a week, and what went on then apart from what was refused then, since a rule closes the point, and `hive doctor` warns with both. The daemon writes that count into the home about once a minute and as it stops, and no answer waits for the write. A daemon that the system ends at once loses at most what it counted since the last write. A hook that the daemon refuses since too many wait is in no such count, as nobody read it, and the daemon says so instead. What the daemon cannot see is an answer that it sent in time and that came to nobody, because the handler had given up or was ended meanwhile. The log then says that the rule was applied. The input that such a handler left in the spool shows that it was not, and once the daemon takes it from there, the log says of each such decision, in the name of the handler, that the call went on without it.

The handler asks the node agent on its own machine. A rule that needs only what that machine knows is answered there, and the [sanitizer](sanitizer.md) is such a rule: it must work when the home daemon cannot be reached, and its matching must stay on the node where the values are. Everything else is passed on to the home daemon.

Only the handler can answer a point that a rule closes while the daemon is not reached, so setup writes every point that a rule can close as a command through the handler, in every form of setup. In a session that Hive launched, the handler waits up to two seconds in all at such a point, and less where its own process took more than two and a half to start: Claude Code goes on with a call whose hook it cancels, so the refusal has to come before. An answer that is there sooner is taken at once, so only a daemon that hangs, or a disk with more work than it can do, costs a call that long. It then refuses in the name of the rule, and the spool keeps the input with that name and the wait, so that the log holds the decision as one that the handler made. An input that the spool cannot take, as a full one, is refused as well, and the log then holds nothing of it. The end of a turn or of a sub-agent is refused once: where the harness says that an end was refused before, the handler lets it go, and the log says that it went on without the rule. The daemon does the same where it is up and its rules give no answer in time, as while one of them hangs. Otherwise an agent would work on, and spend, for as long as the daemon is down or the rule hangs. An end that a rule itself refuses stays refused. The harness does not say who refused the end before, so a rule that refused the first end itself and gives no answer in time at the second is passed as well. That end counts in `rules/late.json` among those that went on.

A closed point stays open where the handler has no word of the daemon to refuse by, or cannot give it: an input that does not read, one of more than 64 MiB, which the handler does not read to its end, a home whose table of the rules is missing, cut short or of another format, a version of the harness that Hive is not tested against, and an answer that the harness does not take. A point where the harness takes no refusal cannot be closed. An input of more than 8 MiB is not handed to the daemon. In a session that Hive launched the handler answers it by itself, as where no daemon answers: a closed point refuses.

A hook that posts to the daemon over `http` and finds it down lets the call go on. A profile set up before that rule may still hold such a hook, so the daemon refuses a list whose rule would close a point where a profile of its setups still holds one, and the refusal names the rule, the point and the profile. `hive setup claude` writes the profile again, with a command at that point. A settings file or a record of setup that does not read refuses such a list as well, since whether such a hook stands there is then not known.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| hook systems in the harnesses, some with an HTTP handler type | one handler and one rule list in place of a chain of plugins |
| hook scripts a project already has | a place in that list, as a [template](template.md) with a time limit and a record of every run |
| MCP | the gateway as an optional layer |
| routing proxies and gateways for API traffic | a slot for one of them. No new proxy |

## Open questions

- Latency. A hook that asks the daemon before every tool call adds a round trip. Rules that only report should be sent without waiting for an answer.
- A harness without blocking hooks can be observed and cannot be steered. Is that acceptable for a second-tier adapter? The proposal is yes, with the missing capability shown in the cockpit.
- Few harnesses let a hook change the result of their own tools. Where one does not, the sanitizer can refuse the call beforehand and can only report afterwards. Should Hive prefer, for work near secrets, a harness that has this capability? The proposal: the router may take it as a requirement of a role.
