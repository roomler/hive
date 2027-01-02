# Hive

Hive is a control plane for coding agents. It decides where each agent runs, on which account and at which model tier. It records what every agent does, and it shows the person the few places where they are needed. The agents themselves keep running inside existing harnesses, reached through adapters: Claude Code first, then every agent that speaks ACP, then oh-my-pi, with Codex, pi and OpenCode to follow.

**Status: Hive observes your sessions of Claude Code, and once you turn `steer` on it also launches and steers sessions of its own.** [Install it](docs/install.md) on Windows, macOS or Linux, and take it out again with one command. The release candidates up to `0.1.0-rc.4` only observe. What follows describes the main branch.

- **From the start.** Hive observes the sessions of Claude Code that you start as you always do, and changes nothing in them. In the terminal and in the browser you see each run as a tree of its agents, what every one of them does and costs, the conversations, and the limits of your accounts.
- **Once you turn it on with `hive steer on`.** You launch a session in a folder of a project, prompt it, interrupt it, stop it and answer what it asks, from the command line, the terminal UI or the web UI. Where the folder or the profile brings hooks, servers or plugins of its own, the first launch goes from the command line, which alone shows them and asks you. Hive acts in the sessions that it launched, and in no other:
  - Your file of rules can refuse a call of a tool, or hold it until you answer.
  - The sanitizer looks for the values in your vault and for known forms of secrets. A prompt or a call in which it finds one does not go on, and a result goes on masked. A secret that it does not recognise passes.
  - The router chooses the model and the effort of a launch. Budgets work once you set the router to `advise` or `enforce`: a budget can lower both, and one that is reached refuses the launch and each new worker. Until then, Hive refuses to launch a session to which a budget applies ([the three levels](docs/concepts/router.md#three-levels-of-control)).
- **Not yet.** No standing rule answers for you. A launch starts one session with your brief: there are no roles, swarms, workflows, planner, templates, schedules or loops. A session that ended is not taken up again, and no agent is rotated into a new session or to another account. The vault gives no secret to a session. Hive works with Claude Code alone, each machine stands alone, and there is no knowledge base.

The pages below describe the whole design, so they name much that is not built. The [build plan](docs/plan.md) says what each block brings, and the [table of the commands](docs/architecture.md#the-command-line) which of them the program has.

[CONTRIBUTING.md](CONTRIBUTING.md) says how a change is made.

## The problem

One prompt in a terminal now starts a tree of agents: a coordinator, its workers, and sometimes their workers. Three things go wrong at that point.

1. **Nobody can see the tree.** The terminal shows one conversation. Which worker is running, on which model, at what effort, with a warm or a cold cache, at what cost, and whether it waits for the person: all of that exists on disk and none of it is on screen.
2. **Work cannot follow the person from one account to another.** A session belongs to the login it started under. When a limit runs out or a client's account is required, continuing somewhere else is a rescue operation done by hand.
3. **Everything runs at the most expensive setting.** One machine-wide setting decides model and effort for the coordinator and for every worker, whatever the work is. On one measured day, all 3,049 model requests of a run went out at the highest effort level. See [the worked example](docs/examples/content-production.md).

Each of these can be patched, and has been: a status line that counts down the cache, a guard that makes exits wait for a handoff, a tool that rebuilds context after an account change, a coordinator skill with its own mailboxes. The patches work. They also compute the same facts in several places, depend on one harness's private interfaces, and run on one machine. Hive is the same ground covered once, on documented surfaces, for more than one harness.

## The idea

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TB
    P(["person"]) --> C["COCKPIT<br/>CLI · terminal UI · web UI"]
    C --> H["HIVE DAEMON<br/>planner · router · orchestrator · inbox · event log"]
    H -- "launch · steer · rotate<br/>through adapters" --> X["HARNESSES<br/>Claude Code · oh-my-pi · Codex · pi · OpenCode"]
    X -. "events" .-> H
    X --> M["model providers"]
    P -. "or types into a harness, as today" .-> X
```

- **The harness keeps the agent loop.** Hive never calls a model to do the work. It starts, observes, steers and continues sessions in harnesses that already do that well.
- **Every session becomes part of a picture.** A run is drawn as a tree of agents. Each card shows placement, cache state, progress, time and cost, and opens into the tools, servers, connectors and scripts the agent used. The numbers add up from a single model request to the whole run.
- **The agents of the work start from a plan.** Before the first agent of the work starts, a planner matches the request to a definition, checks what the run will need, and asks the person only where the brief has gaps. For known work that is a lookup, and no model is called.
- **Code before models.** What a rule, a script or a query can settle is settled there. A model is called for judgement.
- **Secrets stay out of prompts.** Prompts carry handles. A sanitizer, which is code, stands at every door a value could still come in through.
- **Agents outlive sessions.** When a context fills, a cache goes cold or an account runs out, the agent rotates into a fresh session and keeps its name, its brief, its tasks and its workspace.
- **Placement is a decision with a reason.** A router chooses harness, tier, account and node from stated rules, and records why.
- **Questions come to one inbox**, ordered by what waiting costs.

## Read the design

| Document | What it holds |
|---|---|
| [Install](docs/install.md) | download, check, install, the first look, an upgrade and the way out, on each system |
| [Switching the old tools off](docs/switching-off.md) | the tools that Hive replaces: what to see first, how each is switched off, and the way back |
| [Glossary](GLOSSARY.md) | every term, with one meaning each |
| [Concepts](docs/concepts/README.md) | the map, and one short page per concept |
| [Architecture](docs/architecture.md) | principles, the system, how a session reaches Hive, code layout, phases, decisions |
| [Build plan](docs/plan.md) | 71 blocks of work in waves, each a ticket with its own estimate, written as if Hive were building Hive |
| [Testing](docs/testing.md) | the layers, the test kit, the three operating systems, real nodes, and what no test covers |
| [Later](docs/later.md) | designed for and not built: several people, teleport, remote control |
| [Contributing](CONTRIBUTING.md) | how a change is made: the commands, one change for one block, and who owns which path |
| [Example: an engineering programme](docs/examples/engineering-program.md) | a month-long, eighteen-phase rework tracked in one ticket, mapped onto Hive |
| [Example: a content production run](docs/examples/content-production.md) | one cartoon episode from script to finished film, with a measured day: 35 sessions, 3,049 requests |

Ten minutes: read [Run](docs/concepts/run.md), [Agent](docs/concepts/agent.md), [Rotation](docs/concepts/rotation.md), [Router](docs/concepts/router.md), [Needs you](docs/concepts/needs-you.md) and [Cockpit](docs/concepts/cockpit.md).

Added in the second review: [Planner](docs/concepts/planner.md), [Sanitizer](docs/concepts/sanitizer.md), [Template](docs/concepts/template.md), and the [knowledge graph](docs/concepts/knowledge-base.md#relations-and-the-knowledge-graph).

## The order of work

| Phase | Builds | Useful because |
|---|---|---|
| 1 · **See** | observe sessions the person already runs; the cockpit; cost; the router in shadow mode | the tree becomes visible with no change of habit |
| 2 · **Steer** | rotation, accounts and limits, placement for workers, budgets, the inbox, the sanitizer | the patch-work can be switched off piece by piece |
| 3 · **Launch** | runs with a planner in front, swarms, workflows, templates, loops, schedules | work can start without a person at a terminal |
| 4 · **Spread** | nodes and landscapes with their view, more harnesses | work runs on the machine that can reach what it needs |
| 5 · **Know** | knowledge base and its graph, memory, brokered secrets | a new session starts from what earlier ones learned |

Each phase has to be in daily use before the next one is switched on. An earlier attempt at this project grew too large to finish, and that rule is the answer to it. It has two exceptions: the days of use of phase 3 [may run inside those of phase 2](docs/plan.md#days-of-use-that-overlap), and two blocks of phase 3, for the conversation with a live session, [wait for no phase](docs/plan.md#two-blocks-that-wait-for-no-phase). Phases 4 and 5 are [postponed](docs/plan.md#postponed-phases). The [build plan](docs/plan.md) cuts the phases into blocks of work with an estimate each. Building runs one phase ahead of that rule, but for phase 3: its blocks [are built from the contract freeze on](docs/plan.md#phase-3-is-built-before-phase-1-is-accepted), and the phase is switched on no earlier for that.

## What Hive is not

- Not a harness: no agent loop, no tool set, no compaction scheme of its own.
- Not a model proxy. Nothing sits between a harness and its provider by default.
- Not a way to share, pool or relay subscription logins. A login stays where its vendor put it.
- Not a terminal multiplexer, a chat client with a model of its own or a general telemetry dashboard. The person talks through Hive with the sessions that it launched.

## Shape

One Rust binary with modes: a daemon, a node agent, a terminal UI and a CLI. The daemon serves an HTTP API, a web UI and Hive's own tools for agents over MCP. It keeps its history in an embedded database and its definitions in files under version control. The [architecture](docs/architecture.md) has the details and the [decisions](docs/architecture.md#13-decisions).

## Licence

MIT. See [LICENSE](LICENSE).
