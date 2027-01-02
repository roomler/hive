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
    cargo build --workspace --exclude hive-testkit
    cargo test --workspace --no-fail-fast
    cargo clippy --workspace --all-targets -- -D warnings

# The build plan: its pages, the tests of its scripts, and the ownership map against the plan and the tree.
plan: docs-check
    node --test plan/*.test.mjs
    node plan/owners.mjs lint

# The web UI: a clean install from the lock file, the types of the API, the type check, the tests,
# the build, its budget and the tests of the build. The install runs no script: none of
# ui/package.json, which is shared among blocks, and none of a package. The two tools are called by
# their files in that install. npm is not asked to find them: it looks for a program of that name in
# ui/package.json first, and runs what a block wrote there. The packages come from that install
# alone: the ownership check refuses every path under the name node_modules.
#
# The generator writes ui/src/api/generated.ts from crates/hive-api/openapi.json, a file that git
# ignores, so it runs before the type check: the page is checked against the document as the change
# holds it. The second type check, of tsconfig.node.json, is of what runs under Node: the generator,
# the configuration of Vite and the tests. Node runs the generator and the tests from the checkout
# by their files, and expands the pattern of the tests itself. The check of the build holds it to its
# budget, its policy and its own origin. A test of the build, *.built.ts, reads what the build wrote
# in ui/dist, so those tests run after it. A run that finds none passes.
[doc("The web UI: a clean install from the lock file that runs no script, the types of the API from its document, the type check of the page and of what runs under Node, the tests, the build, its budget and the tests of the build.")]
[working-directory("ui")]
ui:
    npm ci --ignore-scripts --no-audit --no-fund
    node src/api/generate/main.ts
    node node_modules/vue-tsc/bin/vue-tsc.js --noEmit
    node node_modules/vue-tsc/bin/vue-tsc.js --noEmit -p tsconfig.node.json
    node --import ./tests/kit/setup.ts --test "tests/**/*.test.ts"
    node node_modules/vite/bin/vite.js build
    node tests/shell/budget.ts
    node --import ./tests/kit/setup.ts --test "tests/**/*.built.ts"

# The engine of a browser for the flows of the web UI, chromium, firefox or webkit, installed by the
# program of playwright-core in the install, into the folder that PLAYWRIGHT_BROWSERS_PATH names,
# outside the checkout. Without that folder the recipe stops before the install: the program would
# choose a folder in the profile of the person. Of Chromium it installs the shell without a window,
# which is all that the flows start. The version of each engine is the one that the version of
# playwright-core in the lock file names. It needs the network.
[doc("The engine of a browser for the flows of the web UI, chromium, firefox or webkit, into the folder that PLAYWRIGHT_BROWSERS_PATH names. Needs the network.")]
[working-directory("ui")]
ui-browsers engine:
    npm ci --ignore-scripts --no-audit --no-fund
    node node_modules/playwright-core/cli.js install {{ if env("PLAYWRIGHT_BROWSERS_PATH", "") == "" { error("PLAYWRIGHT_BROWSERS_PATH names no folder: name one outside the checkout") } else if engine == "chromium" { "chromium-headless-shell" } else if engine =~ '^(firefox|webkit)$' { engine } else { error("the engine is chromium, firefox or webkit") } }}

# The flows of the web UI in the browser of one engine, which `just ui-browsers <engine>` installed
# into the folder that PLAYWRIGHT_BROWSERS_PATH names: after the checks of `just ui`, cargo builds
# the mock of the API. The recorded answers of the Cockpit, from which its tests render the panels
# without a server, are held to what the mock answers now: `record.ts --check` writes nothing and
# fails where one differs. Node then runs each flow against the mock and the preview of the build. A
# flow starts the engine without a window, in a profile of its own in a temporary folder, and ends
# what it started. The engine reaches the network of the loopback alone. The parameter names the
# engine to the flows as HIVE_ENGINE, and HIVE_PICTURES, a folder outside the checkout, asks for the
# pictures of the sample runs for the person. The flows run in one process, which ends every server
# that it started where it is cut. Node ends with success where the pattern matches no file, so a
# test of the scripts holds that it matches one that git tracks.
[doc("The flows of the web UI in the browser of one engine, chromium, firefox or webkit, against the mock of the API, after the checks of just ui and a check of the recorded answers of the Cockpit against the mock. Needs cargo, and just ui-browsers <engine> before it.")]
[working-directory("ui")]
ui-ends $HIVE_ENGINE: ui
    cargo build --locked --package hive-testkit --bin hive-mock-api
    node tests/kit/record.ts --check
    node --import ./tests/kit/setup.ts --test --test-isolation=none "tests/**/*.ends.ts"

