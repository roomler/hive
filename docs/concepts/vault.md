# Vault, secret and handle

> A **secret** is a credential value that must not reach a model or a transcript. The **vault** is where secrets are kept and from which they are brokered to tools. A **handle** is the reference that prompts, briefs and configuration carry instead of the value.

Cluster: what agents can use · Related: [Sanitizer](sanitizer.md), [MCP and connector](mcp-and-connector.md), [Account](account.md), [Interceptor](interceptor.md), [Node and landscape](node-and-landscape.md), [Knowledge base](knowledge-base.md)

## What it is

One rule governs this area: **a secret reaches a tool, never a model.** Whatever a model can read ends up in a transcript, in a prompt cache at the provider, possibly in a handoff, and possibly in a ticket comment. A database password does not belong in any of those.

So everything a person or an agent writes carries a handle: `vault:client/reports-db`. The value exists in two places only: the vault's backend, and the process that needs it for the moment it needs it.

The vault is a **broker over existing stores**. It is not a new cryptographic store.

| Backend | For |
|---|---|
| the operating system's keyring | one person on one machine |
| encrypted files (age) | secrets that travel with a private repository |
| an external secret manager, where one exists | teams |

## How a secret is delivered

From weakest to strongest:

| Mode | How | The agent can see the value? |
|---|---|---|
| **environment** | the value is put in the session's environment at start | yes, if it prints its environment |
| **helper** | the harness or tool calls a helper command when it needs the key. This is how an API key for an [account](account.md) is supplied | no, but the process holds it |
| **brokered connection** | Hive opens an authenticated endpoint (a local port, a tunnel, a signed request) and gives the agent only `host:port` or a ready tool | no |

```mermaid
sequenceDiagram
    participant A as Agent
    participant T as Toolbelt
    participant V as Vault
    participant S as Target system
    A->>T: connect("vault:client/reports-db")
    T->>V: may this agent, role and project use this handle here?
    V-->>T: yes
    T->>S: open an authenticated connection
    T-->>A: localhost:54021, read-only
    Note over A,S: the agent queries through the endpoint and never held the password
    T->>V: audit event: who, which handle, when, from which node
```

Brokered connections are the goal for databases and remote shells. Environment delivery is the pragmatic start, for tools that only read a variable.

## Scope and audit

A handle has a scope: which [projects](project.md), [roles](agent.md) and [nodes](node-and-landscape.md) may use it. A scope that names a project covers the projects below it. A [sealed project](project.md#sealed-projects) inherits no handles and is granted its own by name. Every use is an [event](event.md). Reading a production credential can also require a person's yes, as a [needs-you item](needs-you.md) of the kind `handle`, which only the person answers. The item's answer is the decision: the use or the denial that follows names the item.

## The net under it

Handles keep the secrets Hive hands out away from models. They do nothing about a secret that arrives another way: pasted into a prompt, read from a `.env` file, printed into a log. The [sanitizer](sanitizer.md) stands at the doors for those. It asks the vault to do the matching, because only the vault knows the values. A known value found in a text is replaced by its handle.

That is a net. It does not make it acceptable to hand a value to a model.

## The secrets view

*Asked for in the second review: a way to view and search secrets, next to the knowledge base.*

The view lists **handles**. No surface of Hive prints a value: not the browser, not the terminal UI, not the command line. A person who needs to read one uses the backend's own tool.

For each handle it shows:

| Column | Content |
|---|---|
| handle | the name, such as `vault:client/reports-db` |
| backend and place | which store holds the value, and on which node |
| delivery | environment, helper or brokered connection |
| scope | the projects, roles and nodes that may use it |
| needed by | the [connectors](mcp-and-connector.md) and accounts that name it |
| last use | who, when, from which node, in which run |
| caught | how often the [sanitizer](sanitizer.md) found its value where it did not belong, and at which door |
| age | when the value was stored, and when it was last marked as rotated |

Below the handles is a second list: **caught, not in the vault**. These are pattern matches the sanitizer masked whose value no handle covers, each with the door, the agent and the run. Such a value is a secret nobody manages. The view offers to store it under a handle.

It can be searched by name, and narrowed by project, node, connector and backend. Each handle opens into its place in the [knowledge graph](knowledge-base.md#relations-and-the-knowledge-graph), which answers the question that matters before a rotation: what uses this.

```text
$ hive secrets --project shop-backend
HANDLE                    BACKEND  DELIVERY  SCOPE                       LAST USE             CAUGHT
vault:client/reports-db   keyring  brokered  shop-backend · corp-laptop  developer-2 · 21:10  1
vault:client/tracker-api  age      helper    shop-backend                coordinator · 20:02  0
vault:shared/registry     keyring  env       installation                developer-1 · 19:31  0

caught, not in the vault (1)
  looks like a private key · tool result · developer-1 · export-214 · masked

$ hive secrets uses vault:client/reports-db
needed by   connector reports-db
runs on     corp-laptop, which reaches the reports database over the VPN route
used by     export-214 (developer-2, 6 queries) · export-198 (last week, 11 queries)
rotate it   and these keep working: the connector reads the handle at each use
```

## What is not in the vault

Subscription logins. They are created by the vendor's own login on each node and stay inside the harness's own storage. Hive never reads, copies or moves them. See [Account](account.md).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| keyrings, age, external secret managers | handles and scope over them |
| helper commands in harnesses for API keys | the helper wired to the vault |
| SSH agents, database proxies, tunnels | brokered connections bound to a [connector](mcp-and-connector.md) and a [route](node-and-landscape.md) |
| `.env` files that every session can read | nothing. Those are what this page is meant to replace |

## Open questions

- How far to go, and when? An earlier design reached a full policy language, leases and rotation, and that weight helped sink it. The proposal: handles, scope lists and audit first, brokered connections for databases and SSH second, and nothing further until a real need shows up.
- Where does a secret live when the tool that needs it runs on another node? The node agent fetches it for that one use, or the secret is stored on that node. The second keeps values local and is the proposal.
- What does the matcher for the [sanitizer](sanitizer.md) keep? Matching needs something of every value in scope on a node. Holding the values in the vault's memory is the simplest and the fastest. Holding only a keyed fingerprint of each value and of its usual encodings means a node never keeps a value it is not delivering. The proposal: fingerprints, taken when a value is stored or first delivered, and a measurement of what that costs on a large tool result.
- A value stored straight into a backend, without Hive, is unknown to the matcher until its first delivery. Should `hive secrets` list handles whose value was never seen? The proposal: yes, marked as such.
