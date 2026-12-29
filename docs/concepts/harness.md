# Harness and adapter

> A **harness** is an agent program that owns the agent loop and that Hive drives from outside. An **adapter** is Hive's translator for one harness.

Cluster: what runs the work · Related: [Session](session.md), [Event](event.md), [Interceptor](interceptor.md), [Model, effort and tier](model-and-effort.md), [Account](account.md)

## What it is

Claude Code, Codex, pi, oh-my-pi and OpenCode are harnesses. Each one runs the loop: send the conversation to a model, run the tools it asks for, repeat. Each brings its own tools, permissions, compaction, sessions and sub-agents.

Hive does not contain a loop and never will. Everything Hive knows about a harness is in that harness's **adapter**. An adapter does four things:

| Job | Meaning |
|---|---|
| **Observe** | turn what the harness emits into Hive [events](event.md), for sessions Hive started and for sessions the person started by hand |
| **Launch** | start a session from a placement and a brief, with the most that it may spend where a [budget](cost.md) holds it, rendering Hive's definitions into the harness's own flags and files |
| **Steer** | send a follow-up prompt, interrupt, answer a permission, answer a question, stop |
| **Carry over** | resume a session, or start a fresh one from a handoff or a pack |

Observe comes first. It is the one job that works without changing how the person works, and it is enough to draw the cockpit.

## Three ways to reach a harness

No two harnesses speak the same wire protocol. An adapter is therefore built on one of three levels, and may use more than one.

```mermaid
flowchart TB
    subgraph A["Adapter contract"]
        direction LR
        O["observe"] --- L["launch"] --- S["steer"] --- C["carry over"]
    end
    A --> T1["Level 1: exec<br/>spawn one process per prompt,<br/>read line-delimited JSON"]
    A --> T2["Level 2: native control<br/>the harness's own live protocol"]
    A --> T3["Level 3: ACP<br/>Agent Client Protocol over stdio"]
    T1 --> H1["every harness below"]
    T2 --> H2["Claude Code stream-json and hooks<br/>Codex app-server<br/>pi and oh-my-pi RPC mode<br/>OpenCode HTTP server"]
    T3 --> H3["native: OpenCode, oh-my-pi, Gemini CLI, Goose, Copilot CLI<br/>through an adapter: Claude Code, Codex, pi"]
```

- **Exec** is the lowest common denominator: a process in a workspace, an environment variable that selects the account's home, one prompt in, JSON lines out, kill to cancel, a session id to resume. Every harness listed supports it.
- **Native control** is needed for a live session: follow-up prompts, steering in the middle of a turn, permission answers. Each harness has its own.
- **ACP** is the only cross-harness protocol for live sessions. One generic ACP adapter covers every agent that speaks it. It carries less than the native protocols. Mid-turn steering and cost reporting are missing from its stable version.

## Capabilities

An adapter declares what its harness can do, by the rows of this table and by no other name. The router and the cockpit read the declaration instead of assuming. The table is from each project's documentation in December 2026. Nothing in it but the last row has been run against a live harness yet, so each cell is to be confirmed when its adapter is built. A session can be resumed on every harness, as the level of exec carries a session id to resume.

| Capability | Claude Code | Codex | pi | oh-my-pi | OpenCode |
|---|---|---|---|---|---|
| structured event stream | yes | yes | yes | yes | yes |
| live follow-up prompts | yes | app-server | RPC | RPC | server |
| steer in the middle of a turn | to confirm | app-server | RPC | RPC | server |
| interrupt a turn | to confirm | to confirm | to confirm | to confirm | to confirm |
| answer a permission from outside | yes | app-server | by extension | yes | yes |
| answer a question from outside | to confirm | to confirm | to confirm | to confirm | to confirm |
| hooks that can block or rewrite | yes | yes | extensions | extensions | plugins |
| a hook can change the result of the harness's own tools | yes by its page, to confirm | to confirm | to confirm | to confirm | to confirm |
| sub-agents with their own model | yes | yes | no sub-agents | yes | yes |
| tells which sub-agent did what | yes | to confirm | n/a | to confirm | to confirm |
| reports money, not only tokens | estimate | tokens only | yes | yes | yes |
| reports subscription limits | yes | yes | to confirm | to confirm | to confirm |
| account home selectable per process | yes | yes | yes | yes | to confirm |
| reads `AGENTS.md` | to confirm | yes | yes | yes | yes |
| reads Agent Skills | yes | yes | yes | yes | yes |
| MCP client | yes | yes | yes | yes | yes |
| resume a session | yes | yes | yes | yes | yes |
| fork a session | to confirm | to confirm | to confirm | to confirm | to confirm |
| takes a session id from Hive | to confirm | to confirm | to confirm | to confirm | to confirm |
| starts with nothing loaded by itself | from 2.1.354 | to confirm | to confirm | to confirm | to confirm |

