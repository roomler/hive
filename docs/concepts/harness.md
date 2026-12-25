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
| a hook can change the result of the harness's own tools | MCP tools only, to confirm | to confirm | to confirm | to confirm | to confirm |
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

The adapter of Claude Code declares three of its cells before a live run has confirmed them, for a session that Hive launches: the interrupt, the answer to a question, and the session id from Hive. It is built and tested on them against the fake harness of the test kit alone. It does not declare the steer in the middle of a turn.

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

`hive setup claude` writes Hive's hooks and status line into the user settings of a profile of Claude Code, and `hive setup claude --undo` takes them out. Setup adds one group at each point that the adapter reads, which runs the binary by its absolute path with no shell, and replaces the command of the person's status line with Hive's, which runs the person's command and prints what it prints. A script of the person's that calls `hive statusline` itself starts once: the status line inside it finds the variable `HIVE_STATUS_LINE`, which the outer one gives to the script, and then runs, posts and prints nothing. It keeps the person's command, and the file as it was, in a record in Hive's home, and prints the person's command. Where it runs under a home of Hive other than the default, the hooks and the status line name that home, so a harness started without the `HIVE_HOME` of setup still reaches the record.

With `--http`, chosen profile by profile, every hook but the start of a session and the points that a rule can close is of the type `http`: the harness posts its input to `http://127.0.0.1:<port>/hooks/claude-code` itself, with no process for each hook, and names in its header `Authorization` a key of the daemon that admits the path of a hook alone. The start of a session and the status line stay commands, which the harness asks there, and the start names the process of the harness. The points that a rule can close stay commands too, as the form `command` writes them: the prompt, the call of a tool, its permission, and the ends of a sub-agent and of a turn. A hook of the type `http` whose daemon is down fails as an error that does not block, and the call goes on, while only Hive's binary can answer such a point when the daemon is not reached. The set is fixed, so a rule added later never meets a hook of the type `http` at a point that it closes. Each hook of that form has a timeout of one second, five at the failed end of a turn and at an interrupt, and none at the end of a session. Such a hook that finds no daemon is lost to the hooks, and the transcript brings back what it holds. A daemon that is slow, as on a disk that is busy for seconds, still takes such a hook once it came whole, after the harness has given it up, in the order in which such hooks came and at the time at which each came; it refuses one as busy where 256 already wait, or where the inputs that wait hold 64 MiB together, and that one is lost to the hooks as well. A hook of the form `command` is lost in neither case, since its handler keeps it in the spool. A daemon that is down costs the form `http` every hook, so setup refuses the form where the daemon does not start at logon (`hive daemon install`), and on Linux where lingering is off or not known. It refuses it where `settings.json` is a link, since the file holds the key. These refusals, and that of a file that holds Hive's entries already, come before setup asks the daemon for the key. It asks the daemon for the key, writes the file readable by its owner alone, with the mode `0600` on macOS and Linux and on Windows with the protected DACL of its owner and SYSTEM that Hive's home gives its secrets, keeps the rights that the file had in its record, and says what the form trusts: whatever listens on the port of the daemon while its listener is closed, at a stop, a restart or a crash, reads every hook and the key, and can answer it. `hive setup claude --http --turn-key` asks the daemon for a new key and writes the entries of each profile of that form again; the daemon still takes the key before the turn while a session that started before it stands, for seven days at most. Where the daemon gives another port or key than Hive's hooks of a profile of that form name, setup writes that profile again, also where `--http` names that profile itself and is refused for it as set up, with the code 1; where the port moved, it says that a turn of the key is due, since whatever held the port meanwhile could read the hooks and the key. A dry run, of setup or of undo, shows no value of a header `Authorization`, Hive's or the person's, whatever its scheme. `hive daemon stop` and `hive daemon uninstall` say when the home holds a key, and `uninstall` asks for `hive setup claude --undo` first.

One command at a time works on a profile. `hive setup claude`, its undo and a turn of the key hold a lock of the system while they read and write the settings and the record, whichever home of Hive they run under. A second one waits ten seconds at most and then ends with the code 1, and running it again is safe. The lock ends with the process that holds it, also where that is killed. On macOS and Linux it is on the folder of the settings, and on Windows it is a file `settings.json.hive-lock` beside them, which the system removes. Where the folder takes no lock, as on some networks, the command goes on and says so: run one at a time there. The harness and an editor take no such lock. Each command reads the settings again right before it puts its own file in their place, and leaves them where they changed, so only a change in the instant between the two is lost.

Undo gives the file as it was before setup where the file is still as setup left it. Where the person or the harness changed it since, undo takes out exactly Hive's entries, puts the person's status line command back, and keeps every other change. Where the harness wrote the file again in its own layout, undo gives the file in that layout, without Hive's entries: byte for byte the file before setup only where that file had the harness's layout already. Where the home holds no record of the profile, as after the home was removed, undo takes out Hive's hooks and leaves Hive's status line, since the person's command was in the record alone, and says what the person can do.

What of the file is Hive's shows by the program that an entry runs, and not by its words alone. A hook or a status line is Hive's where its program is a file with the name `hive`, or the one that the record of setup names, the words after it are those that setup writes, and nothing else stands in the line. A hook of the type `http` is Hive's where it posts to the address that setup writes, with a key of the form that the daemon draws in its header. A hook of another tool that ends in the words `hook claude-code`, and a line that wraps Hive's program in another command, are the person's: setup writes Hive's beside such a hook, undo leaves it byte for byte, and both say where it stands. Setup refuses a status line that wraps `hive statusline`, since Hive's status line would run it as the person's and so start itself. Undo changes nothing where the person put something around Hive's status line, and says so: their own command is in the record alone, which goes with undo. Where another command stands in the place of Hive's status line, or none, undo leaves that as it is, and says the person's own command and why it is not put back. Where the person took all of Hive's entries out by hand, the next setup says the command that the record of the earlier one holds, before its own record takes the place of that one.

Undo of a profile of the form `http` writes the file readable by its owner alone, as setup does, and then puts its rights back: its mode, or on Windows its owner and its DACL, protected or not as it was found, so that a DACL that was not protected takes what its folder hands down at the undo. Where the system refuses them, undo says which, and the file keeps the rights of its owner alone, or on Windows the DACL found where only the owner is refused. On macOS and Linux neither setup nor undo keeps the owner and the group of the file: the file that setup writes belongs to the account that ran it, as in the command form, and undo leaves it so. Once no profile of the home is of that form, the daemon forgets the key.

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
