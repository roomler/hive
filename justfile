# The commands of this repository, for people and for the script steps of a workflow alike.
# `just` alone lists them.
#
# Every line of a recipe is one program with its arguments and nothing a shell has to interpret, so
# the same line runs under `sh` and under `cmd.exe`. A step that needs more than that is a script in
# the folder of the block that owns it, and its recipe calls the script.
#
# This file is held in turn by the blocks that plan/owners.toml names for it, each for its own recipes.

set shell := ["sh", "-cu"]
set windows-shell := ["cmd.exe", "/d", "/c"]

# List the commands.
default:
    @just --list --unsorted

# It needs cargo, Node and npm and no other tool. CI runs `plan`, `tools` and `ui` as they stand, the
# Rust workspace through `lint`, `cover` and `doctest`, and more: the recipes at the end of this
# file. The nightly workflow runs this recipe itself.
[doc("The checks before a merge that need cargo, Node and npm and no other tool: the Rust workspace, the plan and the docs, the scripts under tools/ and the web UI. CI runs more, with the recipes at the end of this file.")]
ci: rust plan tools ui

# The tests of one crate, or of every crate: `just test hive-store`.
test crate="":
    cargo test {{ if crate == "" { "--workspace" } else { "--package " + crate } }}

[doc("The docs: the pages are up to date with the plan, every relative link resolves, every diagram parses.")]
docs-check: docs-tools
    node plan/render.mjs --check
    node tools/docs-check/check.mjs

# A clean install from the lock file, which runs no script.
[doc("The packages that the docs check loads to parse a diagram.")]
[working-directory("tools/docs-check")]
docs-tools:
    npm ci --ignore-scripts --no-audit --no-fund

# May a block start? `just ready B08`. With `--offline` the tracker is not asked.
ready block *flags:
    node plan/ready.mjs {{ block }} {{ flags }}

# Hold a change against the ownership map: `just owners B08`. Without a block, the branch names it.
owners *args:
    node plan/owners.mjs check {{ args }}

# The Rust workspace: formatting, clippy with warnings as errors, the build and the tests.
# The build compiles every library without the features of its tests. It leaves out the test kit,
# which may turn such features on for the crates that it uses (`testing` of `hive-core`, through
# `suite` of `hive-adapter`), since cargo turns a feature on for every crate of one build.
rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo build --workspace --exclude hive-testkit
    cargo test --workspace

# The build plan: its pages, the tests of its scripts, and the ownership map against the plan and the tree.
plan: docs-check
    node --test plan/*.test.mjs
    node plan/owners.mjs lint

# The web UI: a clean install from the lock file, the types of the API, the type check, the tests and
# the build. The install runs no script: none of ui/package.json, which is shared among blocks, and
# none of a package. The two tools are called by their files in that install. npm is not asked to
# find them: it looks for a program of that name in ui/package.json first, and runs what a block
# wrote there. The packages come from that install alone: the ownership check refuses every path
# under the name node_modules.
#
# The generator writes ui/src/api/generated.ts from crates/hive-api/openapi.json, a file that git
# ignores, so it runs before the type check: the page is checked against the document as the change
# holds it. The second type check, of tsconfig.node.json, is of what runs under Node: the generator,
# the configuration of Vite and the tests. Node runs the generator and the tests from the checkout
# by their files, and expands the pattern of the tests itself. A test of the build, *.built.ts,
# reads what the build wrote in ui/dist, so those tests run after it. A run that finds none passes.
[doc("The web UI: a clean install from the lock file that runs no script, the types of the API from its document, the type check of the page and of what runs under Node, the tests, the build and the tests of the build.")]
[working-directory("ui")]
ui:
    npm ci --ignore-scripts --no-audit --no-fund
    node src/api/generate/main.ts
    node node_modules/vue-tsc/bin/vue-tsc.js --noEmit
    node node_modules/vue-tsc/bin/vue-tsc.js --noEmit -p tsconfig.node.json
    node --import ./tests/kit/setup.ts --test "tests/**/*.test.ts"
    node node_modules/vite/bin/vite.js build
    node --import ./tests/kit/setup.ts --test "tests/**/*.built.ts"

# Node expands the pattern itself, at any depth, and passes over every folder named node_modules.
# The quotes keep `sh` from expanding it, and Node takes them off where `cmd.exe` hands them over.
# A folder with packages of its own installs them in a recipe of its block, as docs-tools does.
[doc("The tests of the scripts under tools/, wherever they lie.")]
tools: docs-tools
    node --test "tools/**/*.test.mjs"

# What follows is what CI runs beyond `just ci`. Each recipe names the tool it needs. The workflow
# .github/workflows/ci.yml names the versions that CI installs.

# The lint of the Rust workspace: formatting, and clippy with warnings as errors.
lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

# The spelling, in every file that git tracks. Needs typos.
spell:
    typos --config .config/typos.toml

# The crates from outside: their licences, where they come from, and that none is banned. Needs cargo-deny.
deny:
    cargo deny --config .config/deny.toml --locked check bans licenses sources

# CI reads them when a change touches the dependencies, and every night.
[doc("The advisories against the crates from outside. Needs cargo-deny, and the network.")]
advisories:
    cargo deny --config .config/deny.toml --locked check advisories

# actionlint hands every shell step to shellcheck, and leaves that out without a word where
# shellcheck is not installed. The first line asks for it, so the lint is the same on every machine.
[doc("The workflows: that they read as workflows, that their shell steps are sound, and what is unsafe in them. Needs actionlint, shellcheck and zizmor.")]
workflows:
    shellcheck --version
    actionlint -config-file .config/actionlint.yaml
    zizmor --offline .github/workflows

# `just cover` runs all, `just cover 1 2 -p hive-core` the first of two shards of one crate. The
# report is target/lcov.info. The script runs the tests and then writes the report, and it writes an
# empty one where the chosen crates hold no code to measure.
[doc("The tests under nextest, with line coverage, as CI runs them. Needs cargo-nextest and cargo-llvm-cov.")]
cover shard="1" of="1" *packages="--workspace":
    node tools/ci/cover.mjs {{ shard }} {{ of }} {{ packages }}

# The examples in the documentation of the crates, which nextest does not run.
doctest *packages="--workspace":
    cargo test --locked --doc {{ packages }}

# Every example in the documentation of the crates that does not compile has its twin, an example
# beside it that compiles: docs/testing.md says the rule. Needs Node.
twins:
    node tools/ci/twins.mjs
