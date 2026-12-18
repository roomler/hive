# Testing

How Hive is tested: what each kind of test asks, what stands in for a harness and a model, how the three operating systems and real nodes take part, and what no test can show.

This page belongs to the [build plan](plan.md). Every block of the plan names its tests by the layers below. Decisions D23 and D24 of the [architecture](architecture.md#13-decisions) are spelled out here. What blocks B01 to B06 built, the checks of a change and the test kit among them, is described as it is. The rest of the page is the plan.

- [The idea](#the-idea)
- [The layers](#the-layers)
- [The test kit](#the-test-kit)
- [Integration and end to end](#integration-and-end-to-end)
- [The three systems](#the-three-systems)
- [Real machines](#real-machines)
- [What runs when](#what-runs-when)
- [The coverage ledger](#the-coverage-ledger)
- [No model in a test](#no-model-in-a-test)
- [What no test covers](#what-no-test-covers)
- [Acceptance](#acceptance)

## The idea

Hive is a control plane. It computes little of its own and stands between many things it does not own: harnesses, models, operating systems, a tracker, networks. Three properties of the design decide how it is tested.

**Events are the spine, so a recorded run is a test.** Every view is computed from the [event](concepts/event.md) log. A log that was recorded once can be fed to any projection again, and the result compared with a stored one. A twelve-hour run with thirty-odd workers replays in under a minute and costs nothing.

**A harness is reached through one contract, so a harness can be played.** The test kit holds a program that behaves as a [harness](concepts/harness.md) does: it calls hooks, writes a transcript, reports usage and obeys a stop. What a model would have decided is written in a scenario file. A swarm with a coordinator and four workers then runs in seconds, calls no model, and gives the same result twice.

**The machines that matter cannot be reached from a development machine.** A laptop under endpoint protection, a VPN that carries all traffic, a server nobody is logged into: this is where "it works" is decided. They are reached as real nodes, through a carrier that already reaches them, from phase 1 on.

| Kind of code | Examples | Tested by |
|---|---|---|
| a pure core | the router's matcher, cost arithmetic, the state of a workflow, the sanitizer's matcher | properties, replay, mutation testing |
| an edge to another program | a harness adapter, the tracker, a carrier, the updater | one contract suite against a fake that answers like the real program, and a canary against the real one |
| a surface | the command line, the terminal cockpit, the web UI | snapshots, components, and flows against a real daemon |
| the whole | a run from its trigger to a merged change | end-to-end scenarios on the three systems, the selftest on real nodes, and daily use |

## The layers

A block names each of its tests by one of these layers.

| Layer | Asks | Uses | Runs |
|---|---|---|---|
| `static` | is a generated or checked file what its source says | linters, the OpenAPI document, the ownership map, the ledger | on every change |
| `unit` | does one type or one function keep its rules | nothing outside the crate | on every change |
| `property` | does a rule hold for every input | generated inputs | on every change |
| `contract` | does every implementation of an interface behave the same | one suite per interface, run against each implementation | on every change |
| `replay` | does a recorded run still give the same views | golden logs | on every change |
| `snapshot` | is what a person sees unchanged | stored output of the command line, the terminal cockpit and the API | on every change |
| `component` | does one part of the web UI show its data | fixtures | on every change |
| `integration` | do real parts of Hive work together | a real daemon and a real database, with fakes only where Hive ends | on every change, on the three systems |
| `end to end` | does the binary, as shipped, do what a person asked | the scenario runner and the fake harness | on every change for the parts it touches, all of them before a merge |
| `node` | does it hold on a machine that no runner resembles | `hive-selftest` across the test landscape | for a release candidate, for a block with the label `nodes`, at every acceptance |
| `live` | does it hold against a real harness and a real model | one small session a night under a cap, and the acceptance run of each phase | nightly, and once per phase |
| `soak` | does it hold for a week | a simulated week through a real daemon | nightly |
| `fuzz` | does a parser survive what another program wrote | every parser of input that Hive did not write | nightly |
| `mutation` | would a test notice if the code were wrong | the pure cores | nightly |

A property test of any crate runs from the one configuration of `hive-core`, `strategy::config()`: a fixed seed and no file of failures, so that a failure in CI is the same failure on every machine. The generators of `hive-core` make values of every type, events of every kind that keep every rule, and texts of events that a reader keeps unread. They are there for the tests of every crate behind the feature `testing` of `hive-core`, and a crate draws the events of its tests from them rather than making its own. A crate turns the feature on under its `[dev-dependencies]` alone, so that the release binary is built without it, and the test kit, from which nothing but a test is built, is the one exception ([The test kit](#the-test-kit)).

The router holds to its input by a scan as well. `crates/hive-router/tests/pure.rs` reads every source of the router but its contract, comments included, word by word, and fails on a word that reads a clock, a file, the environment, a thread or a process, keeps a value from one call to the next, or brings in a hash map or a floating point number. The properties of its rules then hold that two calls on one input give one answer.

A snapshot holds what its block builds, and not what other blocks add to a shared file. The completions of the command line are the case of it. The table of the commands, `crates/hive/src/cli/mod.rs`, is shared: a block adds the line of its own command there. The snapshots of the four shells under `crates/hive/fixtures/cli/completions/` hold the scripts that the engine writes from a fixed table of their test, a few commands of each kind that the table knows, so a change of the engine or of `clap_complete` shows in them, and a command that a block adds to the table changes none of them. The table of the binary is held by what each script offers: at the place of each listed command, the script of each shell offers its name, every word that it declares and the values of each closed list where that shell offers values, and no script names a hidden command or a shim. The module doc of `crates/hive/src/cli/words/complete.rs` says the same.

How many of each the blocks of the plan name. Each stands for a suite, not for a single case.

<!-- generated:tests -->
| Phase | static | unit | property | contract | replay | snapshot | component | integration | end to end | node | live | soak | fuzz | mutation | all |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **0 · Foundations** | 4 | 2 | 3 | 2 |  |  |  | 3 | 1 |  | 1 |  |  |  | 16 |
| **1 · See** | 2 | 7 | 9 | 2 | 4 | 3 | 2 | 16 | 9 | 3 | 2 | 2 | 2 | 2 | 65 |
| **2 · Steer** |  | 10 | 11 | 1 | 1 | 1 | 1 | 12 | 9 | 1 | 2 |  |  | 3 | 52 |
| **3 · Launch** | 1 | 6 | 6 | 1 | 2 | 1 | 1 | 9 | 10 | 1 | 1 |  |  | 1 | 40 |
| **4 · Spread** |  | 3 | 4 | 2 | 1 | 1 | 1 | 8 | 5 | 6 | 3 |  |  |  | 34 |
| **5 · Know** |  | 4 | 4 |  |  | 1 | 1 | 4 | 4 | 1 | 1 |  |  | 1 | 21 |
| **All** | **7** | **32** | **37** | **8** | **8** | **7** | **6** | **52** | **38** | **12** | **10** | **2** | **2** | **7** | **228** |
<!-- /generated:tests -->

## The test kit

`hive-testkit` is a crate for tests only. It is never linked into the release binary. Its first version is block B06, built before the contract freeze, because every later block is tested with it.

The same holds for every feature of a crate of the Cargo workspace, such as `testing` of `hive-core`, which holds the generators of the property tests: a feature is for tests, a manifest names it under `[dev-dependencies]` alone, and no crate turns a feature on by default. `node plan/owners.mjs lint` holds both, and refuses a manifest that names a crate of Hive with a feature under `[dependencies]` or `[build-dependencies]`, or that has a `default` other than `default = []`. Both hold only because the manifest of the Cargo workspace names `resolver = "3"` in `[workspace]`, which keeps the features that a crate names under `[dev-dependencies]` to the builds of its tests, and the same check refuses a manifest of the Cargo workspace that names no resolver, resolver `"1"` or one that it does not know. The test kit is the one crate that the check lets name a feature of a crate of Hive under `[dependencies]`, since nothing but a test is built from it: it names `hive-adapter` with the feature `suite` there, and `suite` turns on `testing` of `hive-core`. Cargo turns a feature on for every crate of one build, so a build meant to be free of the features of tests leaves the kit out: the recipe `rust` of the justfile builds the Cargo workspace with `--exclude hive-testkit`, and the release binary is built alone, with `-p hive` (B22).

| Part | Stands in for | Block |
|---|---|---|
| **the fake harness** | a harness and its model. It plays a script, which the runner makes for each session of a scenario file: hooks of both types, the status line, the JSON stream, a transcript, telemetry, launch flags, a follow-up prompt, an interrupt, a stop and a resume. It plays the cases of Claude Code as well, each one process of that harness from its start to its end, through the hooks and the status line of its own settings file and in the orders of arrival that the harness gives, and where its variables say so it writes their transcripts and posts their telemetry as OTLP logs in JSON to an endpoint on loopback | B06 |
| **golden logs** | a day of real work. A folder of two text files: a recorded sequence of events, and what every view shows at named places of it, in the format of the mock API server. The kit has eight, each played from its scenario: the four sample runs of the reviewed cockpit mock, the sample `cache`, which no page shows and which holds the prompt cache of one session through its life, the sample `forty`, a live run of forty agents three levels deep for the execution graph, and two small logs of its own, `permission` and `project-moved` | B05, B06 |
| **the scenario runner** | a person at a terminal. It plays a scenario two ways. On the bench, in the test's own process and on the scenario's clock, into a golden log. Live, against a server on a temporary home and a port that the system hands out, the mock API server until the daemon takes its place: it starts each fake session as a process, drives the command line and the API, and ends every process that it started | B06 |
| **the simulated clock** | waiting. The expiry of a cache, a limit window, a wait of fourteen days and a week of schedules pass in milliseconds | B04 |
| **the in-memory store** | the database, where a test is about something else | B04 |
| **the mock API server** | the daemon, so that the three surfaces are built before it exists | B05 |
| **the pseudo-terminal** | the terminal of a person, for a script that drives a harness made for one. The program `hive-pty` starts a program in a pseudo-terminal, ConPTY on Windows and one of the system elsewhere, passes its own input to it as keys and writes the screen raw to its output. The end of its input ends the program and every process that the program started, and so does the end of `hive-pty` itself, by a job object on Windows and a process group and a guard of it elsewhere, as its module doc says | B06 |
| **the fault proxy** | a bad connection between two processes. It delays, drops, repeats and reorders, and never invents a message | B06 |
| **the scrubber** | the names in a real recording. It keeps the structure and the keys that its rules name, and replaces every other key and every text, path and name | B06 |
| **the conformance suites** | the question "does this adapter keep the contract". Every adapter has to pass both, each run by one line: `adapter_suite!` of `hive-adapter`, and `harness_suite!` of the kit, whose seven tests of control start the program of the fake harness, and whose two tests of observing play the script of the suite on the engine in the test's own process. Today the adapter of the kit's own fake harness is the one that runs both, since the program of the fake harness speaks the native dialect alone. The adapter of another harness passes them once the program speaks its dialect, a change to the kit that the block of that adapter asks for with a [contract change](../CONTRIBUTING.md#a-contract-change), made in the name of B06 | B04, B06 |
| **fakes of other products** | a tracker's API, a carrier's command line, an ACP agent, a release list, a VPN and a tunnel that can be switched off | B25, B48, B54, B56, B58, B60 |
| **the node runner and `hive-selftest`** | a hosted runner, where it resembles no real machine | B25 |

Three rules hold for everything built on it.

- No test calls a model or needs a network. The two exceptions are named in [No model in a test](#no-model-in-a-test).
- No fixture holds a real name, path or value. A recording of a real session enters the repository only through the scrubber, and a check fails on a fixture that still holds a home path or a known name.
- No test waits for real time. What a scenario waits for passes on the simulated clock, and nothing that a test plays reads the clock of the system. A test that waits for another process or for a socket waits within the timeout of a socket, a channel or a condition, and its failure names what did not come. A test that waits for what nothing signals, such as the end of a process or a line that a process writes to a file, looks again after each short pause, a sleep by another name, until a deadline read from the real clock: it goes on at the first look that finds what it waits for, and a wait bounded at 60 s gives up after 60 s on every system, so that a failure that names the bound is true. One helper of the process layer of the kit, `hive_testkit::runner::process::Deadline`, reads the real clock, for a deadline alone, in the kit and in the tests of other crates alike: the bound of a wait, or a time that a test holds, as the minute within which the bench plays the twelve hours of `ep-7`. Clippy refuses every other reading of it and `std::thread::sleep`. The mock API server, of block B05, still counts instead: two waits of its tests in `mock_api/serve.rs`, and the wait of its check for the place of a stream that a client reset, in `mock_api/check.rs`, are bounded by a count of their pauses, and the watch of its client holds a connection to its wait by a count of ticks, so a busy machine makes each of them last longer than its bound.

### A scenario

A scenario is a file under `crates/hive-testkit/scenarios/`. The fake harness plays the sessions, the runner drives Hive from outside, and the end is compared with stored output. This one is a shorter form of the scenario `permission.yaml` there:

```yaml
scenario: 1
name: a worker asks for a permission, the person allows it from the command line, and the call runs
clock: simulated
start: 2030-01-07T08:00:00Z
sessions:
  - id: coordinator
    plays:
      - prompt: "Deliver the ticket."
      - spawn: developer                       # the harness's own way of starting a worker
      - usage: { input: 1200, cache_read: 48000, output: 900 }
      - wait: workers
      - stop
  - id: developer
    parent: coordinator
    plays:
      - prompt: "Run the tests and push."
      - tool: { name: Bash, input: "cargo test", takes: 40s }
      - permission: { tool: Bash, input: "git push", decided: allow }   # at the answer
      - stop
hive:
  - when: developer.permission
    kind: needs_you.raised
    session: developer
  - when: "+1m"
    kind: needs_you.answered
    session: developer
drive:
  - when: "+1m"
    run: hive answer 1 yes
expect:
  inbox: empty
```

| Key | Says |
|---|---|
| `scenario` | the version of the format. A build reads every version that a build ever read |
| `name`, `clock`, `seed`, `start` | what the scenario shows, in one sentence, the simulated clock, the seed of every value that the play draws, and its start in UTC |
| `world` | the installation, each name in it invented: the home node, the person, the zone, the projects with their parents and their moves, the accounts in their order, and the other nodes |
| `runs` | each run with its project, its goal and its trigger: a `prompt`, a `schedule` or a `ticket`, the ticket where it has one, and its shape where its start names one, as the workflow that a schedule names |
| `sessions` | what each session plays, in order: `prompt`, `spawn`, `usage`, `tool`, `permission`, which the harness decides, `allow` or `deny`, where its `decided` says so, after the entry `needs_you.answered` of `hive` that answers the item about it, `question`, `work` for many requests and tool calls at once, `rotate`, `limit`, `compact`, `status`, `pause`, `wait` for its workers, a follow-up, an interrupt or a stop, `stop` and `end`. A session names when it starts, and its parent, its run, its harness, its version, its model, its node and its surfaces where they are not the defaults, and `count` with `every` makes one entry stand for many |
| `parts` | lists of plays with slots, which the play `part` uses as often as it says. Each play of a part is held to the form of a play where it is written, a part that no session uses as well |
| `hive` | each event that Hive writes itself, by its kind, its place, and the session or the run that it is about. An entry of `run.started`, `needs_you.raised` or `needs_you.answered` may leave its data out, and the play makes it from the rest of the scenario. Without data, a `needs_you.raised` about a session raises an item about its latest ask that has none, and a `needs_you.answered` about a session answers its latest item that has no answer. A `permission` that is `decided` and whose item no answer reaches is refused, and so is an answer that reaches one that is not. Every other kind gives its data, with slots for the ids that the play makes |
| `drive` | what drives Hive from outside at a place: a command of the command line, a call of the API, or a follow-up, an interrupt or a stop sent to a session. The first wait of a session for a follow-up, an interrupt or a stop, across the generations of its agent, takes the first drive of that kind to it in the order of the places, and so on, so the drives of one session and kind are written in the order of their times, and a file that writes them otherwise is refused with the line of the drive. A follow-up or an interrupt that no wait takes is refused. A stop that no wait takes ends its session at its place, and no later generation of it starts. A command line and a call of the API change nothing on the bench, where no daemon runs: what they make Hive write is an entry of `hive` |
| `checkpoints` | the places where the golden log states what every view shows |
| `expect` | the golden log of the play, the inbox at the end, and the file of what `hive tree` prints, a snapshot that a test of a live play holds what the command line printed to |

A place is a time after the start, as `+1h30m`, or a play of a session, as `developer.permission`, and `finish.rotate#9` for the ninth of its kind. The module `hive_testkit::scenario` gives the whole format: its module doc and its types the keys and what Hive writes, and the module doc of `scenario::expand` what each play becomes, the one order, and what a wait and an answer take. The four sample runs of the cockpit, `export-214`, `ep-7`, `nightly-import` and `ep-8-plan`, are scenarios of this format, and their golden logs hold the numbers of their pages. The bench plays the twelve hours of `ep-7` in seconds.

### Planted values

The test for a leak is a search. A scenario plants known values at every door of the [sanitizer](concepts/sanitizer.md): a tool result, a typed prompt, a handoff, a file read. Afterwards the store, the logs, the telemetry export, every API route and every page of the web UI are searched for them. One hit fails the test. The same search runs over everything Hive wrote during the week of real work that accepts phase 2.

## Integration and end to end

Two layers carry most of the weight, and the plan's own check refuses a block of phase 1 or later that names neither.

An **integration** test joins real parts of Hive: the handler with the daemon, the daemon with the database, the home with a node agent. Only what lies outside Hive is a fake. Most of them also run with the other side down, slow and restarted, because that is where a control plane fails.

An **end-to-end** test uses the binary as it is shipped. It is installed or started as a person would start it, driven from outside through the command line, the API or a browser, and judged by what a person would see. The harness is the fake one. These are the end-to-end tests the blocks name:

<!-- generated:endToEnd -->
| Phase | Block | End-to-end test |
|---|---|---|
| 0 | [B07](https://github.com/roomler/hive/issues/7) · Walking skeleton and the contract freeze | The fake harness, the shim, the daemon and the command line in one scenario on the three systems. |
| 1 | [B12](https://github.com/roomler/hive/issues/12) · Claude Code adapter: hooks and status line | Setup, a scenario with sub-agents and a permission request, the tree on the command line, undo. |
| 1 | [B14](https://github.com/roomler/hive/issues/14) · Daemon and API server | A scenario through the command line against a daemon started at logon, on the three systems. |
| 1 | [B15](https://github.com/roomler/hive/issues/15) · Command line | A script that reads `hive status --json` and `hive cost --json` during a scenario and checks the totals. |
| 1 | [B16](https://github.com/roomler/hive/issues/16) · Terminal cockpit | A scenario runs while the cockpit is open. The final frame equals the snapshot. |
| 1 | [B17](https://github.com/roomler/hive/issues/17) · Web shell and the Cockpit tab | Browser flows against a real daemon on golden logs, in three engines, on the three systems for one engine. |
| 1 | [B18](https://github.com/roomler/hive/issues/18) · Execution graph tab | Browser flows on golden logs and on a live scenario. |
| 1 | [B22](https://github.com/roomler/hive/issues/22) · Release v0: builds, per-user install, `hive doctor` | Install, doctor, scenario and undo on clean runners of the three systems, for every release candidate. |
| 1 | [B25](https://github.com/roomler/hive/issues/25) · Test landscape and `hive-selftest` on real nodes | The selftest on hosted runners of the three systems. |
| 1 | [B26](https://github.com/roomler/hive/issues/26) · Accept phase 1 · See | The recount against Hive on the acceptance run and on every sample log. |
| 2 | [B28](https://github.com/roomler/hive/issues/28) · Interceptor: one handler, one ordered rule list (hive-rules) | A scenario in which a scheduled prompt meets a cold large session and is held. |
| 2 | [B30](https://github.com/roomler/hive/issues/30) · Sanitizer at the doors Hive owns | A scenario that plants a value in a tool result, a typed prompt, a handoff and a file read, and then searches the store, the logs and the telemetry export for it. |
| 2 | [B32](https://github.com/roomler/hive/issues/32) · Claude Code adapter: launch, steer, carry over | A scenario: launch with a role, a permission answered from outside, a follow-up, a stop. |
| 2 | [B33](https://github.com/roomler/hive/issues/33) · Inbox: needs-you items, ranking, answers, standing rules | A scenario with a permission, a rule that answers it, and a second that waits for the command line. |
| 2 | [B35](https://github.com/roomler/hive/issues/35) · Rotation: handoffs, packs and policy | The scenario of the worker that rotates nine times. |
| 2 | [B36](https://github.com/roomler/hive/issues/36) · Router: enforcement for workers, budgets, escalation | A swarm-shaped scenario under a budget. |
| 2 | [B37](https://github.com/roomler/hive/issues/37) · Optimizer and proposals | Measure, find, propose, accept and commit on the fixture repository, from the command line. |
| 2 | [B38](https://github.com/roomler/hive/issues/38) · Cockpit for steering | Browser, terminal and command-line flows against a real daemon with fake sessions, on the three systems for the terminal and the command line. |
| 2 | [B40](https://github.com/roomler/hive/issues/40) · Accept phase 2 · Steer | The search for canary values across everything Hive wrote. |
| 3 | [B41](https://github.com/roomler/hive/issues/41) · Toolbelt over MCP (hive-mcp) | A scenario coordinator starts a developer through `agent_start`, sends it a message, and asks the person a question. |
| 3 | [B43](https://github.com/roomler/hive/issues/43) · Orchestrator: runs, swarms, worktrees (hive-orch) | The feature-delivery scenario with the fake harness, and its crash variants. |
| 3 | [B44](https://github.com/roomler/hive/issues/44) · Workflow engine | The phase workflow as a scenario, with a gate answered by a default and a wait of fourteen simulated days. |
| 3 | [B45](https://github.com/roomler/hive/issues/45) · Planner | `hive run` on a request with a gap: questions, plan, approval, first session. |
| 3 | [B46](https://github.com/roomler/hive/issues/46) · Templates and the verifier | The second-opinion sketch: a failing script stops the review, a passing one starts the reviewer. |
| 3 | [B47](https://github.com/roomler/hive/issues/47) · Schedules and loops | A schedule starts a workflow through the planner, on the simulated clock. |
| 3 | [B48](https://github.com/roomler/hive/issues/48) · Tracker: tickets as triggers, publishing to a ticket (GitHub first) | The real tracker's sandbox repository, nightly: label, run, comment, close. |
| 3 | [B49](https://github.com/roomler/hive/issues/49) · Analyser: diagnosis and proposals | A failing scenario run, the diagnosis, a proposal, its acceptance, and the next run on the changed definition. |
| 3 | [B50](https://github.com/roomler/hive/issues/50) · Cockpit for launching | Browser, terminal and command-line flows against a real daemon with fake sessions. |
| 3 | [B51](https://github.com/roomler/hive/issues/51) · Hive's own definitions: Hive builds Hive | The dry run of `block` in the sandbox repository, with the fake harness, nightly. |
| 4 | [B53](https://github.com/roomler/hive/issues/53) · Node agent: dial out, queue, forward | A scenario run with workers on two nodes. |
| 4 | [B55](https://github.com/roomler/hive/issues/55) · Connectors: tools that run where the system is reachable | A scenario agent on one node calls a tool that runs on a second node and reaches a fake system only that node can reach. The same with the route switched off in the middle. |
| 4 | [B59](https://github.com/roomler/hive/issues/59) · Landscape tab and `hive nodes` | Browser flows against a home with two nodes on one runner. |
| 4 | [B60](https://github.com/roomler/hive/issues/60) · Packages, service modes, signing and self-update | Install, doctor, upgrade and uninstall for every package on clean hosted runners. |
| 4 | [B61](https://github.com/roomler/hive/issues/61) · Placement across nodes and harnesses | A scenario run with two nodes and two harness families: a developer and its reviewer land on different families, and a node at its cap gets no further session. |
| 5 | [B63](https://github.com/roomler/hive/issues/63) · Knowledge base: entries, index and the navigator (hive-kb) | A scenario agent in a fresh session finds a decision through `kb_search` and reads it with `kb_get`. |
| 5 | [B65](https://github.com/roomler/hive/issues/65) · Memory: bounded, frozen, proposed and accepted | Propose, accept, and a fresh session that has the entry. |
| 5 | [B66](https://github.com/roomler/hive/issues/66) · Brokered connections and the tool gateway | A scenario agent queries a fake database through a brokered connection, followed by the search for the planted values across everything Hive wrote. |
| 5 | [B67](https://github.com/roomler/hive/issues/67) · Knowledge tab and the secrets view | Browser flows on a seeded daemon, and the no-value search over every route and page. |
<!-- /generated:endToEnd -->

## The three systems

Hive runs on Windows, macOS and Linux from the first release (decision D23). The patch-work ran on one system, with one machine's paths inside it. That is not repeated.

| | Linux | Windows | macOS |
|---|---|---|---|
| **Built for** | x86_64 and aarch64, against glibc | x86_64 | arm64 |
| **Oldest version** (phase 1) | glibc 2.35, as Ubuntu 22.04 has it: built and run there | Windows 10 22H2 and Windows 11, with the C runtime linked in: run on Windows Server 2022 and 2025 | macOS 15 and later, as the hosted runners run it. The binary is built for macOS 14, which no hosted runner has any more, and the floor says 14 once a node of B25 runs it |
| **Every change** | built and tested | built and tested | built and tested |
| **Install for one user, no admin rights** (phase 1) | an archive and a systemd user unit | an archive and a scheduled task at logon | an archive and a LaunchAgent |
| **Packages** (phase 4) | `.deb`, `.rpm`, an archive | an installer for one user and one for the whole machine | a signed and notarised package |
| **A node nobody is logged into** (phase 4) | a systemd system unit | a service | a LaunchDaemon |
| **Secrets at rest** | the secret service, or an encrypted file on a server without a desktop | the credential store | the keychain |
| **Signed** (phase 4; until then a release ships unsigned) | checksums and a build attestation, from phase 1 | a code signature | a signature and notarisation |

Packages, service modes and updates follow what Roomler's daemon already does on the three systems. The paths differ, the shape does not.

The rules that keep a change from working on one system only:

- **Every change is built and tested on all three** before it merges. A test that is skipped on a system says why, in the ledger.
- **Every integration and end-to-end test runs on all three**, unless its block says otherwise. Starting and stopping processes, paths, the loopback port and file locking are where the systems differ, and those are the tests that touch them.
- **One process layer.** Starting a session, ending a tree of processes and attaching to a session that outlived its parent are written once per system behind one interface, and tested on each.
- **Paths are values, not strings.** Drive letters, UNC paths, WSL paths, file systems without case and `/private` prefixes are test cases of the ingest, not surprises.
- **No shell by default.** A script step runs its command without a shell unless the definition asks for one. The default shell differs on the three systems.
- **Install checks on clean runners.** For every release candidate: install, `hive doctor`, a scenario, undo, and a list of files before and after.
- **Each phase is accepted on all three.** The person uses one of them every day. The other two are used through the test landscape.

What differs per system, by block:

<!-- generated:systems -->
| Block | What differs |
|---|---|
| [B02](https://github.com/roomler/hive/issues/2) · CI on three systems | Windows: the default shell differs between runner images, so each step names its shell.<br/>macOS: arm64 runners. Intel is not a target, as for Roomler's daemon.<br/>Linux: x86_64 and aarch64 on hosted runners, built against glibc. |
| [B06](https://github.com/roomler/hive/issues/6) · Test kit: fake harness, golden logs, scenario runner (hive-testkit) | Windows: starting and stopping a child process and its children differs from the other two. The runner uses one process layer for all three and tests it on each.<br/>All: a temporary home per test, and a port the system hands out. |
| [B08](https://github.com/roomler/hive/issues/8) · Event store on SQLite (hive-store) | Windows: a file another process holds open cannot be replaced, so backup and migration copy and swap with retries. Endpoint protection scans the journal file, and the ingest rate is measured with it on a real node (B25).<br/>macOS and Linux: durable writes differ per file system. The kill test runs on the default file system of each hosted image.<br/>All: a home directory on a network share is detected and refused. |
| [B09](https://github.com/roomler/hive/issues/9) · Ingest and the run tree | Windows: paths without case, drive letters, UNC and `\\wsl$` forms. A path inside WSL and its Windows form are one place only when they are the same files.<br/>macOS: a file system without case by default, and `/private` prefixes.<br/>Linux: symbolic links and bind mounts in containers. |
| [B12](https://github.com/roomler/hive/issues/12) · Claude Code adapter: hooks and status line | Windows: starting a process per hook is slow under endpoint protection, which is why the HTTP type comes first. Settings paths with spaces and non-ASCII characters. No dependence on an execution policy.<br/>macOS: an unsigned binary started by another program is stopped by the system's quarantine. The release is signed (B60).<br/>Linux: servers with no desktop session. Nothing here may need one.<br/>WSL: a harness inside WSL has a Hive of its own until phase 4. Then it is a node. |
| [B13](https://github.com/roomler/hive/issues/13) · Claude Code adapter: telemetry receiver and transcript importer | Windows: a file the harness holds open is read with sharing flags that never block its writes. Change notices can be late, so the follower also polls.<br/>macOS and Linux: change notices behave differently per file system. The follower is tested on the default of each hosted image. |
| [B14](https://github.com/roomler/hive/issues/14) · Daemon and API server | Windows: binding to loopback avoids the firewall prompt. A scheduled task at logon needs no elevation.<br/>macOS: a LaunchAgent runs in the person's session. Nothing here needs a LaunchDaemon.<br/>Linux: a systemd user unit ends at logout unless lingering is on. `hive doctor` says so. |
| [B16](https://github.com/roomler/hive/issues/16) · Terminal cockpit | Windows: the old console has no true colour and other key codes. The pseudo-terminal smoke runs under ConPTY.<br/>macOS: the default terminal has 256 colours.<br/>Linux: a multiplexer and a remote shell change what a key sends. |
| [B22](https://github.com/roomler/hive/issues/22) · Release v0: builds, per-user install, `hive doctor` | Windows: an unsigned program that another program starts on every tool call is what endpoint protection stops first. Long paths are off by default, and `hive doctor` says so.<br/>macOS: a download is quarantined until it is notarised. Apple silicon only.<br/>Linux: built against an old enough glibc to run on the oldest supported distribution, on x86_64 and aarch64. |
| [B25](https://github.com/roomler/hive/issues/25) · Test landscape and `hive-selftest` on real nodes | Windows: a command passed through the carrier is one quoted argument, and its shell is PowerShell. A locked-down laptop may forbid scripts, so the selftest is the binary and nothing else.<br/>macOS: a node under device management may ask for approval the first time a program runs.<br/>Linux: nodes with no session and no desktop.<br/>WSL: a Windows machine with WSL counts as two nodes. |
| [B29](https://github.com/roomler/hive/issues/29) · Vault: handles, backends and the matcher for known values (hive-vault) | Windows: the credential store limits the size of an entry.<br/>macOS: the keychain asks the person the first time a new binary reads an entry, and again after an update unless the binary is signed with the same identity.<br/>Linux: a server with no desktop has no secret service. The encrypted file is the backend there. |
| [B32](https://github.com/roomler/hive/issues/32) · Claude Code adapter: launch, steer, carry over | Windows: a job object ends a process tree. A console program started without a console must not open a window.<br/>macOS and Linux: process groups, and a session that outlives its parent needs a session of its own.<br/>All: the harness's stream is read line by line, and a line may be megabytes long. |
| [B43](https://github.com/roomler/hive/issues/43) · Orchestrator: runs, swarms, worktrees (hive-orch) | Windows: a worktree cannot be removed while a process holds a file in it, and paths over 260 characters fail unless long paths are on. Cleanup retries and says what holds the file.<br/>macOS: a file system without case can collide two branch names.<br/>Linux: nothing particular. |
| [B46](https://github.com/roomler/hive/issues/46) · Templates and the verifier | A script's command is run without a shell unless the definition asks for one, since the default shell differs on the three systems. |
| [B47](https://github.com/roomler/hive/issues/47) · Schedules and loops | Windows and macOS: laptops sleep, and a timer does not fire while asleep. The wall clock is compared on waking.<br/>Linux: servers do not sleep, but a container can be frozen. |
| [B53](https://github.com/roomler/hive/issues/53) · Node agent: dial out, queue, forward | Windows: a corporate proxy with its own certificate authority is in the system's trust store, not in a bundled one. A locked-down laptop may allow outbound connections only through that proxy.<br/>macOS: a node that sleeps closes its connection. Reconnection is the normal path.<br/>Linux: a node in a cluster has no session and no home directory to speak of. The data directory is given explicitly.<br/>WSL: a Windows machine with WSL is two nodes. |
| [B56](https://github.com/roomler/hive/issues/56) · Generic ACP adapter (hive-acp) | Agents are started as child processes with pipes. On Windows some of them are scripts behind a launcher, and the adapter starts the launcher the vendor documents. |
| [B60](https://github.com/roomler/hive/issues/60) · Packages, service modes, signing and self-update | Windows: the installer for one user must not ask for elevation. A service runs as the system account and has no profile of the person.<br/>macOS: notarisation takes minutes and can fail for reasons outside the build. A LaunchDaemon has no access to the person's keychain.<br/>Linux: a system unit and a user unit differ in where the data lives. Lingering is needed for a user unit to outlive a logout. |
<!-- /generated:systems -->

WSL is treated as a node of its own. A Windows machine with WSL is two nodes.

## Real machines

Hosted runners are clean machines with admin rights and an open network. The machines that decide whether Hive works are not. Decision D24 brings them into the tests: a **test landscape** of real nodes, reached through Roomler, which already reaches them.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    J["just nodes-check<br/>at the home, or in a script step"] --> R["node runner<br/>in the test kit"]
    R -- "the carrier's command line:<br/>list nodes · run one command" --> N1["a laptop of each system"]
    R --> N2["a locked-down<br/>corporate laptop"]
    R --> N3["a node nobody<br/>is logged into"]
    R --> N4["a throwaway<br/>virtual machine"]
    N1 & N2 & N3 & N4 -- "one JSON report each,<br/>names replaced" --> T["a table of cells<br/>on the ticket"]
```

### The test landscape

It is a [landscape](concepts/node-and-landscape.md) file under `~/.hive/landscapes/`, kept by the person. It lists test nodes by the names the person gave them, with tags: the system, the kind of session, the network, managed or not. The repository holds an example without names.

Two kinds of nodes take part.

| Kind | Is | Used for |
|---|---|---|
| a node in daily use | a machine of the person's own that somebody works on, in an organisation of the person's own | everything that leaves the machine as it was |
| a throwaway virtual machine | a machine that can be reset, in an organisation kept for that | uninstall, restart, sleep and wake, a full disk, an update that is withdrawn |

A test node carries the tag `hive-test`, and one tag of each of the keys below. A tag of one of these keys with another value is refused, so that a typing error never drops a node out of its cell unseen. The repository's example is [`landscape.example.toml`](testing/landscape.example.toml).

| Tag | Values | Says |
|---|---|---|
| `system:` | `windows`, `macos`, `linux`, `wsl` | its system, which decides its shell and its release |
| `arch:` | `x86_64`, `aarch64` | its architecture |
| `session:` | `desktop`, `none` | whether somebody is logged into it |
| `network:` | `open`, `proxy`, `vpn` | its own path out: open, through a proxy that inspects TLS, or a VPN that carries all traffic |
| `managed:` | `yes`, `no` | whether an organisation manages it |
| `use:` | `daily`, `throwaway` | a node in daily use, or a virtual machine that can be reset |

A file holds the nodes of one organisation, since the carrier runs a command only on a node of the organisation of the node that sends it. The throwaway virtual machines are a second file, run from a node of their organisation. A table that leaves the home names each node by the values of its tags alone, as `windows x86_64 desktop proxy managed daily`.

### The selftest

`hive-selftest` is a mode of the binary. On a node it sets up a whole Hive under a temporary prefix inside the user's own profile, with a temporary configuration directory for the harness, the fake harness in place of a real one, and no account. It runs setup, `hive doctor`, a scenario session, a hundred hook calls with their timings, a stop and a start of the daemon, and the undo. It prints one JSON report and removes itself, also when it fails.

The node downloads the release archive over its own network path and verifies the checksum. That path is part of the test: a proxy that inspects TLS and a VPN that carries all traffic are met here first.

### The rules

- **Asked for per node.** Running commands on a node stays switched off in the carrier until the person switches it on for that node. The runner also refuses a node that does not carry the tag `hive-test`.
- **No more rights than the user.** The selftest never asks for elevation. A locked-down laptop may forbid scripts, so the selftest is the binary and nothing else.
- **Nothing outside its prefix.** No real account, no real profile of a harness, no file outside the temporary prefix.
- **Short steps.** Every step fits the carrier's time limit for one command.
- **Names stay at home.** Node names, and anything that identifies an organisation, stay under `~/.hive/`. A report is published with the names replaced by the tags, and the publishing step fails on a report that still holds a hostname. This repository is public.

Until phase 4 the test kit calls the carrier's command line directly. From block B58 on, the same checks run through Hive's own routes and node agents, which is then one more test of them.

### The cells

A cell is a kind of node against a check. Each acceptance block names the cells it needs.

| Kind of node | 1 · See | 2 · Steer | 3 · Launch | 4 · Spread | 5 · Know |
|---|---|---|---|---|---|
| **a laptop or desktop of each system**, not managed | install for one user, `hive doctor`, a scenario observed, hook timings, undo | a session launched, steered and stopped | a swarm of scenario sessions. A schedule set for the night fires after the lid is opened | joins the home over its own network path, runs a launched session and forwards it | a search and a brokered connection from the node |
| **a locked-down corporate laptop**: no admin rights, endpoint protection, a proxy that inspects TLS | observe mode. A hook stays under the budget of its form over a hundred calls | a rotation | | the installer for one user installs without admin rights. The node agent dials out through the proxy | |
| **a node behind a VPN that carries all traffic** | | | | the node agent stays connected to the home. A route to a target behind the VPN is checked and used | |
| **a node nobody is logged into** | `hive doctor` on a server with no desktop | | | the service mode of its system runs a launched session after a restart | |
| **a throwaway virtual machine** | install, upgrade and undo leave nothing behind | | a schedule catches up after sleep and wake | an update of home and node in the middle of a run ends no session | |

The test kit holds this table as code, `hive_testkit::nodes::cells`, and a test holds the two to each other word for word. A node is of the kinds that its tags say, and may be of more than one. In phase 1 the selftest will tick three cells, with the checks that `hive_testkit::nodes::cells` names for each. Each other cell names the block that brings its checks.

A cell that no node of the person can provide is listed as untested, on this page, when its phase is accepted.

What the blocks ask a real node to tick:

<!-- generated:nodeChecks -->
| Phase | Block | Ticked by a script on a real node |
|---|---|---|
| 1 | [B12](https://github.com/roomler/hive/issues/12) · Claude Code adapter: hooks and status line | A hook stays under the budget of its form on a node with endpoint protection, over a hundred calls: the round trip of the type `http`, and Hive's share of the type `command` above the start of an empty process measured in turn with it. |
| 1 | [B22](https://github.com/roomler/hive/issues/22) · Release v0: builds, per-user install, `hive doctor` | `hive doctor` is green on a node of each system in the test landscape, behind that node's own proxy. |
| 1 | [B25](https://github.com/roomler/hive/issues/25) · Test landscape and `hive-selftest` on real nodes | `just nodes-check` is green on at least one node of each system, and on one node that is locked down. |
| 1 | [B26](https://github.com/roomler/hive/issues/26) · Accept phase 1 · See | The cells of phase 1 are green: an unmanaged node of each system, and one locked-down node in observe mode. |
| 2 | [B32](https://github.com/roomler/hive/issues/32) · Claude Code adapter: launch, steer, carry over | A launched session on a node of each system is steered and stopped through the test landscape. |
| 2 | [B40](https://github.com/roomler/hive/issues/40) · Accept phase 2 · Steer | The cells of phase 2 are green: steering on a node of each system, and a rotation on a locked-down node. |
| 3 | [B47](https://github.com/roomler/hive/issues/47) · Schedules and loops | On a laptop of each system, a schedule set for the night fires after the lid is opened in the morning. |
| 3 | [B52](https://github.com/roomler/hive/issues/52) · Accept phase 3 · Launch | A schedule set for the night fired after a laptop of each sleeping system woke. |
| 3 | [B52](https://github.com/roomler/hive/issues/52) · Accept phase 3 · Launch | The cells of phase 3 are green: a launched swarm on a node of each system. |
| 4 | [B53](https://github.com/roomler/hive/issues/53) · Node agent: dial out, queue, forward | A node of each system joins the person's home through its own network path, runs a launched scenario session, and forwards it. |
| 4 | [B53](https://github.com/roomler/hive/issues/53) · Node agent: dial out, queue, forward | The same on a node behind a proxy that inspects TLS, and on one behind a VPN that carries all traffic. |
| 4 | [B54](https://github.com/roomler/hive/issues/54) · Landscapes and routes | A route from one of the person's nodes to a target is checked for real and reported usable. |
| 4 | [B55](https://github.com/roomler/hive/issues/55) · Connectors: tools that run where the system is reachable | A connector on one of the person's nodes reaches a real target through a real route. |
| 4 | [B58](https://github.com/roomler/hive/issues/58) · Roomler as a landscape provider and a route kind | A node agent on one of the person's nodes dials the home over the overlay, and a launched session runs through it. |
| 4 | [B60](https://github.com/roomler/hive/issues/60) · Packages, service modes, signing and self-update | A node nobody is logged into runs a launched session after a restart of the machine, on each system that offers the mode. |
| 4 | [B60](https://github.com/roomler/hive/issues/60) · Packages, service modes, signing and self-update | The installer for one user installs on a locked-down laptop without admin rights. |
| 4 | [B62](https://github.com/roomler/hive/issues/62) · Accept phase 4 · Spread | Every cell of the table is green, or has a ticket with what failed. |
| 4 | [B62](https://github.com/roomler/hive/issues/62) · Accept phase 4 · Spread | The update in the middle of a run ended no session. |
| 5 | [B68](https://github.com/roomler/hive/issues/68) · Accept phase 5 · Know | The cells of phase 5 are green on a node of each system. |
<!-- /generated:nodeChecks -->

## What runs when

| When | What | Where | Limit |
|---|---|---|---|
| **every change** | lint, and the `static`, `unit`, `property`, `contract`, `replay`, `snapshot`, `component` and `integration` tests of the crates the change touches, of the crates whose tests read a page that it touches, and of those that depend on them. The end-to-end scenarios of the same crates. The docs checks | hosted runners: Linux x86_64 and aarch64, Windows | fifteen minutes with warm caches |
| **before a merge**, in the merge queue | the whole workspace, and every end-to-end scenario, for a change of which a path needs a heavy job. A change of which no path needs one runs the light jobs alone there too | the same, and macOS | |
| **every night** | soak, budgets, mutation, fuzzing, the ledger, the list of flaky tests. The harness canary and the live smoke. The tracker's sandbox. Browser flows in three engines | hosted runners | two hours |
| **every week** | the canary on Windows and macOS, and what does not fit the night | hosted runners | |
| **every release candidate** | install, `hive doctor`, a scenario, upgrade and undo on clean runners. Then `just nodes-check` across the test landscape | hosted runners, then real nodes | |
| **a block with the label `nodes`** | `just nodes-check` for that block, as a step of its workflow before the merge gate | real nodes | every step under the carrier's limit |
| **every acceptance** | the cells of the phase, and the phase's own run | real nodes, in daily use | the days of use the phase asks for |

A change that touches only `docs/`, and no page there that a test of a crate reads, skips the heavy jobs and runs the docs checks: every diagram parses and every relative link resolves. From block B11 on, the concept pages and the examples are pages that a test of a crate reads: every sketch of a definition on them loads, or waits for the block of its kind (`crates/hive-registry/tests/sketches.rs`), so a change to one of them runs that test. The page of the [router](concepts/router.md#thirty-example-requests) is read the same way by `crates/hive-router/tests/page.rs`, which routes its thirty example requests by the rules of its sketch, so a change to the page, the sketch or the router that moves a placement fails until the table says so.

A lane that fails at night opens one ticket and keeps it up to date. It does not open one a night. A test that failed and passed on a retry is marked flaky and listed. One that stays on the list for a week gets a ticket.

**The lanes of the night** are jobs of [`nightly.yml`](../.github/workflows/nightly.yml), and each runs [`tools/nightly/lane.mjs`](../tools/nightly/lane.mjs). The lane `measure` runs, on one build for release, the tests of every module named `load` at the root of a test target and of every test binary named `load` five times, the performance budgets, and then the tests of every module named `soak` at any depth and of every test binary named `soak` once, ignored ones included. The lane `tests` runs every test once more under the profile `nightly`. A block adds a test to a lane by the name of its module or its file, never by a line of the workflow. A run on the schedule on a Sunday, or a run by hand that asks for it, is the week, in which the soak plays a larger week. Each lane writes its results and the reports of nextest under `nightly-out/`, and the job `record` reads them all.

**The record of the night**, [`tools/nightly/record.mjs`](../tools/nightly/record.mjs), keeps one ticket for each of `budgets`, `soak` and `tests`. A ticket carries the label `nightly` and a marker of its lane in its first line, and names each failure by its system and its test, never by what the test printed. A night on which the lane fails writes the ticket again, and comments only where its failures changed; a night on which the lane passes closes it; a lane that did not run leaves it as it is. A lane fails on a system where its job ended before the lane wrote its result there. The record also adds a line for the night to `nights.jsonl` on the branch `nightly-history`, a branch with no source and no parent in common with the main branch, by a commit on the head that it read and a move of the branch that is refused where it is no fast forward. Only a run on the schedule on the main branch writes the history and the tickets. Any other run writes what it would do to the summary of its job, so a lane is tried on a branch with `gh workflow run nightly.yml --ref <branch> -f lanes=<lane>` and opens no ticket.

**The list of flaky tests**, [`tools/nightly/flaky.mjs`](../tools/nightly/flaky.mjs), is kept by the record from the lane `tests`. A test that fails its first try and passes the next on a system is marked flaky for that night in `flaky.jsonl` on the branch `nightly-history`, and the summary of the record lists every test whose last mark is less than a week old. A test that has been listed for a week without a week of clean nights between its marks gets a ticket of its own, `flaky <test>`, which the record closes on the first night on which the test is listed no more. A flaky test fails no lane: a test that fails every try is the failure of the lane `tests`.

**Budgets are tests.** The round trip of a hook, the ingest rate, the latency of the API, the first paint of the cockpit and a frame of the terminal cockpit have budgets. A regression of a fifth fails the night. The hook's budget is named by its form. A hook of the type `command` starts a process, whose start is the system's and not Hive's, so its budget is Hive's share: the test of the budget, `crates/hive/tests/hook_budget.rs`, starts the empty command of the system in turn with each hook, the same number of calls under the same conditions, and holds the difference of the two 99th percentiles within 50 ms, and the round trip itself within a second, so that a hook that hangs fails. On a runner of Windows that GitHub hosts it prints the share and holds the second alone: there the start of an empty process stayed near 7 ms at the 99th percentile while the disk syncs of the daemon's commit and of the spool's keep, on a disk that other workloads share, put the hook 61 to 106 ms above it, and the nightly budgets and the real nodes hold the share. A hook of the type `http` starts no process, and its round trip is its budget. The hook's budget is also measured on a real node with endpoint protection, because that is where a hook is slow.

### The workflows

Five workflows run on hosted runners, and four need no secret. The canary's needs the key of an API account, in the environment `canary` that only the main branch reaches, and starts on no change. The one of a release builds, sums and attests with the forge's own token of its run, and only its job `attest` holds the rights to sign; the job that publishes the release, which comes later, makes it in the environment `release` that only a tag `v*` reaches. A step calls a recipe of the `justfile`, so the same command runs on a person's machine. An action is named by its commit and a tool by its version.

| Workflow | Runs on | What it does |
|---|---|---|
| [`ci.yml`](../.github/workflows/ci.yml) | a pull request, the merge queue, a push to the main branch | the checks of a change, as the table above lists them |
| [`owners.yml`](../.github/workflows/owners.yml) | a pull request, the merge queue | the ownership check and the guard of the contract freeze, from the scripts of the main branch |
| [`nightly.yml`](../.github/workflows/nightly.yml) | every night, and by hand | `just ci`, built plainly on each system, and the advisories against the dependencies. Then the lanes of block B23 on the four systems, and the record of the night, which keeps their history and their tickets, as [What runs when](#what-runs-when) says |
| [`canary.yml`](../.github/workflows/canary.yml) | every night, and by hand | the harness canary and the live smoke, as [No model in a test](#no-model-in-a-test) says |
| [`release.yml`](../.github/workflows/release.yml) | a tag `v*`, and by hand | the build of each target, its inspection and its archive, `SHA256SUMS` and the attestation of their provenance |

**A release** is made from a tag, `v<major>.<minor>.<patch>` or a candidate `v<major>.<minor>.<patch>-rc.<n>`, and a tag of another form builds nothing. The tag decides the version: the build stamps it into the manifests and the lock file of its own checkout, and the manifests of the Cargo workspace stay at 0.0.0, so a build of a developer says 0.0.0. Each target is built on the oldest hosted image of its system, with `cargo build -p hive --release --locked --target <target>`, the package of the binary alone: a build of the whole Cargo workspace would carry the features of the tests into the binary, since the test kit turns them on. The settings of the release come through the environment of that build, which [`tools/release/build.mjs`](../tools/release/build.mjs) gives, so the root manifest stays as it is. The binary embeds the web UI that the job builds before it, and bears the time of its commit, never that of the clock. Before it is packed, [`tools/release/inspect.mjs`](../tools/release/inspect.mjs) holds it to what a release is: the tree of its features holds no crate of the test kit and no feature `testing` or `suite` of a crate of Hive, and it keeps to the oldest version of its system in [the table of the three systems](#the-three-systems): no version of glibc above 2.35 on Linux, no C runtime to install on Windows, and macOS 14 as the oldest version that it names. A test of the scripts holds the floor of each system to one value in the build, the inspection, the runners of the build and this page. Each archive holds the binary and a README at its top, packed by the script itself so that one commit gives the same bytes on any machine. The checks of a release on clean runners, and the release on the forge, come with the jobs that follow the build: until they stand, a tag publishes no release, and leaves its archives, attested, as artifacts of its run that any account of the forge can download and that no check of an install has run on. The notes of a release group the changes since the tag before by the block of each. The builds of phase 1 carry no signature of a publisher, which block B60 brings: the notes of each release, and the README of each archive for its own system, say what such a build meets there, from [`packaging/archive/unsigned.md`](../packaging/archive/unsigned.md). The inspection still holds the binary of macOS to a valid signature, the ad hoc one that the linker gives each build, without which Apple silicon runs no program, and the workflow names the place of the step of B60 that signs. A run by hand builds and checks the ref that it names, as the version 0.0.0-dev on a branch and as the version of the tag on a tag, and attests and publishes nothing: the job that publishes, which comes later, runs only on the push of a tag, which it reads from the event of the run (`github.event_name == 'push'`) and never from the version. The scripts of [`tools/release`](../tools/release) are tested with `just tools`, against invented outputs of the tools that they read.

**What a change needs** is read from its paths by [`tools/ci/scope.mjs`](../tools/ci/scope.mjs). A path under `crates/<name>/` needs that crate, and cargo's own description of the workspace adds the crates that depend on it. [`tools/ci/crates.mjs`](../tools/ci/crates.mjs) then adds each crate whose program the tests of a chosen crate run, and not what depends on it: cargo builds the programs of a crate only where it builds the tests of that crate, so the tests of `hive` come with those of `hive-testkit`, whose fake harness they run. A path under `ui/` needs the web UI, a Markdown page there included. The document of the API, `crates/hive-api/openapi.json`, needs the web UI beside its crate, since the types of the page are made from it, and so do the mock of the API under `crates/hive-testkit/src/mock_api/` and the golden logs under `crates/hive-testkit/logs/`, on which the flows of the web UI in a browser run. A page outside `crates/` that a test of a crate reads when it runs needs that crate, as a path of the crate does, so that a change to the page alone runs that test. For a change that touches a page outside `crates/`, the script reads the sources of the crates and finds such a page there: a string that leads from the folder of a crate to the page or to a folder above it, as `env!("CARGO_MANIFEST_DIR")` joined with `../../docs/concepts/event.md`, or, in a crate with a string that leads from its folder to the root of the repository, `../..`, a string that names the page or a folder above it from that root. Where those sources cannot be read, such a change is checked in full. Any other path under `docs/` or `plan/`, and any other Markdown page outside a crate, needs no heavy job. Nor do the scripts of the lanes of the night and the dictionaries of their fuzzing, under `tools/nightly/`, `tools/ledger/`, `tools/budgets/` and `fuzz/`: the nightly workflow runs them, and the tests of the scripts are among the light jobs. Nor do the workflow of a release, `.github/workflows/release.yml`, which runs on a git tag and on no change, its scripts under `tools/release/` and what its archives hold under `packaging/`: the light jobs lint the workflow and run the tests of the scripts. That rests on a rule: no crate reads a file outside `crates/` when it is built. A test of the scripts fails where a source file under `crates/` names a path outside `crates/` in `include_str!`, `include_bytes!`, `include!` or a `#[path]` attribute, where a crate's manifest names a file outside its crate with `path`, `build`, `readme` or `license-file`, and where it names a crate that it depends on outside `crates/`. What a program reads when it runs, no script of this repository sees beyond those pages: a build script, a macro of another crate and a test that read another file outside `crates/`, or a page by a path made of pieces or at run time. The reviewer holds a change to that rule. A path that the script does not know needs everything, so a new kind of file is checked in full until a line of the script names it. The light jobs run on every change: the plan, the docs and the tests of the scripts on Linux and Windows, and on macOS where the run has macOS, the spelling, the lint of the workflows with `actionlint`, `shellcheck` and `zizmor`, and the twins of the examples that do not compile. A test of a script under `tools/` runs with `just tools` wherever it lies, and a folder with packages of its own installs them in a recipe of its block.

**The web UI** is checked by its job with `just ui`. The install comes from the lock file and runs no script. The generator then makes the types of the API from its document into `ui/src/api/generated.ts`, a file that git ignores, so the type check that follows holds the page to the document as the change has it. A second type check, of `ui/tsconfig.node.json`, holds what runs under Node: the generator, the configuration of Vite and the tests. The tests of the web UI run under `node --test`, then the build, which `ui/tests/shell/budget.ts` holds to its budget, its policy and its own origin. The tests of the build come last: a test named `*.built.ts`, under the folder of a tab in `ui/tests/`, reads what the build wrote in `ui/dist`, such as the size of the chunks of its tab. A run that finds no such test passes.

**The flows of the web UI in a browser** drive the built page in an engine of a browser against the mock of the API, on the golden logs of the kit, and compare what each panel shows with an oracle that asks the API itself. `just ui-browsers <engine>` installs the engine, `chromium`, `firefox` or `webkit`, by the program of `playwright-core` in the install of the web UI, into the folder that `PLAYWRIGHT_BROWSERS_PATH` names outside the checkout, and refuses to run without it. `just ui-ends <engine>` runs every check of `just ui`, builds the mock, checks the recorded answers of the Cockpit against it with `ui/tests/kit/record.ts --check`, which writes nothing and fails where the mock now answers otherwise, but for the revision of the API, which a recorded answer holds as the placeholder `$revision` so that a raise of the revision changes none, and for what the installation serves and reserves and the version of its build, which it holds as the placeholders `$serves`, `$reserved` and `$build` so that a resource added to the mock, a resource of a later phase that is built and a raise of the version change none, the replay reading the three from one source, the example of the mock for `GET /v1/installation`, which the check of the mock holds to the mock, and runs the flows, each in an engine without a window, in a profile of its own in a temporary folder, with no network but the loopback, and each ends what it started. The job of the web UI runs both for Chromium on Linux and Windows, and the test job on macOS does where the run has macOS and the change needs the web UI, since a run has one job on macOS. Firefox and WebKit run in no lane yet: they are run by hand, with `just ui-ends firefox` and `just ui-ends webkit`, until the lane of the night of block B23 runs the three engines on Linux.

**The stored output of the command line**, under `crates/hive/fixtures/cli/`, which the snapshots of `crates/hive/tests/cli/` hold on every change and write anew with `HIVE_SNAPSHOT=write`, holds the revision of the API in what `hive status --json` prints of `GET /v1/installation` as the same placeholder `$revision`, so that a raise of the revision changes none of it, and what the installation serves and reserves and the version of its build as the same placeholders `$serves`, `$reserved` and `$build`, filled from the same example: where the snapshots write or compare, a revision that is a whole number, a list of names served or reserved and a build that is text become their placeholders, and anything else stays as the command printed it, so the comparison finds it. A test that reads the stored JSON as the types of the API puts back the revision of the build and the three of the example. The text of a command shows none of them.

**The tests** run under `cargo-nextest` on Linux x86_64 and aarch64, on Windows, and on macOS where the run has macOS, with line coverage measured by `cargo-llvm-cov`. Each system runs them in two shards, but macOS in one job, which also checks the plan and the docs: a run waits for one runner of macOS and no more, because those runners come one after the other and a job that has waited fifteen minutes for one is cancelled. A test that fails is run twice more, and one that passes then is marked flaky in the log of its job. The examples in the documentation of the crates run beside the tests, because nextest does not run those. On Linux the test jobs, and the runs of the night, first install `gnome-keyring` and `dbus`, which the images of Ubuntu lack: the store tests of the vault start a secret service of their own in their temporary folder, and fail, rather than pass over the store, where none can start. The tests of the load of the daemon print the times that they measured, and the log of every system shows what they printed at the end of the run, a run that passed included; no other test that passes shows anything there. The lanes of the night run the tests under a profile of their own, `nightly` in [`.config/nextest.toml`](../.config/nextest.toml): a test that fails is tried once more and marked flaky where it then passes, a test is reported as slow after five minutes and stopped after an hour, and the report of the run keeps what every test printed, a test that passed included, since the measures of the performance budgets are printed by tests that pass. A test that the file names apart keeps its own bounds under every profile, as the test of twelve hours does. Where the crates of a change hold no code to measure on a system, the report of that system is empty, and that is no failure. Every process that was built with coverage writes a profile as it ends, and a process that is killed while it writes it, as a test that ends a process at its end can do, leaves a profile that cannot be read. The report leaves such a profile out of the merge and measures the rest, and the log of the job names each one, with one annotation of the run; a shard where no profile can be read fails, as [`tools/ci/cover.mjs`](../tools/ci/cover.mjs) says. [`tools/ci/coverage.mjs`](../tools/ci/coverage.mjs) merges the reports of all systems and holds each crate whose tests ran against its floor in [`coverage.toml`](../coverage.toml). A line counts as covered where any system ran it, so code for one system is measured where it runs. The merge tells crates apart by their folder, so the folder of a crate bears the name of its package, and [`tools/ci/crates.mjs`](../tools/ci/crates.mjs) fails where it does not. A crate with fewer lines to measure than the file names is not judged, because a floor in per cent says nothing about a handful of lines. The floor file belongs to block B02, so a crate does not set its own floor.

**An example that does not compile has a twin.** An example in the documentation of a crate that is fenced as `compile_fail` holds that a rule keeps code out, such as a private field that no other crate reaches. On the pinned toolchain rustdoc does not hold such an example to the error code in its fence: it passes where the example fails for any reason, so after a rename it stays green for the wrong one. So every such example has a twin in the same doc, the doc of one item or of one module: an example that rustdoc compiles, fenced with no word or with `rust`, also with `no_run`, `should_panic` or an edition, and not with `ignore`. The two have the same lines but for one run, which has one line or more in the example that does not compile and any number of lines or none in the twin, and the lines that they share hold one that is not empty. That run is what the example refuses. Nothing marks it, so both read in the docs as they are written. Lines are compared as they stand in the fence, hidden lines (`# `) included. Where a name of the example goes stale, the twin stops compiling and the examples fail. [`tools/ci/twins.mjs`](../tools/ci/twins.mjs) holds the rule for every source file under `crates/`, and the job `lint` runs it with `just twins`. The rule does not hold the refused line itself, which can go stale while the rest compiles, and the example then still passes. Nor does it see a line right beside the refused ones that was mended in the twin alone: nothing marks where the run ends, so that line counts as part of it. So whoever writes such an example writes its refused line once where it is allowed, inside the crate or under the feature of its tests, so that a rename of what it names stops the build.

**macOS is checked in the merge queue**, and a pull request is checked without it. A change waited for a runner of macOS on its pull request and again in the merge queue, and at busy hours each wait took minutes. It waits in the merge queue alone now. Nothing lands through the merge queue that macOS has not checked: the queue runs macOS for every change, a light one included, and `checks` fails there where a run left macOS out. What a pull request gives up is an early answer from macOS. A failure that only macOS shows is seen in the merge queue, which then drops the change. To see a branch on macOS before that, start the workflow of the night on it by hand: `gh workflow run nightly.yml --ref <branch>`. That run reports no `checks`, so the pull request of the branch shows what its own run found and nothing else. It takes a runner of macOS as any run does, one that a change in the merge queue may be waiting for. `ci.yml` itself is not started by hand. [`tools/ci/scope.mjs`](../tools/ci/scope.mjs) says whether a run has macOS, and the log of the job `scope` says why.

**What a system builds is kept between runs**, and a build is kept for later runs by a run on the main branch alone, so the merge queue restores what a push kept. A push to the main branch therefore asks the forge what the run of the merge queue found on macOS for its commit, and is the only run that reads the runs of the repository. Where that run checked the commit on macOS and restored the kept build whole, the push has nothing to check and nothing to keep there, and it runs without macOS. The push of a light change, for which the queue built nothing on macOS, runs without macOS as well. It has nothing new to keep, and it does not know whether the build of that state is kept. In every other case the push has macOS. That is so where the run of the merge queue does not say that it restored the kept build whole, because the build was missing or was the one of another state. It is so where no run of the merge queue checked the commit, as for a commit that reached the main branch while the queue was switched off. And it is so where the forge could not be asked. Such a push keeps the build anew where its job on macOS passes. Where that job does not pass, or where a newer push took the place of the run before it started, the build stays missing. The next change that builds then finds it missing in the merge queue, and its push tries again. A kept build that was dropped after a week without use, or that a new image of the runner no longer fits, comes back the same way.

**What names a kept build.** The action that keeps a build names it by the first part and the shared part of the name, the system, the toolchain, the variables of the environment that cargo and the compiler read, `.cargo/config.toml`, `rust-toolchain.toml`, the lock file and the manifests of the crates of the Cargo workspace. The root manifest is left out, because it is no crate. A build is restored whole where all of these are as they were for the kept build. The action sees a setting of a build profile of cargo that is given as a variable, as `CARGO_PROFILE_DEV_DEBUG` in `ci.yml`, but not cargo's build profiles in the root manifest, which say how every dependency is built. So the first part of the name carries them. [`tools/ci/kept.mjs`](../tools/ci/kept.mjs) makes it in the job `scope` from a hash of the `[profile.*]` tables of the root manifest, and every step that keeps a build takes it from there. A change of a build profile of cargo therefore starts the kept builds anew by itself: no run restores a build until the push of that change has kept one. Whatever else changes how the dependencies are built and is not in the name leaves an old build under the name. Every run then restores that build whole, builds the dependencies anew and keeps nothing, until the lock file next moves, and the push of the change leaves macOS out, as it takes the build for the one of its state. So the change that brings it starts the kept builds anew by raising the number `KEPT` in the script. These are the cases: the features of a dependency and the line `resolver` in the root manifest, the words that [`tools/ci/cover.mjs`](../tools/ci/cover.mjs) gives cargo, the flags of the recipes that build (`just lint`, `just doctest`), and a new version of `cargo-llvm-cov`. A change of block B02 raises the number in the same change. A change of another block cannot touch the script, so a change of B02 follows it.

**Two checks are required** by the merge queue: `checks`, which passes when every job of `ci.yml` passed or was rightly left out, and `ownership`, which holds the ownership check and the guard of the contract freeze.

**The ownership check** runs on a pull request and in the merge queue. On a pull request it is started by the event `pull_request_target`, for which GitHub runs the workflow file of the main branch whatever the pull request holds, and whatever branch it is to be merged into. The job checks out the main branch, fetches the commits of the change as data, and runs [`tools/ci/gate.mjs`](../tools/ci/gate.mjs) from that checkout. Nothing of the change is run.

- The gate answers only for a pull request whose branch is in this repository, where only someone who may write can push. A pull request from a fork fails, and so does one whose repository is gone. Such a change gets in when someone who may write pushes its commits to a branch of this repository and opens the pull request from there.
- It takes the block from the `Block:` line of the pull request and holds it against the ticket of the `Ticket:` line: the open ticket of that block, or an open contract-change ticket made in the name of that block that also carries the label `approved`. A label is put on a ticket by someone who may triage the repository, or by a workflow of this repository that asks for the right to write to tickets, and only someone who may write can add such a workflow. No form of this repository adds that label, so the label is the person's approval. The check does not start by itself when a ticket changes, so the job is run again after the person has put the label on.
- The person approves a ticket as it shows, and the gate reads its text. The two can differ, as with a heading inside a comment, and the text can be changed after the label. So a contract-change ticket counts only where a person who may write to the repository wrote it. The gate asks the forge for the permission of the author each time it runs, once everything else about the ticket fits, because only there can the answer decide. It does not count the ticket of a bot, because a bot can pass on a text of someone else, nor a ticket whose author cannot be read. The guard is the account. The gate does not know who typed a text: a ticket that an agent files under the account of the person counts as the person's, and the label `approved` is the approval. A proposal from anyone else gets in when someone who may write files it again as a ticket of their own. The gate also refuses a ticket that names its block under more than one heading `### Made in the name of`. That catches a mistake, and it does not make a text read as it shows: who may write can still write a ticket that reads otherwise, and the history of the ticket shows it. The text of a ticket is read with its line ends as LF, so a ticket stored with CRLF reads the same.
- It asks the forge about this repository only, and follows no redirection. A ticket that has moved to another repository is refused as no ticket of this one, and a pull request that the forge answers with a redirection stops the check. A ticket that was deleted is gone, and is refused like a ticket that is not there. An answer of the forge that is a success and no JSON stops the check.
- On a pull request it calls `node plan/owners.mjs check` with the head of the pull request and the tip of the branch it is to be merged into, as that branch stands at the time of the run, its map included. In the merge queue it holds the commit that is about to land against its first parent, the commit that it lands on. Where the queue builds that commit on an entry ahead of it, that entry is the parent, so changes of different blocks pass the queue side by side. The base that the event names is shown in the log and not used.
- Before anything that a change could spread over several lines, it prints one line `judged:` with the pull request, the block, the ticket, the author, the branch that the pull request is to be merged into, the two commits and the event.
- After the ownership check, whatever it answered, it runs the guard of the contract freeze on the same two commits, below. Its report holds the lines of both, and it fails where either refuses the change.

**The guard of the contract freeze** is [`tools/ci/frozen.mjs`](../tools/ci/frozen.mjs). It holds a change against the contracts that B07 froze, and the gate runs it from the checkout of the main branch, so a change that edits the guard is judged by the guard as the main branch has it. By hand it runs in a checkout as `node tools/ci/frozen.mjs --base <commit> --head <commit>`, and ends with 0 where the change holds, with 1 where it does not, and with 2 where it cannot judge: a commit that git does not have, a change that does not merge into its base, or a frozen file of the base that does not read. It judges what would land. Git merges the change into its base in memory, as for the ownership check, and the guard holds the result against the base. What is frozen is what the base holds: a file that the base lacks is new and free. Every refusal names the file, the line or the member, what the base has and what the head has, and how such a change is made, as a contract change that only adds. The guard holds these:

- **The ledger**, `crates/hive-core/golden/ledger.txt`. Every line of the base stands in the head unchanged and in the order of the base, its comments included. Lines may be added anywhere, as `HIVE_GOLDEN=add` adds them in the order of the kinds, but not a second line for a kind and a version that a line of the base names, which the test of `hive-core` refuses as well. A line is read as that test reads it: the text is split at LF, and a CR right before an LF is dropped.
- **The golden files.** Every file in a folder under `crates/hive-core/golden/`, the events of each version of each kind, stands in the head at its path, as a file, with the same bytes. A file that is gone or renamed is refused. `references.txt` beside the ledger is not held, because `hive-core` writes it anew from its types when a kind is added. Nor are the examples of the API under `crates/hive-testkit/src/mock_api/examples/`. They are the answers of the mock server for the seed log, which a change to `hive-core` makes all again in order, as the module doc of `crates/hive-testkit/src/mock_api/mod.rs` says. Held byte for byte, they would refuse a change that only adds, such as a new kind that the seed log writes or a view that gains a name. A client holds to the document of the API, below, and the guard holds that. The examples stay held by the ownership check, which lets a change to them through only with an approved contract change, and by the test of the kit, which holds them byte for byte to the code.
- **The envelope of the event schema**, `crates/hive-core/schema/event.schema.json`: what the schema says of every event. It is every member of the root of the schema but `oneOf` and `$defs`, which are `$schema`, `title`, `type`, `properties` with the members of every event and their types, and `required`, the members that every event has. With them come the entries of `$defs` that those members reach through `$ref`, directly or through another such entry. At the freeze these are `Actor`, `AgentId`, `EventId`, `KindName`, `NodeId`, `PersonId`, `ProjectId`, `RuleName`, `RunId`, `ScheduleName`, `SessionId`, `Source`, `Timestamp`, `TurnId` and `Version`. The branches of `oneOf`, one for each version that the build writes of each kind, and the entries of `$defs` that only the data of a kind reaches belong to the kinds, so a new kind or a new version of a kind leaves the envelope as it is. The envelope is compared as JSON, every name of a type included, since a reader may know a type by its name, and without the words that only describe, below. The order of the members of an object counts for nothing, and so does the order of a list whose order says nothing to a reader: `enum`, `required`, `type`, and the alternatives of `oneOf`, `anyOf` and `allOf`.
- **The document of the API**, `crates/hive-api/openapi.json`, so that a client written against the base keeps working against the head. Every member of the base that states keeps its value, and an object may gain members. On the side of a request an object gains only a word that describes, an extension `x-`, a new optional name of a body, a new type of content, `required: false` or `deprecated`, since a new limit would refuse a request that a client of the base sends. A route that gains a required parameter or a required body is refused, and so is a route that asks for a credential where the base asked for none. A schema of `components` is on the side of what reaches it through `$ref` in the base, and one that both sides reach, or neither, keeps the rules of both. Where the document differs at all, in a word that only describes as well, `info.version`, which is `MAJOR.REVISION.0` from `crates/hive-api/src/contract/mod.rs`, has a higher revision and the same major. The lists of the document go case by case, and in each what the base holds stays:

  | The list | What the head may add |
  |---|---|
  | `enum`, and `oneOf` or `anyOf` whose alternatives are values, a `const` each or a common tag that is a `const` | A value in a request, since a client of the base sends only values that it knows. A value in an answer only where the list has `other`, which a client of the base reads it as |
  | `required` of a schema | A name in an answer, which then always has it. None in a request, since a client of the base does not send it |
  | `type` of a schema, where one type reads as a list of one | A type in a request. None in an answer, since a client of the base does not read a value of that type, `null` included |
  | `oneOf` or `anyOf` of other alternatives | An alternative in `anyOf` of a request. None in `oneOf` of a request, where a value could then match two, and none in an answer |
  | `parameters`, held by `in` and `name` | A parameter that is not required |
  | `security` | Another way in, where the base asks for a credential |
  | `tags`, `servers`, `x-hive-codes`, and `x-hive-frames` held by `event` | An entry: a client passes over a frame of a name that it does not know, and reads a code of a refusal through the open list of the codes |
  | `x-hive-reserved`, held by `name` | An entry. An entry of the base also leaves where the head serves its path, as a reserved resource that is built moves to the routes |
  | any other list | Nothing, but under an extension `x-`. A list under a word that only describes, such as `examples`, is not held |

- **The formats of the test kit**: the version of a scenario, `VERSION`, of a script of the fake harness, `SCRIPT`, and of the views of a golden log, `FORMAT`, each read from the one line in `crates/hive-testkit` that declares it. Each stays or rises. One that falls, or that the guard no longer finds, is refused. What the logs of the kit hold is not frozen.

**Words that only describe** are not held in the envelope or in the document: they may change, come or go. In a schema they are `description`, `title`, `examples` and `$comment`, the words that `hive-core` leaves out of the canonical text of a schema, whose hash the ledger holds, so that the guard and the ledger agree on what describes and what states. In the document `summary`, `externalDocs` and `example`, words of OpenAPI that JSON Schema does not have, describe as well. A description is read by people and by no client. The generator of the document rewrites one where the API only gains: the list of the codes of a refusal in its description, or the text Reserved of a resource that becomes served. And `Source`, whose description names the sources of an open set, gains a name in its description when a source is added. Every other word states, `deprecated` included, which a value of the base keeps and which a request may gain, since it refuses nothing that a client of the base sends. A name under `properties` or `$defs` is no word, and nor is a member of a value such as that of `const` or `default`. A document that differs only in a word that describes still raises its revision.

**What the required check does not prove.** GitHub knows a required check by the name of its job. A workflow that runs from a branch of this repository may hold a job of any name, and may ask for the right to cancel or remove other runs. In the merge queue GitHub runs the workflow files of the commit that is about to land, so there `owners.yml` is the change's own copy. The queue's run holds the landing commit against the commit that it lands on, which catches what changed ahead of it in the queue. For a change that edits the check or its workflow it proves nothing, and such a change could show a green `ownership` of its own making. On the pull request the ownership check refuses such a change, because the workflows belong to a block, but the queue cannot tell the two answers apart.

Who merges a change therefore reads the answer that counts from the run on the pull request, which comes from the workflow of the main branch: `node tools/ci/genuine.mjs <pull request>`. It finds the newest run of `owners.yml` on `pull_request_target` for the head of the pull request, reads the conclusion of the run and that of its job `ownership`, and reads the first line `judged:` from the log of that job. It prints the block, the ticket, the author, the branch and the two commits that the run judged. It fails where the run or its job did not pass, and where the run judged another pull request, another head, or another branch than the pull request goes to now. The run holds a change against the branch that the pull request is to be merged into, so for another branch than the main branch the script says that as well. On a pass it says how to queue: once every required check of the pull request has passed, `node tools/ci/genuine.mjs <pull request> --queue`. With `--queue` the script reads the run again and prints the same answer, and only on a pass it puts the pull request into the merge queue, naming the head that the run judged as the head that the forge is to expect. The forge queues the pull request only while that is its head, so a push between the answer and the queue does not reach the queue. The script then says the position in the queue. Where the forge refuses, because the head moved, a required check has not passed or the pull request is a draft, it prints the words of the forge and ends with 1. Who merges queues this way and no other. The repository keeps auto-merge off. With a merge queue, `gh pr merge` always goes through auto-merge, so in this repository it answers that auto-merge is not allowed. Auto-merge would let a pull request be set to be queued later, and the forge does not say whether it holds the head until then. For a change in the name of B01 it says that the check is no guard, because B01 holds the map: the reader reads the change. The other checks may run from the change itself. What they run is written in files that belong to a block, and the ownership check passes a change to those only in the name of that block.

**Where the queue drops a change.** A required check that fails in the queue takes the pull request out of the queue, whatever the reason, and the reason can lie outside the change. On the first day of the queue a runner could not resolve the name of the forge, the checkout failed, and a change that had passed every check of its pull request left the queue. The pull request stays open then, and the answers of its own runs stand. Who merges reads the run that failed and, where the change is not the reason, queues the pull request again in the same way. Nothing has landed, and nothing has to be repaired.

**A queued pull request keeps its head.** The forge refuses a push to the branch of a pull request that is in the queue, with the words "Branches that are queued for merging cannot be updated. To modify this branch, dequeue the associated pull request." It was tried right after a pull request was queued and twice while the queue waited for the checks of its group, each time with a commit of the same tree, and the pull request landed at the head that the run had judged. So the head cannot move between the answer of `genuine.mjs --queue` and the commit on the main branch. Who wants to change a queued pull request takes it out of the queue first. Its new head then passes its checks and is queued in the same way as any other.

**What is a choice today.** Nothing on GitHub requires a review. Whoever may write to the repository can put a change into the merge queue, and the agents act under the person's account. The guard is the rule of the house that no agent merges without the person's word or a standing rule. An identity of their own for the agents is what would let the forge enforce it. The concurrency groups of the workflows are named by the number of a pull request, so a workflow of a change can cancel the run of another pull request, which holds a merge back and lets nothing through.

**The settings of the repository** that the checks stand on are written down in [`tools/ci/settings.mjs`](../tools/ci/settings.mjs): which actions may run, what the token of a workflow may do, the policy that allows `pull_request_target` for `owners.yml` alone, the label `approved`, how a pull request lands, two rulesets of the main branch, one of the branch on which the lanes of the night keep their measures, the environment of a release and a ruleset of the git tags of a release. GitHub blocks that event in a public repository unless such a policy allows it. Without an argument the script lists what differs. With `--apply` it sets them, which is the person's step. A change that the forge refuses is said in the words of the forge, and nothing after it is set. The script reads the rulesets and the policies of the repository itself, page by page, and leaves out those that an organisation lays over it. It also takes `--suspend` and `--resume`, below.

- A pull request may be squashed and may not be rebased. A squash takes its title and its message from the commits of the pull request, and the merge queue asks nobody for a message. A pull request of one commit therefore lands with the message of that commit.
- Auto-merge is off. With it a pull request can be set to be queued later, and the forge does not say whether it holds the head until then. Without it the only way into the queue is at a named head, now, which is what `node tools/ci/genuine.mjs <pull request> --queue` does.
- One ruleset is always on: the main branch is not deleted and not force-pushed. `--apply` sets it at once.
- The other holds the merge queue and its required checks. Each required check waits for its own proof on the runners, because a required check that cannot pass would stop every merge, the one that repairs it included. A proof is a run on the main branch. The ruleset is set once `ci.yml` has passed on a push to the main branch, asked for with the branch, and then requires `checks`. `ownership` joins it once `owners.yml` has passed on `pull_request_target`, and on `merge_group` in a queue of the main branch, whose branches start with `gh-readonly-queue/<main branch>/`. It does that in the queue even while it is not required. Each `--apply` goes as far as the proofs allow, names by its address the run that moved the queue a step, and says which proof the next step waits for. In the queue the workflow file is the entry's own, so the person looks at the run that the script names before the next step. A required check that is set stays, whatever the proofs say later.
- `--suspend` switches the ruleset of the queue off and touches nothing else, for the day the queue holds every change back. It sends the ruleset back whole, its rules included, with only its enforcement changed. The rulesets that keep the main branch, the branch of the measures and the git tags of a release stay on. Where the forge refuses to switch the queue off, the script says so in the words of the forge, says that the queue is still on, and ends with 2. The last way out is then by hand: on the page of the repository, Settings, Rules, Rulesets, the ruleset "The merge queue", enforcement Disabled. After the queue was switched off, by `--suspend` or by hand, `--apply` sets everything else, leaves the queue switched off, says so and ends with 1, so that a correction on the day of an incident does not switch the queue on by the way. `--resume` does what `--apply` does and switches the queue on again.
- A ruleset of the branch `nightly-history` is always on: the branch on which the lanes of the night keep the measures of every night is not deleted and not force-pushed, so that the trend of a measure is never written anew. The job of the night creates the branch and pushes to it. `--apply` sets it at once.
- The environment `release`, in which a release is published, may be used by a run on a git tag `v*` alone, and by no run on a branch. Its policy names that pattern of tags and nothing else, and `--apply` takes away any other policy that it finds there. Until it is set, the first run that names the environment makes it, open to every run.
- A ruleset of the git tags is always on: a git tag `v*`, from which a release is built and published, is created, moved and deleted by the roles of the repository `maintain` and `admin` alone. Someone who may write pushes a branch, and not such a tag. The agents act under the person's account, so the ruleset does not keep them from a tag, and the rule of the house does. `--apply` sets it at once.
- No ruleset of a branch has an actor that may pass it by. The ruleset of the git tags lets the roles of the repository `maintain` and `admin` pass it, and no other.

## The coverage ledger

Line coverage is measured on each system and merged, with a floor per crate. It says little about a control plane, where the question is whether every thing the design names is exercised.

The ledger asks that question. It is made by code, from the source and from these docs, and it is checked in.

| Every | Has a test, or a written reason | From |
|---|---|---|
| event kind | a golden file and a round trip | B03 |
| command of the command line, and API route | a snapshot, and an end-to-end scenario that calls it | B23 |
| hook event of a harness | a fixture and a handler test | B23 |
| kind of definition file | an example that loads, and one that is refused with a useful message | B23 |
| source of a needs-you item, cause of a rotation, step kind of a workflow | a scenario | phases 2 and 3 |
| door of the sanitizer | a planted value | phase 2 |
| capability an adapter declares | a line of the conformance suite | every adapter |
| cell of an acceptance | a report from a node, or the word "untested" | every acceptance |

A new event kind, command or route with neither a test nor a written reason fails CI. The ledger's first line is written in block B03: the event kinds in the docs equal the event kinds in the code. It lives in `crates/hive-core/golden/ledger.txt`, a line for every version of every kind with its family, the hash of its schema and the hash of its golden file, beside the golden file of each in the same folder, `<kind>/v<version>.jsonl`. A golden file holds one event per line: a few of the kind's generated events that together fill every place of the kind, every field by its path and the variant that it sits under, and every variant, in the data and in the envelope, the fewest where the search for them ends within its limit and otherwise the greedy choice. What is missing of them is added by `HIVE_GOLDEN=add cargo test -p hive-core`, under `cargo test` and never under nextest. From the freeze of B07, [the guard of the contract freeze](#the-workflows) holds every line of the ledger and every golden file that the main branch has. Tests of `hive-core` hold the tables of kinds in [the event page](concepts/event.md#kinds) equal to the kinds of the code, and every kind to its golden file and its line, as [the stored form](concepts/event.md#the-stored-form) says. Beside the ledger, `crates/hive-core/golden/references.txt` names, for every kind, each place of its data that holds an id, with the type of the id, and each place that names something by another type, a name, an external id, a fingerprint, the key of a profile, a handle, a body, a class of tools, the setting of a dial, a point of the interceptor, a path in a workspace or a folder of a node, with what it names: a join to an event, the name of a definition, or a label. It is derived from the types and from one table of the tests, and written anew by the same command, as the exported schema is, so that its diff shows every reference that a change adds, moves or takes away. The same tests hold the column Carries of the event page to the fields of the kinds both ways, each closed list of the pages, such as the kinds of a needs-you item, to the values of its type in their order, every list of words of the exported schema to a page or to a reason why no page names it, and every variant of the errors of the domain to a generated draw that returns it.

Mutation testing adds the other half. On the pure cores it changes the code and expects a test to fail. The mutants that survive are listed, with a floor per crate.

## No model in a test

A test that calls a model costs money, takes minutes and passes on Tuesday and fails on Wednesday. Hive's tests do not call one. The fake harness plays what a session would have done, and the simulated clock plays the waiting.

That is possible because of what Hive is. It never runs an agent loop, so there is no prompt of its own to tune in a test. Where Hive does call a model (the planner's interview, a verifier, the analyser's diagnosis, the agent rung of a template) it starts an ordinary session, and in a test the fake harness plays that session.

Two things are checked against the real harness and a real model, under a cap.

| | What | How often | Costs |
|---|---|---|---|
| **the canary** | the newest release of the harness on a clean runner, with one real session. The shapes of hook payloads, status-line input, telemetry and the transcript are compared with the fixtures. A difference opens a ticket with the diff of shapes, which holds kinds, the places of keys that rules name, `?` for the rest, and types, and never a value | every night on Linux, and on Sunday on Windows and macOS: one session each | part of the cap |
| **the live smoke** | the canary's own sessions. Hive's totals for a day equal what the provider reports for that key, within 2 %, once that report covers the day | every night | at most one US dollar a night |

Both run on an API account whose key is a secret of the environment `canary`, never of the repository, which every branch reaches. A night holds at most one US dollar, and a session at most 0.30 US dollars: where a night runs more than one session, each is stopped lower, so that the caps of its sessions and a margin of 0.05 US dollars for each, for what a session spends after it is stopped, fit in the dollar. A re-run of a night starts no session and says so, and a run by hand holds a cap of its own. A subscription login is never placed on a runner. The smoke's own cost shows in Hive, under the project `hive`.

The smoke compares money at list price and tokens under the provider's own definitions; the one table `MAPPING` of [`tools/canary/smoke.mjs`](../tools/canary/smoke.mjs) maps Hive's totals to the provider's and names where Hive defines each. A day is the day in UTC on which a session started. A session that ran over midnight in UTC is left out, with the days that it touched, and the comparison says so. A day counts only where a request was made, and a day on which neither side saw one ends the row of nights that agree.

Hive's commands under the canary run with the key stripped from their environment. The hooks, the one command that a session is allowed to run (`node --version`) and the sub-agent inherit the harness's environment, the key included. The canary accepts that: the bench holds invented files alone, and the canary answers yes to no other question of permission, but in one case that the recording cannot tell. It answers yes only in the step that asks for that command, and only where the newest call of a tool that the hooks recorded since its last answer has not ended and is that command whole; where no such call is recorded yet, it waits for it, and answers nothing. The case is a run of that command that the harness allowed without asking, whose end is not recorded yet when the question of a second command of the same turn shows, before that command's own call. The first run by hand looks for a switch of the release that strips credentials from the processes that the harness starts; where it has one, the bench sets it and a test holds it.

A harness version that the canary has not seen is observed and never steered, as the [harness](concepts/harness.md#capabilities) page says. The supported range is `crates/hive-claude/src/versions/tested.txt`. A green canary on a release that it does not name uploads a patch that adds the line, while no open ticket of a finding names that release, and the patch lands in the name of block B12. A ticket of the canary carries the label `canary`, and one is kept per kind of finding; it names the systems that found it, and a night closes it only where it ran every one of them.

<!-- generated:live -->
| Phase | Block | Live |
|---|---|---|
| 0 | [B07](https://github.com/roomler/hive/issues/7) · Walking skeleton and the contract freeze | One hand-started session of the real harness, observed once, on the person's machine. |
| 1 | [B24](https://github.com/roomler/hive/issues/24) · Harness canary and live smoke | The canary and the smoke, nightly, on Linux. Weekly on Windows and macOS. |
| 1 | [B26](https://github.com/roomler/hive/issues/26) · Accept phase 1 · See | The acceptance run itself. |
| 2 | [B32](https://github.com/roomler/hive/issues/32) · Claude Code adapter: launch, steer, carry over | The steering canary, nightly, under the cap. |
| 2 | [B40](https://github.com/roomler/hive/issues/40) · Accept phase 2 · Steer | The week itself. |
| 3 | [B52](https://github.com/roomler/hive/issues/52) · Accept phase 3 · Launch | The ticket, the night and the stopped run. |
| 4 | [B56](https://github.com/roomler/hive/issues/56) · Generic ACP adapter (hive-acp) | A canary per supported agent, under a cap. |
| 4 | [B57](https://github.com/roomler/hive/issues/57) · oh-my-pi adapter (hive-omp) | A canary, under a cap. |
| 4 | [B62](https://github.com/roomler/hive/issues/62) · Accept phase 4 · Spread | The run itself. |
| 5 | [B68](https://github.com/roomler/hive/issues/68) · Accept phase 5 · Know | The ten questions and the rotation. |
<!-- /generated:live -->

## What no test covers

- **Whether an agent does good work** with a given role, brief or tier. A scenario says what a session does. It cannot say whether a real one would do it well. That is measured in use: the analyser reads real runs, and the optimizer's proposals are judged by cost per completed task.
- **A harness version released after the last canary.** The adapter observes it and does not steer it, until a canary has passed.
- **A machine or a network that no node of the test landscape has.** Such a cell is listed as untested. It is not assumed to work.
- **The vendors' terms.** Whether an account may be used in a given way is read by the person, again, before phase 2.
- **Months.** The soak simulates a week. What a year of events does to the database is found by use, and by the size and query budgets as they are approached.
- **Whether the picture is right.** "The run was watched live, and the picture was right" is a line only the person can tick.

## Acceptance

A phase is finished when it is in daily use, not when its tests pass. Its last block is the acceptance, and the checklist of that block is the phase's "Done when".

| Phase | Done when | In use for at least | Cells |
|---|---|---|---|
| **1 · See** | a real twelve-hour run with thirty-odd workers is drawn live, and its totals match a recount from the transcripts within 2 %. The recount is a program of its own, in another language, that shares no code with the importer | 3 days | an unmanaged node of each system, and a locked-down node in observe mode |
| **2 · Steer** | a week of real work ran with rotation through Hive only, including an account change, and the shadow report's predicted saving was checked against the measured one. The building of phase 3 falls into that week | 7 days | steering on a node of each system, and a rotation on a locked-down node |
| **3 · Launch** | one real ticket went from trigger to merged change through a workflow, a schedule fired overnight and caught up after the laptop slept, and a preflight stopped a run before its first session. The ticket is a block of phase 4 of the plan | 3 days | a launched swarm on a node of each system, and a schedule after sleep |
| **4 · Spread** | one run had workers on two nodes, used a target through a route, and had its change reviewed by another harness | 4 days | every cell of the table above |
| **5 · Know** | an agent in a fresh session answered "where did we decide this, and why" from the knowledge base, with the source | 2 days | a node of each system |

After each acceptance the plan is re-based: the measured agent-hours and cost of the blocks so far replace the planning constants, and the tickets still open are rendered again. See [the build plan](plan.md#re-basing).
