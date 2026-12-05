# Cockpit

> The overview of runs, the inbox, limits and cost, in the terminal and in the browser.

Cluster: seeing and steering · Related: [Run](run.md), [Needs you](needs-you.md), [Cost](cost.md), [Cache](cache.md), [Account](account.md), [Observability](observability.md), [Project](project.md), [Node and landscape](node-and-landscape.md), [Knowledge base](knowledge-base.md), [Template](template.md)

## What it is

The cockpit is the first screen. It answers four questions, in this order:

1. **Where am I needed?** The [inbox](needs-you.md).
2. **What is running, and how is it going?** The runs, as trees.
3. **How much room is left?** Limits per account and budgets.
4. **Where did the money and the time go?** Cost by run, project, tier and role.

It is a view. All of it is computed from [events](event.md). Nothing in it is a second source of truth.

## One model, three renderings

| Surface | For | Built with |
|---|---|---|
| terminal UI (`hive tui`) | a pane beside the editor's terminal | a terminal UI library |
| web UI | the full picture, the interactive graph, history | a single-page app served by the daemon |
| CLI (`hive status`, `hive inbox`, `hive tree`, `hive cost`) | scripts, quick looks, other agents | plain text and JSON |

All three read the same API. A run can also publish its tree as Mermaid text into its ticket, which makes a fourth, static rendering.

## The terminal layout

