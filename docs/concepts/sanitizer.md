# Sanitizer

> The interceptor rules that keep secret values out of what a model reads and out of what Hive stores.

Cluster: seeing and steering · Related: [Vault, secret and handle](vault.md), [Interceptor](interceptor.md), [Prompt](prompt.md), [MCP and connector](mcp-and-connector.md), [Harness](harness.md), [Template](template.md)

*Not on the original concept list. It was asked for in the second review of this design: something that makes sure no secret ever reaches a prompt.*

## What it is

The [vault](vault.md) keeps secrets away from models by construction. Prompts carry handles, and values go to tools. That holds for the secrets Hive hands out. It does not cover the ones that arrive some other way: a connection string pasted into a prompt, a `.env` file an agent reads, a token in a log, a password quoted in an old handoff.

The sanitizer covers those. It stands at every door through which text can reach a model, and at the door to Hive's own store. It is code. No model takes part, because a model that checks a text for secrets has read them.

## The doors

What the sanitizer can do differs from door to door. That difference is the exact extent of the promise.

| Door | Example | What the sanitizer does |
|---|---|---|
| **text Hive puts together**: a brief, a handoff or a pack, memory, a knowledge-base hit, a message between agents, an answer from the inbox, the text of a ticket | a handoff that quotes a connection string | checks it before it is sent, and rewrites it. Nothing leaves unchecked |
| **a prompt the person types into a harness** | a pasted line from a `.env` file | holds the prompt and says why. A hook can stop a typed prompt. It cannot rewrite one |
| **a tool call about to run** | reading a key file, printing the environment | refuses the call, by rules on paths and commands. The value never leaves the disk |
| **a result from a connector's tool** | a database row that holds a token | rewrites it in the [tool gateway](interceptor.md), before the harness receives it |
| **a result from a tool that the harness runs itself**: its own, or an MCP server's that the gateway does not front | a log file with a bearer token in it | rewrites it where the harness lets a hook change a result. Elsewhere it can only notice afterwards |
| **what Hive stores and publishes**: event bodies, transcript copies, the index, ticket comments, exported telemetry | a transcript copy that holds what a tool printed | checks it before it is written |

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    PE(["person"]) -- "a typed prompt:<br/>held on a match" --> HA
    HI["HIVE<br/>brief · handoff · memory ·<br/>search hit · message · answer"] -- "checked and rewritten<br/>before it is sent" --> HA
    HA["HARNESS<br/>what the model reads"]
    HA -- "a tool call: refused<br/>by path and command" --> TO["files and shell<br/>on the node"]
    TO -- "a result: rewritten where<br/>the harness allows it" --> HA
    HA -- "a connector's tool" --> GW["tool gateway:<br/>results rewritten here"]
    GW --> CO["external system"]
    HA -. "events and bodies" .-> ST[("Hive's store:<br/>checked before writing")]
