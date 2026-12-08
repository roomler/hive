# Node and landscape

> A **node** is a machine Hive knows about. A **landscape** is a named set of nodes together with the routes between them.

Cluster: where the work lives · Related: [Project](project.md), [Router](router.md), [MCP and connector](mcp-and-connector.md), [Vault](vault.md), [Cockpit](cockpit.md), [Knowledge base](knowledge-base.md)

## What it is

Two kinds of node matter:

- An **execution node** runs agents. It has at least one harness installed, at least one signed-in profile, and the Hive node agent.
- A **target node** is only acted on. Agents reach it over SSH, a database connection or an API. No harness runs there, and nothing of Hive is installed.

A **landscape** groups nodes that belong together: a home lab, one client's environment, one team's fleet. It also records **routes**: how one node reaches another. A route is direct, goes through a jump node, exists only while a VPN is up on some node, or rides a tunnel or overlay network.

Routes are the part that ad-hoc setups lose. "That VM is reachable only from the corporate laptop while its VPN is connected, and then through a tunnel" is knowledge that today lives in a person's head or in a handoff. In Hive it is a route, and connectors and placements are resolved against it.

## How it fits

```mermaid
flowchart LR
    subgraph L1["Landscape: home"]
        H["laptop<br/>execution node · home of the daemon"]
        B["build box<br/>execution node"]
    end
    subgraph L2["Landscape: client"]
        C["corporate laptop<br/>execution node"]
        V["application VM<br/>target node"]
        D[("database<br/>target node")]
    end
    B -- "node agent dials out" --> H
    C -- "node agent dials out" --> H
    C -- "route: VPN, then tunnel" --> V
    V -- "route: direct" --> D
    H -. "no route" .-> V
```

- The [router](router.md) places a session on an execution node. It considers what is installed there, which profiles are signed in, how loaded the node is and whether the work needs something only that node can reach.
- A [connector](mcp-and-connector.md) names a target. Hive works out from the routes on which node the connector's command has to run, or which tunnel to open first.
- Each execution node has capacity limits: concurrent sessions, memory, CPU. A coordinator cannot start more workers than the node allows.

## Across projects

Nodes and landscapes belong to the installation, not to a project. They are defined once under `~/.hive/`, and each [project](project.md#what-is-shared-across-projects) names the landscapes it may use.

Three things follow:

- **Facts about a machine are filed under the machine.** What is installed, which shell works, what is broken: any session placed there finds them, whatever its project. See [Knowledge base](knowledge-base.md#across-projects).
- **A node's capacity is shared.** The limit on concurrent sessions counts the sessions of all projects together.
- **A node can declare something only one job may hold at a time**, such as a GPU. A step that needs it waits its turn across all projects, and the cockpit shows the wait as a wait.

## The landscape view

*Asked for in the second review: a tab that shows the landscape.*

The diagram above is drawn by hand. The landscape view is the same drawing, made from the landscape files and from events, with what is true right now.

| It draws | With |
|---|---|
| each **landscape** as a group | its name, and the projects that may use it |
| each **execution node** | online or not, harnesses and their versions, the profiles signed in, sessions against its limit, what it holds exclusively and who has it now |
| each **target node** | the [connectors](mcp-and-connector.md) that name it, and the node their tools run on |
| each **route** | its kind (direct, jump node, VPN, tunnel), what it depends on, and whether it is usable now |
| each **session** | on its node, coloured by project. It opens the agent's card in the [execution graph](run.md#the-execution-graph) |

Questions it answers at a glance:

- Where is my work running now, and which node is full?
- From where can this system be reached? Which route is down?
- What is installed where? Which node still has the old harness version?
- Who holds the GPU, and who waits for it?

A thing in the view opens into what the [knowledge base](knowledge-base.md#relations-and-the-knowledge-graph) holds about it: the facts filed under a node, the connectors and handles that depend on it, the runs that used it.

**Whether a route is usable is checked, not assumed.** The node agent at the route's start runs the check: is the VPN up, does the tunnel answer, how long does a round trip take. That is code and costs nothing. It runs when a person asks, and it runs in the [planner](planner.md)'s preflight for every route a run will need, so no agent of the work starts towards a system it cannot reach.

The view can be narrowed to one or more projects. It then shows the landscapes those projects may use and marks the nodes that carry their sessions. See [Cockpit](cockpit.md#narrowing-to-projects).

From the view a person can drain a node and can check a route. Everything else about a landscape is changed in its file.

```text
$ hive nodes --project shop-backend
LANDSCAPE  NODE         KIND       STATE     SESSIONS  HARNESSES           NOTE
home       laptop       execution  online    3 of 6    claude-code, codex  home of the daemon
home       build-box    execution  online    1 of 8    claude-code         gpu: free
client     corp-laptop  execution  online    0 of 4    claude-code         vpn: up
client     app-vm       target     reachable from corp-laptop
client     database     target     reachable from corp-laptop, through app-vm

$ hive routes check corp-laptop database
vpn:corp        up since 17:02
tunnel:app-vm   open · 38 ms
app-vm          reaches database directly
verdict         reachable · checked in 0.4 s, by code
```

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| SSH and its config, VPN clients, tunnel and overlay tools | the registry of nodes and the routes between them |
| an overlay network's own peer list (one landscape provider among several) | one view over several providers: a static inventory file, SSH config, an overlay's peers |
| the harness, installed and signed in on each node by the person | discovery of what is installed and which profiles exist; capacity limits; online state |
| an overlay network's admin page, a hand-drawn network diagram | one drawing of nodes, routes and sessions that is made from the files and the events, and so stays true |

The node agent is the same binary as the daemon in a different mode. It dials out to the home daemon, so a node needs no inbound port. It starts sessions locally, forwards [events](event.md), and holds nothing that the home daemon does not also hold.

## Sketch

```toml
# ~/.hive/landscapes/client.toml   (syntax not final)
[[node]]
name = "corp-laptop"
kind = "execution"
max_sessions = 4
exclusive = ["gpu"]       # one holder at a time, across all projects

[[node]]
name = "app-vm"
kind = "target"

[[route]]
from = "corp-laptop"
to   = "app-vm"
via  = ["vpn:corp", "tunnel:app-vm"]
```

## Open questions

- Transport between a node agent and the home daemon: an SSH-forwarded connection, or an overlay network when one is present. Both should work. Which is the default? See also [remote control](../later.md#remote-control).
- Does the home daemon ever move, or is it pinned to one node per installation? Pinned is simpler and is the proposal.
- Hostnames of client machines are sensitive. Landscape files therefore live under `~/.hive/`, never in a project repository. The landscape view and a tree published to a ticket show the name the person gave a node, not its hostname.
- How often is a route checked when nobody asks? A check costs little, and a VPN that is probed every minute may be noticed by whoever runs it. The proposal: on demand, in the preflight, and when a connector fails.