A session that **starts alone** loads nothing by itself: no file of instructions, no memory, and no skill, role, hook or connector of a file, wherever the file stands. Its brief and its role, which Hive gives it, are all that tells it what to do. It has the tools for reading alone, in one folder beside its workspace, and no tool where it is given no folder. An agent that judges the work of a session starts so, because a session can write every file that a harness loads by itself, and one of them could tell the judge to pass. A role that the person confirmed does not help against it. The mode is the harness's promise and not Hive's, so such a session starts in an empty folder as well, and an adapter whose harness has no such mode refuses the launch. The cell of Claude Code rests on sixteen short runs of release 2.1.354 over planted files, on one system and of the harness's own flag, not yet of a launch by Hive. No earlier release was run so, and one may have the mode as well.

The adapter of Claude Code declares one of its cells before a live run has confirmed it, for a session that Hive launches: the session id from Hive. It is built and tested on it against the fake harness of the test kit alone. It does not declare the steer in the middle of a turn. What one release does over its stream with a prompt inside a running turn, an interrupt and an answer is [below](#what-a-session-does-with-a-prompt-a-command-and-a-key), and a launch by Hive with a model has still to confirm it.

A missing capability degrades one feature, not the adapter. A harness that reports only tokens still gets a cost, from Hive's price table. A harness with no outside permission answers shows its needs-you items as "attach to the terminal". A harness whose hooks cannot change a tool's result still has the [sanitizer](sanitizer.md) refuse the calls that would read a secret, and has what slips through reported.

## The order of adapters

1. **Claude Code**, natively. It is where the work runs today.
2. **The generic ACP adapter.** One adapter reaches every agent that speaks the protocol. oh-my-pi documents an ACP server of its own, so it is the first agent this adapter is tested against.
3. **oh-my-pi**, natively, through its RPC mode. This adds what the stable ACP version does not carry: steering in the middle of a turn, and cost.
4. Codex, pi and OpenCode follow as they are needed.

oh-my-pi and pi can call several providers. Which [accounts](account.md) they may use is a matter of each provider's terms. Hive places a session only on a profile that exists for that harness.

## What the Claude Code adapter stands on

Claude Code is the first adapter, and it shows the rule Hive follows everywhere: documented surfaces first.

| Surface | Used for | Documented and stable? |
|---|---|---|
| headless run with a JSON event stream in and out | sessions Hive launches | yes |
| hooks, of the command type, or of the type `http` in a profile that setup writes so | sessions the person starts by hand: start, resume and end, prompts and the skills they name, tool calls and their ends, permission requests and refusals, sub-agent start and stop, the ends of a turn and an interrupt, compaction. Not read: idle and waiting notices (`Notification`), since the end of a turn and the request say both; model switches, since the model comes with the status line; a compaction that began; and the points of tasks, worktrees and instruction files. A hook of the type `http` takes no `async`: the harness waits for each. The start of a session and the status line take only a command | yes |
| status line input | live cost, context size, limits and cache state per session, at no token cost | yes |
| OpenTelemetry events, exported as logs | the times, the effort and the harness's own cost of each request, the model and the tokens of a side request that no transcript holds (the title of a session, a suggestion, a search of the web, a compaction, a check of the quota, the namer and the classifier of a session in the background), but not the uses that a side request is billed for, such as the fee of a search, which is written as uses not reported and leaves the cost of the search unknown, and the decision, the duration and the size of the result of each tool call, with the ids of the session, the agent, the prompt, the request and the call | yes |
| the list of background sessions as JSON | which sessions wait, and for what | yes |
| transcript files | history from before Hive, and details the other surfaces lack | no: internal format, behind a versioned importer |
| the record of each live process, `sessions/<pid>.json` in the profile | which process of this node runs which session, so that a session that no hook watches ends when its process is gone, on Windows, where the form of the time of the start of a process is known; a record of another node that shares the folder is passed over unjudged, a record is opened as itself and never through a link, and the files `.key` beside the records are never opened | no: internal format, read to a fixed shape, and a record of this node of another shape, or on Linux and macOS every record of this node, is skipped and counted |

There is no official SDK for Rust. The adapter spawns the CLI and speaks its documented stream.

### Setting up Claude Code

`hive setup claude` writes Hive's hooks and status line into the user settings of a profile of Claude Code, and `hive setup claude --undo` takes them out. Setup adds one group at each point that the adapter reads, which runs the binary by its absolute path with no shell, and replaces the command of the person's status line with Hive's, which runs the person's command and prints what it prints. A script of the person's that calls `hive statusline` itself starts once: the status line inside it finds the variable `HIVE_STATUS_LINE`, which the outer one gives to the script, and then runs, posts and prints nothing. It keeps the person's command, and the file as it was, in a record in Hive's home, and prints the person's command. Where it runs under a home of Hive other than the default, the hooks and the status line name that home, so a harness started without the `HIVE_HOME` of setup still reaches the record. A hook that names no home takes a relative `HIVE_HOME` from the folder in which it runs, so whoever sets that variable by hand sets a whole path.

With `--http`, chosen profile by profile, every hook but the start of a session and the points that a rule can close is of the type `http`: the harness posts its input to `http://127.0.0.1:<port>/hooks/claude-code` itself, with no process for each hook, and names in its header `Authorization` a key of the daemon that admits the path of a hook alone. The start of a session and the status line stay commands, which the harness asks there, and the start names the process of the harness. The points that a rule can close stay commands too, as the form `command` writes them: the prompt, the call of a tool, its permission, and the ends of a sub-agent and of a turn. A hook of the type `http` whose daemon is down fails as an error that does not block, and the call goes on, while only Hive's binary can answer such a point when the daemon is not reached. The set is fixed, so a rule added later never meets a hook of the type `http` at a point that it closes. Each hook of that form has a timeout of one second, five at the failed end of a turn and at an interrupt, and none at the end of a session. Such a hook that finds no daemon is lost to the hooks, and the transcript brings back what it holds. A daemon that is slow, as on a disk that is busy for seconds, still takes such a hook once it came whole, after the harness has given it up, in the order in which such hooks came and at the time at which each came; it refuses one as busy where 256 already wait, or where the inputs that wait hold 64 MiB together, and that one is lost to the hooks as well. A hook of the form `command` is lost in neither case, since its handler keeps it in the spool. A daemon that is down costs the form `http` every hook, so setup refuses the form where the daemon does not start at logon (`hive daemon install`), and on Linux where lingering is off or not known. It refuses it where `settings.json` is a link, since the file holds the key. These refusals, and that of a file that holds Hive's entries already, come before setup asks the daemon for the key. It asks the daemon for the key, writes the file readable by its owner alone, with the mode `0600` on macOS and Linux and on Windows with the protected DACL of its owner and SYSTEM that Hive's home gives its secrets, keeps the rights that the file had in its record, and says what the form trusts: whatever listens on the port of the daemon while its listener is closed, at a stop, a restart or a crash, reads every hook and the key, and can answer it. `hive setup claude --http --turn-key` asks the daemon for a new key and writes the entries of each profile of that form again; the daemon still takes the key before the turn while a session that started before it stands, for seven days at most. Where the daemon gives another port or key than Hive's hooks of a profile of that form name, setup writes that profile again, also where `--http` names that profile itself and is refused for it as set up, with the code 1; where the port moved, it says that a turn of the key is due, since whatever held the port meanwhile could read the hooks and the key. A dry run, of setup or of undo, shows no value of a header `Authorization`, Hive's or the person's, whatever its scheme. `hive daemon stop` and `hive daemon uninstall` say when the home holds a key, and `uninstall` asks for `hive setup claude --undo` first.

One command at a time works on a profile. `hive setup claude`, its undo and a turn of the key hold a lock of the system while they read and write the settings and the record, whichever home of Hive they run under. A second one waits ten seconds at most and then ends with the code 1, and running it again is safe. The lock ends with the process that holds it, also where that is killed. On macOS and Linux it is on the folder of the settings, and on Windows it is a file `settings.json.hive-lock` beside them, which the system removes. Where the folder takes no lock, as on some networks, the command goes on and says so: run one at a time there. The harness and an editor take no such lock. Each command reads the settings again right before it puts its own file in their place, and leaves them where they changed, so only a change in the instant between the two is lost.

Undo gives the file as it was before setup where the file is still as setup left it. Where the person or the harness changed it since, undo takes out exactly Hive's entries, puts the person's status line command back, and keeps every other change. Where the harness wrote the file again in its own layout, undo gives the file in that layout, without Hive's entries: byte for byte the file before setup only where that file had the harness's layout already. Where the home holds no record of the profile, as after the home was removed, undo takes out Hive's hooks and leaves Hive's status line, since the person's command was in the record alone, and says what the person can do.

What of the file is Hive's shows by the program that an entry runs, and not by its words alone. A hook or a status line is Hive's where its program is a file with the name `hive`, or the one that the record of setup names, the words after it are those that setup writes, and nothing else stands in the line. A hook of the type `http` is Hive's where it posts to the address that setup writes, with a key of the form that the daemon draws in its header. A hook of another tool that ends in the words `hook claude-code`, and a line that wraps Hive's program in another command, are the person's: setup writes Hive's beside such a hook, undo leaves it byte for byte, and both say where it stands. Setup refuses a status line that wraps `hive statusline`, since Hive's status line would run it as the person's and so start itself. Undo changes nothing where the person put something around Hive's status line, and says so: their own command is in the record alone, which goes with undo. Where another command stands in the place of Hive's status line, or none, undo leaves that as it is, and says the person's own command and why it is not put back. Where the person took all of Hive's entries out by hand, the next setup says the command that the record of the earlier one holds, before its own record takes the place of that one.

Undo of a profile of the form `http` writes the file readable by its owner alone, as setup does, and then puts its rights back: its mode, or on Windows its owner and its DACL, protected or not as it was found, so that a DACL that was not protected takes what its folder hands down at the undo. Where the system refuses them, undo says which, and the file keeps the rights of its owner alone, or on Windows the DACL found where only the owner is refused. On macOS and Linux neither setup nor undo keeps the owner and the group of the file: the file that setup writes belongs to the account that ran it, as in the command form, and undo leaves it so. Once no profile of the home is of that form, the daemon forgets the key.

### What a session does with a prompt, a command and a key

A session that Hive launches takes its prompts as lines on its standard input and answers on its standard output. The tables say what release 2.1.354 of Claude Code does with each kind of line, and the door for the prompts of the person goes by them: it lets a command through only where they hold it as working and as harmless.

They rest on about 150 short sessions on one system, Windows, started with the arguments of Hive's launch and hooks at every point, but not by Hive. A stand-in answered in the place of the API. So they show what the harness does and what a model is given, and not what a model does with it, what an account changes, or what another release or system does. A command that the tables do not name was not run and counts as not working.

**Harmless** is what changes neither the model, the effort, the MCP servers, the settings, the permission mode, the folders nor the id of the session, runs no shell line and starts nothing that goes on by itself.

**A prompt is text or a command by how it is sent.** With the field `client_composed` in its line, which the vendor documents from release 2.1.248 on, the harness gives the model the text as it is written: no command runs and no file is read, also inside a running turn and behind an interrupt. The model has the same context beside it as without the field: the files of instructions, the lists of the skills and the roles, the words of a hook, and what is new since the last prompt, as a skill or the mode `plan`. The transcript marks such a prompt as one that the person did not type, so the field belongs at a text that begins with `/` or holds an `@`, and at no other. Without the field a text is a command where `/` is its first character and the exact name of one follows, in small letters, up to the end or to white space. Any other text goes to the model, among them one with a blank before the `/`, an unknown name, a path that begins with `/`, and one that begins with `!` or `#`, which runs no shell line here.

| Command | What it does over the stream | Harmless |
|---|---|---|
| a skill, or a command of the project or of the person, by its name | works, with the words behind it. The hook of the prompt and `UserPromptExpansion` name it | as its file is, by the next table |
| `/init` | a turn of the model by a text of the vendor, in which each tool asks as in any other | yes |
| `/compact`, also with words behind it | works, and the id and the transcript stay. The stream says `compacting` and then `compact_boundary`, and the result is empty. No hook says the end of a turn, and one says the end of a worker of which none said the start. As the first prompt of a session it answers that there is not enough to compact | yes |
| `/context`, `/usage` and its other name `/cost`, `/reload-skills`, and `/mcp`, `/config`, `/effort` and `/output-style` with nothing behind them | answered as text by the harness, with no request to a model | yes |
| `/rename` with a name | works, and the stream names the new title | yes |
| `/clear`, and its other names `/new` and `/reset`, with any words behind them | ends the conversation, and the session goes on under another id in another transcript. The stream says `conversation_reset` with the new id, and hooks say an end and a start with the reason `clear`. Inside a running turn it waits for the end of the turn | no: the id |
| `/model` with a name | works for this session alone and writes nothing. The request `set_model` does the same | no: the model |
| `/effort` with a level | works for this session alone | no: the effort |
| `/config` with a key and a value, `/autocompact` with a number | works, and writes into the settings of the profile, for every session of the person. The permission mode cannot be set by it | no: the settings |
| `/reload-plugins` | works | no: a plugin brings hooks and MCP servers |
| `/add-dir`, `/advisor`, `/branch`, `/btw`, `/cd`, `/checkpoint`, `/continue`, `/diff`, `/exit`, `/export`, `/help`, `/hooks`, `/permissions`, `/plan`, `/quit`, `/release-notes`, `/resume`, `/rewind`, `/sandbox`, `/skills`, `/status`, `/tasks`, `/theme`, `/undo`, `/vim` | do not work: the harness answers that the command is not available in this environment, and asks no model | |
| `/fast`, `/agents` | do not work: the first is not available to a program that drives the harness, the second was removed | |

A command that the harness answers itself raises no hook, but for those that the table names. What tells of it is the line of its result and the lines `command_lifecycle`, which name a prompt by the id that Hive gave it, when it is queued, when it starts and when it ends.

The answer to the request `initialize` lists the commands of a session, with a description, their other names and whether they come from the project or the person, before the first prompt. It does not say which are harmless. A skill that is written later comes by itself, in the line `commands_changed`.

| The file of a skill or a command | What happens | Harmless |
|---|---|---|
| holds text alone | the model gets the text | yes |
| runs a shell line that writes, and allows no tool | the line does not run and no request for a permission comes. The harness says so in the result, and no hook says the end of the turn | no: a shell line |
| runs a shell line, and allows its tool itself or only reads | the line runs. No request for a permission comes, and no hook of a tool call. Only the hook `PreSkillShellCommand` names it, which Hive does not read | no: a shell line |
| names a model | the turn runs on that model, and the next one on the model before | no: the model |
| allows a tool | the tool asks for no permission in that turn, and asks again in the next. The hook before a tool call comes | no: a permission |
| names a file with `@`, or is given one in the words behind its name | read as in a prompt | as the path is |

| A prompt, a key or an answer | What happens |
|---|---|
| a prompt while a tool runs, or while a permission or a question waits | it joins the running turn beside the result of the tool, and both prompts have one result line. It answers no question |
| a prompt while the model speaks and calls no tool after it | it is a turn of its own after the running one |
| the request `interrupt` | the turn ends with a result that reads as an error and is none, and the hook `Interrupt` comes in the place of the end of the turn. What the model said until then stays in the conversation, a shell line is stopped, and a request for a permission or a question that waits is taken back. A prompt that waits runs at once as the next turn, unless the request says `cancel_queued` |
| the request `set_permission_mode` | takes `default`, `plan`, `acceptEdits`, `dontAsk` and `auto`. In `acceptEdits`, and in `auto` against the stand-in, a file is written with no request. `bypassPermissions` is refused where the launch did not name the flag for it. The stream and the hooks name the new mode, and a resume starts in the mode of its launch |
| the end of the mode `plan` | comes as a request for the tool `ExitPlanMode`, with the text of the plan. A yes puts the session into `default`, and a no leaves it in `plan` |
| an answer to a request for a permission that sends back its `permission_suggestions` | can change the permission mode for the rest of the session, as to `acceptEdits` for a write. A plain yes holds for the one call |
| an answer to a question | works with a choice, with words that are none of the choices, and for each question of one call apart. A yes with no answer tells the model that the person did not answer |
| the answer of the model in parts | comes with the flag `--include-partial-messages`, and the parts together are the message. A worker gives none |
| a prompt that names a running worker, by its call or by its id | does not reach the worker. The session itself takes it up |
| a resume of the session by another process | both go on under one id, and the first does not see what the other did. The transcript then has two branches |

| A file that a prompt names with `@` | What happens |
|---|---|
| in the workspace: by its name, with `./`, with a stroke of either kind, in quotes, in other letter case, with a range of lines behind `#` | the model gets the content, or those lines of it |
| a folder, with a stroke at its end | the model gets the names in it |
| outside the workspace: by `..`, by a whole path, by a link in the workspace that leads out | the model gets the content, and no permission is asked |
| under a deny rule on paths of the harness: by its name, in other letter case, by `..`, by a link that leads in | the model gets nothing, and nothing says why |
| with no blank before the `@`, or a name that no file has | plain text |

No hook and no tool call shows that a file was read so. The transcript alone names it. So whoever holds a rule on paths has to judge the paths of a prompt before the prompt is sent, on the file that the path opens and not on its words.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the loop, tools, permissions, compaction, sub-agents, sessions | nothing |
| each harness's own way to pick a model, an account home, a system prompt, MCP servers | one definition rendered into each harness's form at launch |
| ACP and its Rust crate | a generic adapter for every ACP agent |
| hooks and telemetry | one receiver, one event shape |

## Open questions

- Hosted harnesses (a vendor's cloud sessions or managed agents) fit the same contract with a remote node. Are they in scope for the first year?
- Harness versions move fast. Adapters pin the versions they were tested against and refuse, with a clear message, to enforce anything on a version they do not know. Observing still works.
