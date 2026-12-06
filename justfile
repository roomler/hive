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

# Everything that is checked before a merge, on this machine.
ci: rust plan ui

# The tests of one crate, or of every crate: `just test hive-store`.
test crate="":
    cargo test {{ if crate == "" { "--workspace" } else { "--package " + crate } }}

# The pages under docs/ are up to date with the build plan.
docs-check:
    node plan/render.mjs --check

# May a block start? `just ready B08`. With `--offline` the tracker is not asked.
ready block *flags:
    node plan/ready.mjs {{ block }} {{ flags }}

# Hold a change against the ownership map: `just owners B08`. Without a block, the branch names it.
owners *args:
    node plan/owners.mjs check {{ args }}

# The Rust workspace: formatting, clippy with warnings as errors, the build and the tests.
rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo build --workspace
    cargo test --workspace

# The build plan: its pages, the tests of its scripts, and the ownership map against the plan and the tree.
plan: docs-check
    node --test plan/*.test.mjs
    node plan/owners.mjs lint

# The web UI: a clean install from the lock file, the type check and the build. The install runs no
# script: none of ui/package.json, which is shared among blocks, and none of a package. The two tools
# are called by their files in that install. npm is not asked to find them: it looks for a program of
# that name in ui/package.json first, and runs what a block wrote there. The packages come from that
# install alone: the ownership check refuses every path under the name node_modules.
[working-directory("ui")]
ui:
    npm ci --ignore-scripts --no-audit --no-fund
    node node_modules/vue-tsc/bin/vue-tsc.js --noEmit
    node node_modules/vite/bin/vite.js build