```text
 HIVE  laptop · 3 nodes online · projects: all                Fri 4 Dec  22:14
+- NEEDS YOU (4) ------------------------------------------------------------+
| 1  reviewer   shop/export-214    keep the retry?    3 blocked  cold in 9m  |
| 2  finish-1   media/ep-7         listen to take 4              cold in 31m |
| 3  ep-7       media/ep-7         budget $229 of $250: raise it?            |
| 4  planner    media/ep-8         plan: 1 question              not started |
+- RUNS (4 active) ----------------------------------------------------------+
| > export-214   shop-backend   3h12m   $18.40   [#####---] 4/6    needs you |
|    plan          code                     <1s    matched · green     $0.00 |
|    coordinator   deep      A  laptop  g2  3h12m  warm 38m  ctx 41%   $6.10 |
|    |- developer-1  standard  A  w1      g1  47m    done              $3.20 |
|    |- developer-2  standard  B  w2      g3  2h31m  running           $4.75 |
|    |- researcher   fast      A  in-session  6m     done              $0.35 |
|    `- reviewer     deep      C  codex   g1  1h04m  WAITING 12m       $4.00 |
|   ep-7          media          12h25m  $229     [#######-] 7/8   running   |
|   nightly-import  books        00h04m  $0.60    [########] done            |
+- LIMITS -----------------------------+- TODAY -----------------------------+
| A  5h [####----] 46%   wk [######--] | $251   deep 61%  standard 30%       |
| B  5h [########] 96%   wk [#######-] |        fast 6%   bulk 3%            |
| C  5h [#-------] 12%   wk [##------] | cache hit 97%   cold starts 4  $11  |
+--------------------------------------+-------------------------------------+
 i inbox  r runs  t tree  c cost  a accounts  n nodes  s schedule  p projects
```

Every row of a run's tree carries its **duration**, next to its cost: the run from its trigger, an agent from its first session, and the plan, a script or a gate for as long as it took. Cost adds up along the tree. Time does not, because workers run side by side. See [Run](run.md#durations).

## The tabs of the web UI

The browser has room for more than the first screen. It has five tabs, and the same [project filter](#narrowing-to-projects) holds across all of them.

| Tab | Shows | Described in |
|---|---|---|
| **Cockpit** | the panels below | this page |
| **Execution graph** | one run as a tree of cards, each card opening into what the agent was given and what it used | [Run](run.md#the-execution-graph) |
| **Landscape** | nodes, the routes between them, the connectors that run on them, and which sessions are where | [Node and landscape](node-and-landscape.md#the-landscape-view) |
| **Knowledge** | a search over the knowledge base, the relations of a hit drawn as a graph, and the secrets view | [Knowledge base](knowledge-base.md#relations-and-the-knowledge-graph), [Vault](vault.md#the-secrets-view) |
| **Templates** | the templates in force, where each stands on a run's path, and how often each needed a model | [Template](template.md) |

The terminal UI keeps to the first screen and the tree. The command line reaches the rest as text: `hive nodes`, `hive search`, `hive secrets`, `hive templates`.

## Narrowing to projects

A person with six projects rarely wants all six on the screen. Every tab and every command can be narrowed to **one or more projects**.

- **A set, not a single choice.** Two projects that share a release can be looked at together.
- **A parent stands for its subtree.** Choosing a project that has children chooses them too, as it does for settings in the [project tree](project.md#the-project-tree).
- **It holds.** The choice stays when the tab changes. It is part of the address in the browser, so a narrowed view can be kept as a bookmark. On the command line it is `--project shop-backend,books`.
- **It narrows the view, not the rules.** Routing, limits and seals work as before.

What narrows, tab by tab:

| Tab | With a set of projects chosen |
|---|---|
| Cockpit | the inbox, the runs, the proposals and the spend of those projects. Limits stay whole, because an account serves every project, and the share those projects used is marked |
| Execution graph | the runs of those projects |
| Landscape | the landscapes those projects may use, with the nodes that carry their sessions marked |
| Knowledge | entries those projects own, and the node, landscape and personal entries related to them. Handles in their scope |
| Templates | the templates in force for those projects, after inheritance |

What belongs to no project, such as the person's own memory or a fact about a node, is listed under the installation and stays visible unless it is switched off.

A [seal](project.md#sealed-projects) binds agents. It does not bind the person's own view: the owner of the installation can look at a sealed project next to an open one.

## Panels

| Panel | Shows | Acts |
|---|---|---|
| **Needs you** | open items by cost of delay, among them a [plan](planner.md) that waits for an answer or an approval | answer, defer, open the session |
| **Runs** | each run's tree with the card numbers and durations | stop, pause, rotate an agent, attach to a session |
| **Limits** | each account's windows, burn rate, reset time, and its place in the [order](account.md#the-order) | reorder, or skip an account |
| **Proposals** | what the [analyser](analyser.md) and the [optimizer](optimizer.md) suggest, by expected saving | accept, edit, reject |
| **Spend** | today and the week, by project, tier, role | set or change a budget |
| **Cache** | sessions about to go cold, and what that will cost | keep alive, rotate now |
| **Nodes** | online, load, sessions, harness versions. The Landscape tab draws the same with its routes | drain a node |
| **Schedule** | next firings, last results | run now, pause |
| **Search** | the [navigator](knowledge-base.md). The Knowledge tab adds the relations of each hit | open a run, a handoff, a session |
| **Secrets** | handles, where each is used, and what the [sanitizer](sanitizer.md) caught. Never a value | grant or withdraw a scope, mark a handle as rotated |
| **Templates** | which templates acted on today's runs, how long each took, and the share of uses that needed a model | open a definition |

## Inside the editor

The person works in an editor's integrated terminal. The cockpit meets them there in three ways, from least to most effort:

- `hive tui` in a second terminal pane;
- the web UI in the editor's built-in browser;
- a panel inside the harness's own interface, where the harness allows extensions to add one, showing the tree of the session at hand.

A dedicated editor extension is possible later. Nothing depends on it.

## What the cockpit is not

- Not a terminal multiplexer. It does not host sessions. It shows them and can attach to them.
- Not a chat client. Prompts are sent where the session lives. The cockpit sends the short answers the inbox needs.
- Not a general telemetry dashboard. For arbitrary charts, the same data is exported in a standard format. See [Observability](observability.md).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| a harness's own view of its background sessions on one machine | every harness, every node, one tree per run |
| a status line per terminal | the same numbers for all sessions at once |
| usage commands per account | limits next to the work that consumes them |

## Open questions

- The web UI is a Vue single-page app embedded in the binary. That is decided. The library that draws the execution graph is not chosen yet.
- How much history does the terminal UI need? The proposal: live state and today. History belongs in the browser.
- Should the project filter be remembered between visits, or start at "all" each time? The proposal: remembered per surface, and always shown in the header, so that a narrowed view is never mistaken for the whole.
- Five tabs is the count the second review arrived at. History and cost reports are views inside the Cockpit tab for now. They may want tabs of their own once there is a month of data.
