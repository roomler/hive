# Hive, for a coding agent

Hive is a control plane for coding agents, and it is built in blocks. A block is one ticket and one run, and it owns paths in the repository that no block built beside it changes.

This page is the short form of [CONTRIBUTING.md](CONTRIBUTING.md), for a session that is about to change the repository. Where the two differ, CONTRIBUTING.md decides.

## Every change

- **One change, one block.** The branch is named after the block: `b08-event-store`. The text of the pull request holds one line `Block: B08` and one line `Ticket: #8`, each once. The ticket is the open ticket of the block, or an open contract-change ticket in the name of the block that carries the label `approved`. A fix to code that is already merged is made in the name of the block that owns the path.
- **A change keeps to the paths of its block and to the shared paths that are open to it.** `node plan/owners.mjs who <path>` names the owner of a path. `just owners B08` holds the change against the map. It reads `origin/main` as the checkout last fetched it, so fetch first. It and the lint of the map count every new file that git does not ignore, committed or not, so a scratch file is kept outside the checkout or named in `.git/info/exclude`.
- **A shared path is changed under its rule**, which stands at the top of [`plan/owners.toml`](plan/owners.toml). In the manifest of a crate, and in a file that names the modules of several blocks, a block adds or removes its own lines and changes no other. In the docs it corrects the pages of what it built. The lock files are written by cargo and npm, never by hand.
- **A path that nobody owns is new ground or a contract change.** New ground is a folder or a file with a plain name, a file with the one ending `.rs`, `.ts`, `.vue` or `.css`, under `src`, `tests` or `fixtures` of a crate in which the block owns a path, or under `ui/src` and `ui/tests` where it owns a path under `ui/`. The block adds it to its own list in the map, in the same change, and changes no other line of the map. [New ground](CONTRIBUTING.md#new-ground) lists the rest of what the check asks. Everything else, and whatever several blocks build on, is asked for with a contract-change ticket: a new crate, a line under `[workspace.dependencies]`, a recipe of the `justfile` for a block that does not hold that file in turn, a settings file, a folder at the top of the repository, a path that moves. The ticket is made with the form "Contract change", which sets its label and writes the heading under which it names its block once, by someone who may write to the repository. The person approves it, and the label `approved` records that. The person puts it on, or an agent does, on the person's words for that ticket given in its session or on a standing rule for its kind, with a comment on the ticket that quotes those words or names that rule and the day the person said so. The change is then made in a pull request of its own, in the name of the block that owns the path.
- **A contract after the freeze only grows.** The gate runs the guard of the contract freeze, `tools/ci/frozen.mjs`, on every change. It refuses a change that takes back or changes what the main branch holds of the ledger of kinds, the golden files of the events, the envelope of the event schema, the document of the API and the formats of the test kit, and words that only describe may change. `node tools/ci/frozen.mjs --base origin/main --head HEAD` gives its answer before a pull request. [A contract change](CONTRIBUTING.md#a-contract-change) says how a contract grows.
- **The plan under `plan/` is B01's**, but for the new ground that a block adds to its own list in the map. It changes on a decision of the person, in a pull request of its own that names B01. A block is changed in its source file under `plan/blocks/`, never in its ticket.
- **A change brings the tests that its ticket names.** No test calls a model or needs a network, but the two that [the testing page](docs/testing.md#no-model-in-a-test) names. No code reads the real clock or waits for real time, in a test or outside one, but where [`clippy.toml`](clippy.toml) and [the testing page](docs/testing.md#the-test-kit) allow it by name: time comes through the clock of `hive-core`, which a test moves by hand. What differs between Windows, macOS and Linux is tested on all three.
- **The repository is public.** It holds no secret. It holds no name of a real machine, organisation or person, no real path and no real value: in a fixture, an example or a log, and in what is written about a change, which is the message of a commit, a ticket, the text of a pull request and a comment. A product that the docs name, and the author and co-author lines that git and the forge write, are no such name, and a measured number that names nothing is no such value. Sample data uses invented names. A recording of a real session enters only through the scrubber of the test kit. No code opens the credential file, the keychain entry or the token file of a harness.
- **Prose is plain and declarative**, in British spelling, which no check holds. It uses the words of the [glossary](GLOSSARY.md), each with its one meaning: a ticket and not an issue, a node and not a host. No page holds an en or em dash, and the scripts of the plan refuse one in a block.

## The commands

`just` alone lists them all.

| Command | When |
|---|---|
| `just ci` | before a pull request: the Rust workspace, the plan and the docs, the scripts under `tools/`, the web UI |
| `just test hive-store` | the tests of one crate, while working on it |
| `just owners B08` | the change against the ownership map |
| `just ready B08` | before a block starts: every block it starts after is closed, and no open pull request of another block touches its paths |
| `just plan` | after a change to a page, the plan, the map or the manifest of a crate: the docs, the tests of the scripts of the plan, and the lint of the map and of the manifests. `node plan/render.mjs` writes the generated tables again |

CI runs more than `just ci`: `just lint`, `just cover`, `just doctest`, `just twins`, `just spell`, `just deny`, `just advisories` and `just workflows`. `just` alone says which tool each needs, and [`ci.yml`](.github/workflows/ci.yml) names its version.

## Review and merge

A change is reviewed in a fresh session, from the diff and the ticket, and never from the conversation that wrote it. The merge is the person's decision, until a standing rule decides it for a kind of change. No agent merges a change without one of the two. The merge of a change that names B01 is the person's decision for that change. The person merges it, or an agent does, on the person's words for that pull request or its ticket given in the agent's session, with a comment on the pull request that quotes those words and the day the person said so. No standing rule decides that merge. A pull request holds one commit when it lands, and the message of that commit is the one that lands. Once every required check has passed, it enters the merge queue through `node tools/ci/genuine.mjs <pull request> --queue` and no other way.

## What to read first

| Before you | Read |
|---|---|
| start a block | its ticket, and its entry in the [build plan](docs/plan.md) |
| add a dependency, or change the manifest of a crate | [Dependencies](CONTRIBUTING.md#dependencies) |
| need a path that is not the block's | [New ground](CONTRIBUTING.md#new-ground), [Shared paths](CONTRIBUTING.md#shared-paths) and [A contract change](CONTRIBUTING.md#a-contract-change) |
| change the plan, a block or the map | [The plan and the docs](CONTRIBUTING.md#the-plan-and-the-docs) |
| write a test | [Testing](docs/testing.md) |
| change a workflow, or a script under `tools/ci` | [The workflows](docs/testing.md#the-workflows) |
| build or change a part of Hive | its page under [Concepts](docs/concepts/README.md), and [the code layout](docs/architecture.md#8-code-layout) |
| merge a change | [Review and merge](CONTRIBUTING.md#review-and-merge) |