```

The fifth door is where the promise ends. Where a harness runs its own tool and gives the result to the model before any hook can change it, the secret has been read by the time Hive sees it. The sanitizer then does three things. It records the exposure, with the call whose result held the value. It keeps the value out of everything Hive stores. And it raises a [needs-you item](needs-you.md) that names the handle to rotate. The third door exists to keep this rare: a file that is never read exposes nothing.

Whether a hook may rewrite a tool result is a [capability](harness.md#capabilities) that an adapter declares, and the cockpit shows it for each harness.

## How a secret is recognised

| Way | Finds | Certainty |
|---|---|---|
| **a known value** | every value the vault holds, also in its usual encodings: base64, URL-encoded, hexadecimal | exact |
| **a pattern** | the forms secrets come in: provider key prefixes, private key blocks, signed tokens, connection strings with a password in them | high |
| **a path or a command** | files that hold secrets by convention (`.env`, key files, credential stores), and commands that print the environment | by rule |

**The vault does the matching.** The sanitizer hands the text to the vault's matcher on the same node, and gets back positions and handle names. It never holds a value itself. The check runs on the node where the text is, and it does not need the home daemon. The matcher keeps keyed fingerprints of the values and no value, as the [vault](vault.md#the-net-under-it) page says.

A value too short to match safely is not guarded by value. A four-digit PIN would match half the numbers in a log. The vault says so when such a secret is stored, and delivers it by brokered connection only.

## What happens on a match

| Matched | Where the text can be rewritten | Where it cannot |
|---|---|---|
| a known value | it is **replaced by its handle**. The model reads `vault:client/reports-db`, which is what the text should have carried from the start | the prompt is held, or the call is refused |
| a pattern | it is **masked**: `[masked: looks like a private key]` | the prompt is held, or the call is refused |

Every match is an [event](event.md): the door, the action, the handle or the name of the pattern, the agent and the run. A pattern is named with the project that added it, or none for one of the installation's own, the ones that ship with Hive among them, since a project's patterns are in force together with its ancestors' and a pattern's name is unique only within the project that adds it. At the door of a tool call or of a result, it names the call by the harness's id and the tool. It never holds the value.

A match is a value that a handle or a pattern found. A call that a rule on paths or commands refuses is no match: it is an event of the kind `rule.decided`, which names the call by the harness's id and the tool. A call that is refused, for a match or by such a rule, ends as refused, which is the fact, and the event of what refused it says why. The card of the agent in the [execution graph](run.md#the-execution-graph) shows the count.

A masked value that is not in the vault is a secret nobody manages. It appears in the [secrets view](vault.md#the-secrets-view) as "caught, not in the vault", with an offer to store it.

A held prompt is not lost. The person is told which part matched, by position and not by value, and sends it again with a handle in its place.

## Rules

- **Code only.** Never a model, at any door. A project adds patterns and paths as data. It does not add a script here, because every prompt and every tool call passes these doors and each has to be answered in milliseconds. See the ladder in [Template](template.md#the-ladder-code-before-models).
- **A limit, not a default.** Down the [project tree](project.md#the-project-tree) the sanitizer can only be tightened. A project adds patterns. It cannot remove one, and it cannot switch the sanitizer off.
- **Unchecked means unsent**, for everything Hive puts together. If the matcher cannot run, Hive sends nothing.
- **A hook says what it does when it cannot ask.** The proposal: a prompt nobody typed is held. A prompt the person typed passes, and is recorded as unchecked, by the event `secret.passed`. What is found later in what passed is such an event too, and names the event that holds it.
- **False alarms can be corrected.** A masked text that was no secret, such as a hash or a test fixture, can be allowed by the person, by exact value or by path. The allowance is a line in a file, and the event `secret.allowed`, which names the person and the pattern and holds neither the text nor a hash of it. A handle is never allowed.
- **It is the net, and the vault is the floor.** The sanitizer does not make it acceptable to hand a value to a model. A secret that Hive knows should never be somewhere a pattern has to find it.

## What it does not do

- It does not read the traffic between a harness and its provider. That would take the [model gateway](interceptor.md), which stays off by default.
- It does not judge meaning. "The password is the name of my dog" passes.
- It does not see what a person types into an [open terminal](../later.md#remote-control) on a node.
- It does not clean a transcript the harness has already written. Hive's copy is checked. The harness's own file belongs to the harness.
- It does not check what the person reads of a [conversation](session.md#the-conversation-read-live). Each value of the vault stands there as its handle. A secret that no handle covers is shown, as the harness shows it.
- It does not read images. A screenshot can show a key, and a text matcher will not find it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| secret scanners for repositories, and their rule sets | the same rules at the doors of a prompt, before the text is read and not after it is committed |
| a harness's permission rules, which can deny a path or a command | the deny rules for secret files, written once and compiled for each harness |
| redaction in logging and telemetry pipelines | one matcher for prompts, results, storage and export |
| the vault's knowledge of its own values | known values replaced by their handles, exactly |

## Sketch

```toml
# ~/.hive/sanitizer.toml   (syntax not final)
[known_values]
encodings  = ["plain", "base64", "url", "hex"]
min_length = 12

[patterns]
use = ["builtin"]                      # the rule set that ships with Hive

[[patterns.add]]
name  = "internal-api-token"
match = 'itk_[A-Za-z0-9]{32}'

[deny]
read    = ["**/.env", "**/.env.*", "**/*.pem", "**/id_ed25519", "**/credentials.json"]
execute = ["env", "printenv"]

[doors]
typed_prompt = { on_match = "hold",    when_unreachable = "pass-and-record" }
sent_prompt  = { on_match = "rewrite", when_unreachable = "hold" }
tool_result  = { on_match = "rewrite-or-report" }
```

## Open questions

- What should a hook do when the node agent cannot be reached? The proposal above lets the person's own typing through and holds everything else.
- Checks for random-looking strings find unknown secrets, and they also flag hashes, ids and test data. The proposal: patterns with a known form are on by default, and the randomness check is switched on per project.
- Should the same matcher guard the way out for names that are sensitive without being secrets, such as a client's hostnames, before text goes into a public repository or a ticket? It is the same mechanism with another list. The proposal: yes, later, as a second list with doors of its own.
- A secret that was exposed has to be rotated. Should Hive do that through the vault's backend, or only say so? The proposal: only say so.