# The flow of `hive open` in the browser of one engine: the page file that the real command wrote is
# opened in the engine, against a real daemon. After the checks of `just ui`, cargo builds the
# program `hive` with the page in it, so it is a recipe of its own: `just ui-ends` builds the mock
# alone, and a build of `hive` takes minutes. The night runs it in each engine
# (tools/nightly/browsers.mjs). The flow starts no browser of the person: it puts a stand-in in the
# place of the program with which the system opens a file.
[doc("The flow of hive open in the browser of one engine, chromium, firefox or webkit, against a real daemon, after the checks of just ui. Needs cargo, and just ui-browsers <engine> before it.")]
[working-directory("ui")]
ui-open $HIVE_ENGINE: ui
    cargo build --locked --package hive --bin hive
    node --import ./tests/kit/setup.ts --test --test-isolation=none "tests/**/*.daemon.ts"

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

# The release, block B22's. Each recipe is one step of the workflow of a release, which runs on a tag
# v<version>, and runs the same on a person's machine. The scripts under tools/release say what each
# does. A person who stamps a checkout takes the stamp back with git.

# Without a tag, the tag of the run of the workflow, or else the version of a build that is no release.
[doc("The version of a tag, whether it is a candidate and the tag before: `just release-version v0.1.0-rc.1`.")]
release-version *tag:
    node tools/release/version.mjs {{ tag }}

# The notes of a release into a file, from the changes since the tag before: `just release-notes dist/notes.md v0.1.0`.
release-notes file *tag:
    node tools/release/notes.mjs {{ file }} {{ tag }}

# Write a version into the root manifest and the lock file, for the build of a release. It changes the checkout.
release-stamp version:
    node tools/release/version.mjs --stamp {{ version }}

# The web UI, and the binary of a release for one target: `just release-build x86_64-unknown-linux-gnu`.
release-build target: ui
    node tools/release/build.mjs {{ target }}

# Hold the binary of a target to what a release is: no feature of the tests, and the floor of its system.
release-inspect target:
    node tools/release/inspect.mjs {{ target }}

# Pack the binary of a target and its README into dist/: `just release-archive x86_64-pc-windows-msvc 0.1.0`.
release-archive target version:
    node tools/release/archive.mjs {{ target }} {{ version }}

# Write SHA256SUMS of the archives in a folder.
release-sums folder="dist":
    node tools/release/sums.mjs {{ folder }}

# Check the archive of a release, a full path, on a fresh runner of the forge: setup from it, the doctor, the web UI,
# a scenario through the hooks that setup wrote, undo, and the user as before. It changes the user's own path, start at logon and folder: never run it on a person's machine.
release-check $HIVE_RELEASE_CHECK:
    cargo build --locked -p hive-testkit --bin hive-fake-harness
    cargo test --locked -p hive --test release -- --test-threads=1

# Write the sample of the upgrade check, the twelve hours of ep-7, into a folder as a home, through the store of this
# checkout. The job sample of the release runs it from the checkout of the tag before.
release-sample $HIVE_SAMPLE_OUT:
    cargo test --locked -p hive --test release -- sample:: --test-threads=1

# Check the upgrade from the release before, each a full path: the archive of this release, the archive of the release
# before and the sample that its store wrote. Each install lies under a prefix and a home of the check.
release-upgrade $HIVE_RELEASE_CHECK $HIVE_UPGRADE_BEFORE $HIVE_UPGRADE_SAMPLE:
    cargo build --locked -p hive-testkit --bin hive-fake-harness
    cargo test --locked -p hive --test release -- upgrade:: --test-threads=1

# The check of the nodes, block B25's. It reaches the real nodes of the test landscape through the carrier's
# command line, and each node fetches the release over its own network, so no test and no check of CI runs it.

# The selftest on the nodes of the test landscape of the home, side by side, for the cells of a block or of a phase,
# phase 1 where neither is given: `just nodes-check B25`, `just nodes-check --phase 1`. The program hive-nodes-check of
# the test kit says its words. It writes the results under the home, and prints the table and the cells not green. Its
# exit code: 0 where every node asked passed, one ran and every cell asked of the selftest is green, 1 where one of
# these does not hold, 2 where the words do not read, and 3 where the publishing step refused the table. A block that names no cell passes at once.
[doc("The selftest across the test landscape of the home, for a block or a phase: `just nodes-check B25`, `just nodes-check --phase 1`. Reaches real nodes: needs cargo, the carrier's command line and the network.")]
nodes-check *words:
    cargo run --locked --package hive-testkit --bin hive-nodes-check -- {{ words }}
