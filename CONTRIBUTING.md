# Contributing

Hive is built in blocks. A block is one ticket and one run, and it owns paths in the repository that no block built beside it changes. That is what lets many blocks be built side by side. The [build plan](docs/plan.md) lists the blocks with their order and their estimates. This page says how a change is made so that it fits the plan.

[AGENTS.md](AGENTS.md), which a coding agent is told at the start of every session, is the short form of this page. Where the two differ, this page decides, and a change to a rule here that AGENTS.md states changes AGENTS.md in the same pull request.

- [What you need](#what-you-need)
- [The commands](#the-commands)
- [Where things are](#where-things-are)
- [One change, one block](#one-change-one-block)
- [A contract change](#a-contract-change)
- [Dependencies](#dependencies)
- [The plan and the docs](#the-plan-and-the-docs)
- [Tests](#tests)
- [What stays out of the repository](#what-stays-out-of-the-repository)
- [Review and merge](#review-and-merge)

## What you need

| Tool | For | Version |
|---|---|---|
| Rust, through `rustup` | the Cargo workspace | the release pinned in [`rust-toolchain.toml`](rust-toolchain.toml). `rustup` installs it on the first `cargo` command |
| Node, with npm | the scripts under `plan/` and the web UI under `ui/` | 24 or later |
| git | the ownership check, which has git merge a change without touching the checkout | 2.38 or later |
| [`just`](https://just.systems) | the commands below | a recent release |
| `gh`, signed in | `just ready`, which reads the tracker. Who merges a change needs it for `node tools/ci/genuine.mjs`, and the person for `node tools/ci/settings.mjs` | a recent release |

`just ci` needs no more than these. CI runs further checks, each with a tool of its own: `cargo-nextest`, `cargo-llvm-cov`, `cargo-deny`, `typos`, `actionlint`, `shellcheck` and `zizmor`. [`ci.yml`](.github/workflows/ci.yml) names the version of each, and of `just`, for whoever wants to run those checks on their own machine. `cargo-llvm-cov` also needs the component `llvm-tools-preview` of rustup.

## The commands

`just` alone lists them. Most steps of a workflow call a recipe of the same `justfile`, so you can run on your machine what those steps run. The scripts under `tools/ci` that choose what a change needs, judge the coverage and hold the ownership are called by the workflows themselves.

| Command | Does |
|---|---|
| `just ci` | what is checked before a merge and needs no further tool, on this machine: the Rust workspace, the plan and the docs, the scripts under `tools/` and the web UI |
| `just test hive-store` | the tests of one crate. Without a name, the tests of every crate |
| `just docs-check` | fails when a generated table under `docs/` is out of date with the plan, when a relative link leads nowhere, and when a Mermaid diagram does not parse |
| `just owners B08` | holds the change in the working tree against the ownership map. Without a block, the name of the branch gives it |
| `just ready B08` | says whether a block may start: every block it starts after is closed, and no open pull request of another block touches its paths |
| `just rust`, `just plan`, `just tools`, `just ui` | the four parts of `just ci`, one at a time |
| `just lint`, `just cover`, `just doctest` | what CI runs in place of `just rust`: formatting and clippy with the lock file held, the tests under `cargo-nextest` with coverage, and the examples in the documentation |
| `just spell`, `just deny`, `just advisories`, `just workflows` | what CI runs beside them: spelling, the licences, the bans and the sources of the crates, their advisories, and the lint of the workflows. `just` alone says which tool each needs |

A recipe line is one program with its arguments, so the same line runs under `sh` and under `cmd.exe`. A step that needs more than one line of that kind is a script in the folder of the block that owns it.

## Where things are

| Path | Holds |
|---|---|
| `crates/` | the Cargo workspace: one crate for each part of Hive, as [the code layout](docs/architecture.md#8-code-layout) lists them |
| `ui/` | the web UI, a Vue app |
| `plan/` | the build plan as data and scripts, and the ownership map |
| `docs/`, [`GLOSSARY.md`](GLOSSARY.md) | the design, and the words it uses |

Every crate and every module that a block will fill is already there, empty. Each module is a folder with a `mod.rs`. A module that grows out of a single file may keep that file, with the folder of its name beside it, where the map gives both to the same block. The folder belongs to one block, or to blocks that hold it in turn, one after the other. A block writes its code into its own folders.

Where several blocks fill one folder, the file that names their modules is shared among the blocks of that crate: the root of the crate, `src/lib.rs`, or the `mod.rs` of the folder. A block adds the lines of its own module there. Two blocks of one crate therefore meet in no file but those and the manifest of the crate.

A command of the binary is a folder under `crates/hive/src/cli/`, named after the command, and it belongs to the block whose task builds it. Five commands are written by one block and completed by another, and their folders are held in turn: `run`, `plan`, `nodes`, `search` and `secrets`. The block that builds what the command does writes it, and a cockpit block completes it. The command line itself, with the client, the output and the commands that read what phase 1 knows, is B15's. B07 holds that folder before B15, for `tree`, the first command, which it writes for the skeleton.

Two commands of B15, `accounts` and `inbox`, show more from phase 2 on, and the tasks of B31 and B33 name them. Those two blocks build their part behind the API and change no line of the two commands, because the plan does not put them after B15. B38 starts after B15 and changes the commands, and it asks for their folders with a contract change when it starts. The open points of the three blocks say so.

## One change, one block

A change names its block and its ticket. The text of the pull request holds one line `Block: B08` and one line `Ticket: #8`, each on a line of its own and each once, and the branch is named after the block: `b08-event-store`.

A change may touch the paths of its block and the paths that are shared with it. It may touch nothing else. `just owners` checks that. It fails on a path of another block, on a shared path of a crate in which the block has no path, and on a path that belongs to nobody.

What a change touches is what merging it does to the branch that it is to be merged into. Git merges the change into that branch as the branch stands now, without touching your checkout, and the check reads what is then different on the branch. A change that left the branch a while ago is therefore held against the branch of today. A change that takes back what another block has merged is seen to touch those paths. A change that does not merge as it stands is not judged: the check names the paths in conflict, and you bring the change up to date with the branch first. On your machine the branch is `origin/main` as your checkout last fetched it, so fetch before you check.

Who owns a path is decided by the map of that branch. The map as the change has it does not decide, so a change cannot give itself the path of another block. The map as the merge leaves it counts in two cases. A block may add new ground to its own list, as [New ground](#new-ground) says. And B01 holds the map, so a change that names B01 is held against the map as that change wrote it. [The plan and the docs](#the-plan-and-the-docs) says what guards such a change.

Who owns what is written in one file, [`plan/owners.toml`](plan/owners.toml). The ticket of a block shows the block's part of it, and `node plan/owners.mjs who <path>` names the owner of any path.

`just owners` and the lint of the map, which `just ci` runs, both count a new file that git does not ignore, whether it is committed or not. A stray file in the working tree therefore fails them. Remove it, or name it in an ignore file of your own, such as `.git/info/exclude`. A file that git ignores counts as well once it is staged, because a commit would then hold it.

| Kind of path | Who may change it |
|---|---|
| a path of one block | that block |
| a path held in turn | each of its blocks, one after the other and never side by side. The plan puts one of them first. The later block starts after the earlier one is merged, or it joins the earlier one and leaves the path alone until that one is merged. `just ready` holds a block back while a pull request of another block is open on its paths, unless it is the pull request of a block that this one joins, on a path the two hold in turn |
| a path shared among all: the docs, the lock files, `.gitignore`, the snapshots of the logs of the test kit, the list of the sketches of the docs | any block, under the rule that the map gives for it |
| a path shared within a crate: its manifest, and the files that name its modules | the blocks that own a path in that crate, under the rule that the map gives for it, and B01 for what holds for every crate. The manifest of the web UI is shared in the same way among the blocks that own a path under `ui/` |
| a path that nobody owns | the block that adds it to its own list in the map, in the same change, where the map allows new ground |
| the plan under `plan/`, with the map and the scripts of these checks | B01, on a decision of the person. One script there is to come from another block: `plan/next.mjs` of B51, which the checks do not load. See [The plan and the docs](#the-plan-and-the-docs) |

Letters are compared without their case. A path that differs from another only in the case of its letters is the same file on Windows and on macOS, so the map treats it as the same path, and it refuses a tree that holds both.

A path is written in plain ASCII, with names that Windows, macOS and Linux hold alike. A letter outside ASCII may be a letter of its own on one system and fold onto another letter on the next. Windows cannot hold a name such as `aux.rs` or one that ends with a dot, and it may take a name such as `PROJEC~1` for the short name of another folder. The map could not say whose such a path is on every system. A change that adds or changes such a path is therefore refused, whatever pattern reaches it, and the lint refuses a tree that holds one. Removing one is the exception: the block that owns the path by the map may remove it.

Nothing under the name `node_modules` is a part of the repository, wherever it stands. An install fills that folder, and Node, TypeScript and the bundler take a package from the nearest one, from every file beside it and below it. A folder of that name in the repository would set the packages for the code of every block around it, and neither `ui/package.json` nor its lock file would show it. A change that adds or changes a path under that name is refused, in a folder of its own block as well, and the lint refuses a tree that holds one. The block that owns such a path may remove it.

The map says of a path whether it is a file or a folder. `x/**` names a folder and `x` a file. Every folder above a path of the map is a folder, and so is a folder that the map opens for new ground. A change does not make one of the other. A file where the map has a folder belongs to nobody, and so does a path under a file of the map. That holds for every block, the one of that folder or file included. Either would shut a block out of its own paths: git cannot merge a file and a folder of one name, and the block that came second could not take the first away. A `*` stands for a name that the map does not know, so a pattern says this only of a path whose last name it spells out. Who wants a file where a folder was asks for a change to the map. Removing is the exception here as well: where a tree came to hold such a path, the block that the patterns give it to removes it.

A file and a folder of one name, side by side, are one module in Rust and one address for an import in the web UI: `./actions` is `actions.ts` or the folder `actions`, and the bundler takes the file first. So a file goes with the folder beside it that bears its name up to one of its dots, where a pattern of the map names that folder. In the cockpit tab of B17, `actions.ts`, `actions.d.ts` and `actions.test.ts` beside the folder `actions/` of B38 are B38's, and B17 does not write them. A pattern that names the file itself decides before that. The root of a crate, `src/lib.rs` or `src/main.rs`, and a `mod.rs` are no module named `lib`, `main` or `mod`, so they go with no folder. A file that stands beside two such folders of different owners, as `x.d.ts` beside `x/` and `x.d/`, belongs to nobody. The rule moves a file from the block around the two to the block of the folder. It holds for every path of the map and for every ending: `actions.css` beside `actions/` goes with the folder as `actions.ts` does, also where no code reads the two as one. One rule that holds everywhere is easier to keep than a list of the places where it matters. A file that no pattern reaches stays nobody's, until a block adds it as new ground.

### New ground

A block that needs a new module or a new test file adds the path to its own list in `plan/owners.toml`, as a part of its own change. That takes nothing from another block, so it needs no ticket. The check allows it where all of this holds:

- The path is one file or one folder, written without a `*`, in names that Windows, macOS and Linux hold alike. None of them is `node_modules`.
- Its names are plain: letters, digits, `-` and `_`, with a letter or a digit first. A file has one ending more, and that is one of the endings of source code that the map lists in its `endings` line: `.rs`, `.ts`, `.vue` and `.css`. So new ground is a module of the code or a folder of the block's own, and nothing that a tool reads by its name. `package.json`, `tsconfig.json`, `.npmrc`, `vitest.config.ts` and a folder such as `__mocks__` are no new ground. In a folder that several blocks fill, such a file would decide for the code of all of them, so it is asked for. In a folder of its own a block writes what it needs.
- It lies under a folder that the map opens for new ground, with its `open` line: `src`, `tests` and `fixtures` of a crate, and `src` and `tests` of the web UI.
- The block owns a path in that crate already, or under `ui/`.
- No pattern of the map reaches the path, and the path reaches around no pattern of the map.
- It is no file where the map has a folder, and it lies under no file of the map.
- It is not a file beside a folder that bears the name of the file up to one of its dots and holds a path of another block: `x.rs`, `x.d.ts` and `x.test.ts` all stand beside the folder `x` in this way. Nor is it the folder beside such a file of another block. The two are one module in Rust, and one address for an import in the web UI. The root of a crate and a `mod.rs` are the exception, as above: a folder `lib` beside `src/lib.rs` is a module of its own.
- The change leaves every other line of the map as it is. It writes inside the list of its own block. No comment changes, because the comments say what the rules are, and no line moves.

The check holds what the merge of the change adds to the map against the map of the branch as it stands now. Where the branch has given a path to another block in the meantime, the change is refused.

The lists of two blocks never stand on neighbouring lines of the map, so two blocks that add new ground side by side merge without a conflict.

Everything else that nobody owns is asked for with a contract change: a folder at the top of the repository, a new crate, a file beside the source of a crate such as a build script, the settings file of a tool. So is the first folder of a block in a crate where it owns nothing yet, such as the folder of a command that the plan did not foresee.

A new module is new ground of this kind. The block adds the folder with its `mod.rs` to its list, and names the module in the file above it. The map is refused when that file belongs to another block, so the file above is one of the block's own or a shared one.

### Shared paths

The shared paths and the rule for each are at the top of `plan/owners.toml`. The check knows which blocks may touch a shared path. What a block does there is held to the rule by the author and the reviewer, and for the manifest of a crate by a script as well.

- **The manifest of a crate.** A block adds or removes the dependency lines and the features of its own code and changes no other line. Lines stay in the order of the alphabet, so that two blocks seldom write to the same place. When they do, both lines are kept. `node plan/owners.mjs lint` reads every line of these files: see [Dependencies](#dependencies).
- **The manifest of the web UI.** A block adds or removes the dependencies of its own code and changes no other line. No check runs a script or a program that this file names. `just ui` installs with `--ignore-scripts` and calls the type check and the build by their files in that install. It does not call them through `npm exec` or `npx`, which look for a program of that name in the `bin` of the manifest first. So a block cannot change what is checked by adding a script or a `bin` entry. The type check and the build are packages of that install, and no script reads which packages the manifest and its lock file name. The reviewer reads every line of a change to either file. The packages come from that install and from nowhere else, because nothing under the name `node_modules` is a part of the repository. The tests of the web UI reach `just ci` through a contract change, which B17 asks for.
- **The lock files.** `Cargo.lock` and `ui/package-lock.json` are written by cargo and npm. When two changes meet in one of them, take the file of the main branch and let the tool write it again.
- **A file that names the modules of a folder which several blocks fill.** A block adds the lines that name and plug in its own module, and no other line. Where one block owns the folder around the file, as the command line owns `crates/hive/src/cli/`, that block writes the rest of the file.
- **The snapshots of the logs of the test kit.** The tests of three blocks hold a snapshot of every log of the kit: the command line `<log>.txt` and `<log>.json` directly under `crates/hive/fixtures/cli/`, the terminal cockpit `<log>.<width>.txt` directly under `crates/hive/fixtures/tui/`, and the detectors `findings.txt` in the folder of each log under `crates/hive-analyse/fixtures/detect/`. `HIVE_SNAPSHOT=write` writes them, through `cargo test -p hive --test cli`, `cargo test -p hive --test tui` and `cargo test -p hive-analyse --test detect`, and nobody edits them by hand. A change that adds a log to the kit or changes what a log holds writes them again, and so does the block of a test where what it prints changes: B15 for the command line, B16 for the cockpit and B20 for the detectors. The rest of those folders stays the block's own: the completions of the command line, and the cases of the detectors with their golden logs. A `*` of the map stands for any name, so the findings of a case of B20 are shared as well, and are written in the same way.
- **The list of the sketches of the docs.** The test of B11 holds every sketch of a definition on the concept pages and in the examples, with what came of it, in `crates/hive-registry/tests/sketches.txt`. `HIVE_SNAPSHOT=write` writes it, through `cargo test -p hive-registry --test sketches`, and nobody edits it by hand. A change that adds, changes or removes a sketch on a page writes it again, and so does B11 where what its test lists changes. The test stays B11's own.
- **The docs.** A block corrects the pages of what it built: an open question it settled, a sketch whose syntax it fixed.

The web UI has no shared file of this kind. How the tab of another block reaches the shell is an open point of B17, which builds the shell. Its recommendation is that the shell finds the tabs by their folders, and a tab its parts in the same way, so that a block which adds a tab writes into its own folder only.

## A contract change

What several blocks build on changes through a ticket of its own, made with the form "Contract change". The person approves it, and the label `approved` on the ticket records that. The person puts the label on, or an agent puts it on for the person: on the person's words for that ticket, given in the agent's session, or on a standing rule that the person gave for tickets of its kind. An agent that puts the label on writes a comment on the ticket that quotes those words or names that rule, and gives the day on which the person said so. The change is then made in a pull request of its own, in the name of the block that owns the path, and the blocks that asked for it go on from there. The pull request names that block and the ticket of the contract change. The ticket of the block itself may be closed by then.

A contract-change ticket counts only where a person who may write to the repository wrote it. Where the ticket fits in every other way, the ownership check asks the forge for the permission that its author has at that time, each time it runs. It refuses a ticket of anyone else and a ticket of a bot, with the label or without it. The reason is that the person approves a ticket as it shows, while the check reads its text, which can differ from what shows and can be changed after the label. A proposal from someone who may not write gets in when someone who may write files it again as a ticket of their own. The ticket names its block once, under the heading that the form writes.

This is the way for

- a contract after the freeze: a path under `contract/`, the core types, the description of the API
- a line under `[workspace.dependencies]`, or a new crate in the Cargo workspace
- a command of the `justfile`, for a block that does not hold that file in turn. The map names the blocks that do, each for its own recipes: B02 for the checks that CI runs, B22 for the recipes of a release, B25 for the check of the nodes, B23 for the lanes of the night and B51 for the landing of a block
- a change to the ownership map that is more than new ground for one block: a path that moves, a path that becomes shared, a rule, a folder that is opened for new ground.

A contract after the freeze grows and never changes what it said. The gate runs [the guard of the contract freeze](docs/testing.md#the-workflows), `tools/ci/frozen.mjs`, on every change, after the ownership check and from the checkout of the main branch. It refuses a change that takes back or changes what the main branch holds of the ledger of kinds, the golden files of the events, the envelope of the event schema, the document of the API and the versions of the formats of the test kit. Words that only describe may change. So a frozen contract grows only by a contract change that adds, such as a new kind, a new version of a kind, or a new route of the API with the revision of its document raised. The testing page says what each contract may gain, and `node tools/ci/frozen.mjs --base origin/main --head HEAD` gives the answer of the guard before a pull request.

The workspace manifest, the plan and the map belong to B01, and B01 wrote the `justfile`, so such a change is made in the name of B01. B01 made the skeleton, and a change in its name may still add the files of an empty crate or an empty module under the path of another block: `Cargo.toml`, `lib.rs`, `main.rs` and `mod.rs`. The check reads such a file. A Rust file of that kind holds comments and the lines that name its modules, and a manifest holds no dependency. A path that is shared within a crate is shared with B01 as well, so the same change names the new module in the file above it. That is how a new crate arrives together with its line in the workspace manifest, and how a block gets a folder that the plan did not foresee.

That reading holds an honest change to its word. It is no wall, because B01 holds the map as well, and a change in its name could write any path into its own list. The guard for a change that names B01 is the person: see [The plan and the docs](#the-plan-and-the-docs).

A fix to code that is already merged is made in the name of the block that owns the path. The budget for the fixes that daily use turns up is part of the acceptance of each phase.

## Dependencies

The version of a crate from outside is set once, under `[workspace.dependencies]` in the root [`Cargo.toml`](Cargo.toml). A line there is a contract change. The block that asked for it then writes `name.workspace = true` into the manifest of its crate, in the change that brings the code which uses it. Between the two, cargo warns that the line is unused. That is expected.

One crate of Hive names another by its path: `hive-core = { path = "../hive-core" }`. Such a line arrives with the code that uses it as well, because cargo warns about a dependency that nothing uses.

A dependency is written on one line, in one of these two forms. In the braces `features`, `default-features` and `optional` may follow: `serde = { workspace = true, features = ["derive"] }`. A crate of Hive is never named through the workspace.

`node plan/owners.mjs lint`, which `just ci` runs, reads every line of the manifest of every crate. It is no TOML parser, and it refuses what it cannot read. The manifest of a crate holds these tables and no other.

| Table | Holds |
|---|---|
| `[package]` | the name, which is the name of the folder, a description, and what comes from the workspace as `key.workspace = true`: `version`, `edition`, `rust-version`, `license`, `repository` and `publish`. Every crate has every one of these lines |
| `[lints]` | `workspace = true`, in every crate |
| `[dependencies]`, `[dev-dependencies]` and `[build-dependencies]`, also under `[target. ...]` | dependency lines in the two forms. A version, a git address and a path that leaves `crates/` are refused |
| `[features]` | the features of the crate, each on one line |
| `[package.metadata. ...]` | what a tool reads |
| `[[bin]]`, in the test kit only | a name, and a path inside the crate |

Every line is `name = value` on one line, with the name written without quotes. A string that runs over several lines is refused. So are the tables `[lib]`, `[[test]]`, `[[bench]]` and `[[example]]` and a `build` line. Cargo finds the library, the tests and the examples of a crate by their folders, and a line in one of those tables could bring in the code of another crate or switch off a test of another block. A block that needs one of them asks with a contract change, which changes the lint.

`hive-testkit` is for tests, and it is never linked into the release binary. No crate is built from it: a crate names it under `[dev-dependencies]` only, whether the binary is built from that crate today or not. The same lint fails a manifest that names it under `[dependencies]` or `[build-dependencies]`.

Hive is one program. It is built from `crates/hive/src/main.rs`, and only the test kit holds programs for tests beside it. The lint refuses a `src/main.rs`, a file under `src/bin/` and a `[[bin]]` table anywhere else. It also refuses a manifest outside `crates/`, which it does not read: a crate in another place, such as a fuzzing package, is asked for with a contract change.

The lint reads the manifests of the crates and the names of the files, and it has limits.

- It does not read source code. A `#[path]` attribute or an `include!` that names a file of another crate brings code in without a dependency line, and so does a link in the file system. In the web UI a `declare global` or a `declare module` in the file of one block changes the types for the code of all. The lint finds none of these. A test of the scripts of CI finds a `#[path]` attribute and an include that name a file outside `crates/`, a key of a crate's manifest that names a file outside its crate, and a crate that it depends on outside `crates/`, because the scope of a change rests on that. An include or a `#[path]` attribute that names a file of another crate under `crates/`, and the rest, are found by the reviewer.
- It does not read the workspace manifest. That file is B01's, and it changes through a contract change.
- It does not read the manifest of the web UI, nor the two lock files. Which packages an install brings in is read by the reviewer. `just deny` reads `Cargo.lock` and holds the licences, the bans and the sources of the crates against `.config/deny.toml`. A crate under a licence that is not listed there is asked for with a contract-change ticket.
- It does not read a settings file. A block decides how the tools read its own folders, and the folders of other blocks that lie inside them: a `tsconfig.json` or a `package.json` in the folder of a tab holds for the cards of other blocks in that tab. Such a file in a folder that holds the paths of another block is read by the reviewer.
- It does not count an example or a build script as a program. Both lie beside the source of a crate, where no block adds new ground, so they arrive in a crate that one block owns as a whole, or through a contract change.

The lints are set once, in the root manifest, and every crate takes them over with `[lints] workspace = true`. The lint of the manifests fails a crate without that table, and a crate without one of the lines of `[package]` that every crate has. `just ci` runs clippy with every warning as an error.

## The plan and the docs

A block is changed in its source file under `plan/blocks/`, never in its ticket. The tracker shows the plan and does not hold it. [Keeping the plan](docs/plan.md#9-keeping-the-plan) lists the scripts.

The plan belongs to B01: its blocks, its constants, its scripts and the ownership map. It changes on a decision of the person, in a pull request of its own that names B01, and never as a part of the work of another block. The checks run the scripts of the plan, which is why no other block may change them. A block writes two things there. It adds new ground to its own list in the map, and changes no other line of that file. And B51 writes `plan/next.mjs`, a script that the checks do not load.

B01 holds the map, so the ownership check holds a change that names B01 against the map as that change wrote it, and passes what that map allows. The check is therefore no guard for such a change. The person is. Once the skeleton is merged, a pull request that names B01 is a contract change or a change to the plan. It names the ticket in which the person approved it. Its merge is the person's decision for that change. The person merges it, or an agent merges it for the person, on the person's words for that pull request or its ticket, given in the agent's session. An agent that merges it writes a comment on the pull request that quotes those words, and gives the day on which the person said so. No standing rule decides the merge of a change that names B01. CI checks the ticket as well: a pull request names its block, and the open ticket of that block or an open contract-change ticket that someone who may write wrote in the name of that block and that carries the label `approved`.

| After a change to | Run |
|---|---|
| a block, or a planning constant | `node plan/render.mjs`, which writes the generated tables of the docs again |
| the ownership map, or the manifest of a crate | `node plan/owners.mjs lint`, which checks the map against the plan and the tree, and every line of the manifests of the crates |

The tickets are written to the tracker by `node plan/tickets.mjs`, from the main branch, after a change to the plan is merged. The person runs it. The script asks the tracker what is there and writes what differs. It leaves the repository as it is, unless it creates a ticket. `node plan/tickets.mjs --check` says what differs and changes nothing.

The docs are written in plain declarative prose, in British spelling, which no check holds them to. They use the words of the [glossary](GLOSSARY.md), each with its one meaning: a ticket and not an issue, a node and not a host. They hold no en or em dash, and the scripts of the plan refuse one in a block.

## Tests

Every block brings the tests that its ticket names. The [testing page](docs/testing.md) describes the layers, the test kit, the three operating systems and the real nodes.

- No test calls a model or needs a network. The two exceptions are named on [the testing page](docs/testing.md#no-model-in-a-test).
- No code reads the real clock or waits for real time, in a test or outside one, but where [`clippy.toml`](clippy.toml) and [the testing page](docs/testing.md#the-test-kit) allow it by name. Time comes through the clock of `hive-core`, which a test moves by hand.
- A change that differs between Windows, macOS and Linux is tested on all three.
- The scripts under `plan/` and under `tools/` have tests of their own, run by `just plan` and `just tools`.

## What stays out of the repository

The repository is public.

- **No secret.** No token, key or password, in code, in a fixture, in a test or in a log.
- **No real name.** No fixture, example or log holds the name of a real machine, organisation or person, a real path or a real value. Neither does what is written about a change: the message of a commit, a ticket, the text of a pull request, a comment. A product that the docs name, and the author and co-author lines that git and the forge write, are no such name. A measured number that names nothing, such as a duration, a count or a cost at list prices, is no such value: [the page of a measured day](docs/examples/content-production.md) holds the numbers of a real one. A recording of a real session enters the repository only through the scrubber of the test kit. Sample data uses invented names.
- **No login of a harness.** Hive does not copy, pool or relay subscription logins, and no code opens the credential file, the keychain entry or the token file of a harness. A login stays where its vendor put it.

## Review and merge

A change is reviewed in a fresh session, from the diff and the ticket and never from the conversation that wrote it. The merge is the person's decision, until a standing rule decides it for a kind of change. No agent merges a change without one of the two. No standing rule decides the merge of a change that names B01, as [The plan and the docs](#the-plan-and-the-docs) says.

A change lands as one merge: as a merge commit, or as one commit that holds the same result. The ownership check answers for that. It does not answer for a change that the forge rebases onto the branch. A rebase leaves out the merge commits of a change, and what such a commit took back lands again. CI runs the ownership check on every pull request, in a workflow and with scripts that are taken from the main branch. The check answers only for a pull request whose branch is in this repository. A change from a fork is taken over by someone who may write to the repository: they push its commits to a branch here and open the pull request from that branch.

The merge queue runs the check once more on the commit that it is about to land, against the commit that it lands on, which catches what changed ahead of it in the queue. The queue knows a check by its name alone, and in the queue the workflow file is that of the change. So who merges a change reads the answer from the run that no change can produce, the run of `owners.yml` on `pull_request_target`: `node tools/ci/genuine.mjs <pull request>`. It says which block and which ticket that run judged, and for which branch that the pull request is to be merged into. Once every required check of the pull request has passed, the same script with `--queue` reads the run again and puts the pull request into the queue at the head that was judged: `node tools/ci/genuine.mjs <pull request> --queue`. Who merges queues that way and no other, so that a push after the answer does not reach the queue. `gh pr merge` is refused on the main branch: with a merge queue it sets a pull request to merge by itself later, and this repository does not allow that. A check that fails in the queue takes the pull request out of the queue, also where the reason lies outside the change, as with a runner that cannot reach the forge. The pull request stays open then, and who merges queues it again in the same way. [The testing page](docs/testing.md#the-workflows) says more.

The queue lands a pull request as one commit and asks nobody for its message. It takes the message from the commits of the pull request. A pull request therefore holds one commit when it goes into the queue, and the message of that commit is the one that lands. The forge puts the number of the pull request after the subject and sets the co-author lines apart at the end. It adds the author of the commit as a co-author where the commit bears another address than the forge writes for the account.

The settings of the repository that the checks stand on are written down in `tools/ci/settings.mjs`. The person sets them with `--apply`, and without an argument the script says whether they still are as written. On a day on which the merge queue holds every change back, `--suspend` switches the queue off and leaves the main branch kept, and `--resume` switches it on again.

By contributing you agree that your work is published under the [MIT licence](LICENSE) of the project.
