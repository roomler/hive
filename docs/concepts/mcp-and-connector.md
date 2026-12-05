# MCP and connector

> An **MCP server** is a process that offers tools to harnesses over the Model Context Protocol. A **connector** is a configured link to one external system: how to reach it, which tools it offers and which secret it needs.

Cluster: what agents can use · Related: [Tool](tool.md), [Vault](vault.md), [Node and landscape](node-and-landscape.md), [Interceptor](interceptor.md), [Cache](cache.md)

## What it is

MCP is the wire: one protocol by which any harness can use any tool server. Every harness Hive targets is an MCP client.

A **connector** is what a person actually means by "the production database" or "the YouTube channel". It bundles four things that are otherwise scattered:

| Part | Example |
|---|---|
| **what** | a Postgres database, a GitHub repository, a browser profile, a GPU rental API |
| **how** | the MCP server (or plain CLI) that talks to it, with its arguments |
| **where from** | the [node](node-and-landscape.md) that can reach it, and the [route](node-and-landscape.md) |
| **with what** | the [handle](vault.md) of the secret it needs |

It also says which of the server's tools are offered, and to which [roles](agent.md).

## How it fits

```mermaid
flowchart LR
    R["role: analyst<br/>may use connector:reports-db"] --> A["agent on the laptop"]
    A -- "MCP" --> G["Hive: resolve the connector"]
    G --> V["vault: handle to credential"]
    G --> L["landscape: reachable only<br/>from corp-laptop, via VPN"]
    L --> S["MCP server started on corp-laptop"]
    S --> DB[("reports database")]
    V -. "injected at the server,<br/>never shown to the agent" .-> S
```

The agent asks for rows. It never sees the password or the hostname, and it does not need to know that the query ran on another machine.

## Three rules

1. **Keep the tool set stable inside a session.** Tool definitions sit at the very front of every request. Adding or removing a server in the middle of a session rewrites the whole prompt [cache](cache.md). Connectors are chosen at launch, from the role and the project.
2. **Offer fewer tools.** Every tool definition costs context on every request. A connector lists the few tools a role needs, not everything the server exposes.
3. **Run the server where the system is reachable.** The connector follows the landscape. The agent's node may be a different one.

## The gateway

An optional [interceptor](interceptor.md) can sit in front of several MCP servers as a single endpoint. It is worth having when a connector needs one of these:

- a secret injected, so that it never enters the agent's process;
- an audit record of every call;
- an allow or deny decision per call;
- what comes back checked by the [sanitizer](sanitizer.md) before the harness receives it.

A connector that needs none of these is wired straight into the harness's own MCP configuration.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| MCP, and a large catalogue of servers | nothing new on the wire |
| each harness's MCP configuration file and flags | connectors rendered into that configuration at launch |
| trackers, databases and browsers with their own servers | the binding to a node, a route and a handle |

## Sketch

```toml
# ~/.hive/connectors.toml   (syntax not final)
[[connector]]
name    = "reports-db"
kind    = "postgres"
server  = { command = "postgres-mcp", args = ["--read-only"] }
runs_on = "corp-laptop"
secret  = "vault:client/reports-db"
tools   = ["query", "list_tables"]
roles   = ["analyst"]
```

## Open questions

- Remote execution of an MCP server on another node: through the node agent, or through an SSH session per call? The node agent is the proposal. It is already there and already authenticated.
- The MCP specification changed its transport and session model in 2026, and harnesses adopt revisions at different speeds. The toolbelt and the gateway have to serve both shapes for a while.
