# The coverage ledger

This page is written whole by `node tools/ledger/ledger.mjs write`, from the sources that each section names, and is not edited by hand. The lane `ledger` of the nightly workflow writes it again from the main branch and fails where it differs, and the test of a change in `just tools` fails where a thing has neither a test nor a written reason. Each thing is one row, in the order of its name, and the page holds no totals: the command prints what each section holds in all. [The testing page](../testing.md#the-coverage-ledger) says what the ledger is for.

A thing is tested where a file of the repository holds it as evidence, or where a line `Ledger: <row>: <thing>` in the files of the block that owns it names that file. It is untested where a line `Ledger: <row>: <thing>: untested: <reason>` gives the reason, it waits for a block that has not built it, and it is missing otherwise. A missing thing fails the check.

## Event kinds

Row `kind`. The current version of each kind of the ledger of kinds, by its golden file, which the tests of `hive-core` read back. From [ledger.txt](../../crates/hive-core/golden/ledger.txt).

| Kind | About | Golden | State |
|---|---|---|---|
| `account.limit_observed` | account, version 1 | [crates/hive-core/golden/account.limit_observed/v1.jsonl](../../crates/hive-core/golden/account.limit_observed/v1.jsonl) | tested |
| `account.profile_changed` | account, version 1 | [crates/hive-core/golden/account.profile_changed/v1.jsonl](../../crates/hive-core/golden/account.profile_changed/v1.jsonl) | tested |
| `agent.finished` | agent, version 1 | [crates/hive-core/golden/agent.finished/v1.jsonl](../../crates/hive-core/golden/agent.finished/v1.jsonl) | tested |
| `agent.message_sent` | agent, version 1 | [crates/hive-core/golden/agent.message_sent/v1.jsonl](../../crates/hive-core/golden/agent.message_sent/v1.jsonl) | tested |
| `agent.started` | agent, version 1 | [crates/hive-core/golden/agent.started/v1.jsonl](../../crates/hive-core/golden/agent.started/v1.jsonl) | tested |
| `analysis.finding_recorded` | analysis, version 2 | [crates/hive-core/golden/analysis.finding_recorded/v2.jsonl](../../crates/hive-core/golden/analysis.finding_recorded/v2.jsonl) | tested |
| `analysis.proposal_decided` | analysis, version 1 | [crates/hive-core/golden/analysis.proposal_decided/v1.jsonl](../../crates/hive-core/golden/analysis.proposal_decided/v1.jsonl) | tested |
| `analysis.proposal_made` | analysis, version 1 | [crates/hive-core/golden/analysis.proposal_made/v1.jsonl](../../crates/hive-core/golden/analysis.proposal_made/v1.jsonl) | tested |
| `artifact.produced` | artifact, version 1 | [crates/hive-core/golden/artifact.produced/v1.jsonl](../../crates/hive-core/golden/artifact.produced/v1.jsonl) | tested |
| `import.progressed` | import, version 1 | [crates/hive-core/golden/import.progressed/v1.jsonl](../../crates/hive-core/golden/import.progressed/v1.jsonl) | tested |
| `loop.iteration` | loop, version 1 | [crates/hive-core/golden/loop.iteration/v1.jsonl](../../crates/hive-core/golden/loop.iteration/v1.jsonl) | tested |
| `model_request.completed` | model_request, version 2 | [crates/hive-core/golden/model_request.completed/v2.jsonl](../../crates/hive-core/golden/model_request.completed/v2.jsonl) | tested |
| `model_request.failed` | model_request, version 1 | [crates/hive-core/golden/model_request.failed/v1.jsonl](../../crates/hive-core/golden/model_request.failed/v1.jsonl) | tested |
| `model_request.fell_back` | model_request, version 1 | [crates/hive-core/golden/model_request.fell_back/v1.jsonl](../../crates/hive-core/golden/model_request.fell_back/v1.jsonl) | tested |
| `model_request.refused` | model_request, version 1 | [crates/hive-core/golden/model_request.refused/v1.jsonl](../../crates/hive-core/golden/model_request.refused/v1.jsonl) | tested |
| `model_request.reported` | model_request, version 1 | [crates/hive-core/golden/model_request.reported/v1.jsonl](../../crates/hive-core/golden/model_request.reported/v1.jsonl) | tested |
| `model_request.retried` | model_request, version 1 | [crates/hive-core/golden/model_request.retried/v1.jsonl](../../crates/hive-core/golden/model_request.retried/v1.jsonl) | tested |
| `needs_you.answered` | needs_you, version 1 | [crates/hive-core/golden/needs_you.answered/v1.jsonl](../../crates/hive-core/golden/needs_you.answered/v1.jsonl) | tested |
| `needs_you.deferred` | needs_you, version 1 | [crates/hive-core/golden/needs_you.deferred/v1.jsonl](../../crates/hive-core/golden/needs_you.deferred/v1.jsonl) | tested |
| `needs_you.expired` | needs_you, version 1 | [crates/hive-core/golden/needs_you.expired/v1.jsonl](../../crates/hive-core/golden/needs_you.expired/v1.jsonl) | tested |
| `needs_you.raised` | needs_you, version 1 | [crates/hive-core/golden/needs_you.raised/v1.jsonl](../../crates/hive-core/golden/needs_you.raised/v1.jsonl) | tested |
| `needs_you.withdrawn` | needs_you, version 1 | [crates/hive-core/golden/needs_you.withdrawn/v1.jsonl](../../crates/hive-core/golden/needs_you.withdrawn/v1.jsonl) | tested |
| `permission.decided` | permission, version 1 | [crates/hive-core/golden/permission.decided/v1.jsonl](../../crates/hive-core/golden/permission.decided/v1.jsonl) | tested |
| `permission.mode_set` | permission, version 1 | [crates/hive-core/golden/permission.mode_set/v1.jsonl](../../crates/hive-core/golden/permission.mode_set/v1.jsonl) | tested |
| `permission.reported` | permission, version 1 | [crates/hive-core/golden/permission.reported/v1.jsonl](../../crates/hive-core/golden/permission.reported/v1.jsonl) | tested |
| `permission.requested` | permission, version 1 | [crates/hive-core/golden/permission.requested/v1.jsonl](../../crates/hive-core/golden/permission.requested/v1.jsonl) | tested |
| `placement.decided` | placement, version 1 | [crates/hive-core/golden/placement.decided/v1.jsonl](../../crates/hive-core/golden/placement.decided/v1.jsonl) | tested |
| `plan.approved` | plan, version 1 | [crates/hive-core/golden/plan.approved/v1.jsonl](../../crates/hive-core/golden/plan.approved/v1.jsonl) | tested |
| `plan.checked` | plan, version 1 | [crates/hive-core/golden/plan.checked/v1.jsonl](../../crates/hive-core/golden/plan.checked/v1.jsonl) | tested |
| `plan.matched` | plan, version 1 | [crates/hive-core/golden/plan.matched/v1.jsonl](../../crates/hive-core/golden/plan.matched/v1.jsonl) | tested |
| `plan.question_answered` | plan, version 1 | [crates/hive-core/golden/plan.question_answered/v1.jsonl](../../crates/hive-core/golden/plan.question_answered/v1.jsonl) | tested |
| `plan.question_asked` | plan, version 1 | [crates/hive-core/golden/plan.question_asked/v1.jsonl](../../crates/hive-core/golden/plan.question_asked/v1.jsonl) | tested |
| `plan.rejected` | plan, version 1 | [crates/hive-core/golden/plan.rejected/v1.jsonl](../../crates/hive-core/golden/plan.rejected/v1.jsonl) | tested |
| `route.checked` | route, version 1 | [crates/hive-core/golden/route.checked/v1.jsonl](../../crates/hive-core/golden/route.checked/v1.jsonl) | tested |
| `rule.decided` | rule, version 1 | [crates/hive-core/golden/rule.decided/v1.jsonl](../../crates/hive-core/golden/rule.decided/v1.jsonl) | tested |
| `run.defined` | run, version 1 | [crates/hive-core/golden/run.defined/v1.jsonl](../../crates/hive-core/golden/run.defined/v1.jsonl) | tested |
| `run.ended` | run, version 1 | [crates/hive-core/golden/run.ended/v1.jsonl](../../crates/hive-core/golden/run.ended/v1.jsonl) | tested |
| `run.started` | run, version 1 | [crates/hive-core/golden/run.started/v1.jsonl](../../crates/hive-core/golden/run.started/v1.jsonl) | tested |
| `schedule.fired` | schedule, version 1 | [crates/hive-core/golden/schedule.fired/v1.jsonl](../../crates/hive-core/golden/schedule.fired/v1.jsonl) | tested |
| `secret.caught` | secret, version 1 | [crates/hive-core/golden/secret.caught/v1.jsonl](../../crates/hive-core/golden/secret.caught/v1.jsonl) | tested |
| `secret.denied` | secret, version 2 | [crates/hive-core/golden/secret.denied/v2.jsonl](../../crates/hive-core/golden/secret.denied/v2.jsonl) | tested |
| `secret.exposed` | secret, version 1 | [crates/hive-core/golden/secret.exposed/v1.jsonl](../../crates/hive-core/golden/secret.exposed/v1.jsonl) | tested |
| `secret.removed` | secret, version 1 | [crates/hive-core/golden/secret.removed/v1.jsonl](../../crates/hive-core/golden/secret.removed/v1.jsonl) | tested |
| `secret.rotated` | secret, version 1 | [crates/hive-core/golden/secret.rotated/v1.jsonl](../../crates/hive-core/golden/secret.rotated/v1.jsonl) | tested |
| `secret.scoped` | secret, version 1 | [crates/hive-core/golden/secret.scoped/v1.jsonl](../../crates/hive-core/golden/secret.scoped/v1.jsonl) | tested |
| `secret.stored` | secret, version 1 | [crates/hive-core/golden/secret.stored/v1.jsonl](../../crates/hive-core/golden/secret.stored/v1.jsonl) | tested |
| `secret.used` | secret, version 1 | [crates/hive-core/golden/secret.used/v1.jsonl](../../crates/hive-core/golden/secret.used/v1.jsonl) | tested |
| `session.compacted` | session, version 1 | [crates/hive-core/golden/session.compacted/v1.jsonl](../../crates/hive-core/golden/session.compacted/v1.jsonl) | tested |
| `session.ended` | session, version 1 | [crates/hive-core/golden/session.ended/v1.jsonl](../../crates/hive-core/golden/session.ended/v1.jsonl) | tested |
| `session.given` | session, version 1 | [crates/hive-core/golden/session.given/v1.jsonl](../../crates/hive-core/golden/session.given/v1.jsonl) | tested |
| `session.interrupted` | session, version 1 | [crates/hive-core/golden/session.interrupted/v1.jsonl](../../crates/hive-core/golden/session.interrupted/v1.jsonl) | tested |
| `session.launched` | session, version 1 | [crates/hive-core/golden/session.launched/v1.jsonl](../../crates/hive-core/golden/session.launched/v1.jsonl) | tested |
| `session.prompted` | session, version 1 | [crates/hive-core/golden/session.prompted/v1.jsonl](../../crates/hive-core/golden/session.prompted/v1.jsonl) | tested |
| `session.reported` | session, version 1 | [crates/hive-core/golden/session.reported/v1.jsonl](../../crates/hive-core/golden/session.reported/v1.jsonl) | tested |
| `session.resumed` | session, version 1 | [crates/hive-core/golden/session.resumed/v1.jsonl](../../crates/hive-core/golden/session.resumed/v1.jsonl) | tested |
| `session.started` | session, version 1 | [crates/hive-core/golden/session.started/v1.jsonl](../../crates/hive-core/golden/session.started/v1.jsonl) | tested |
| `session.status_read` | session, version 1 | [crates/hive-core/golden/session.status_read/v1.jsonl](../../crates/hive-core/golden/session.status_read/v1.jsonl) | tested |
| `skill.loaded` | skill, version 1 | [crates/hive-core/golden/skill.loaded/v1.jsonl](../../crates/hive-core/golden/skill.loaded/v1.jsonl) | tested |
| `task.check_failed` | task, version 1 | [crates/hive-core/golden/task.check_failed/v1.jsonl](../../crates/hive-core/golden/task.check_failed/v1.jsonl) | tested |
| `task.created` | task, version 2 | [crates/hive-core/golden/task.created/v2.jsonl](../../crates/hive-core/golden/task.created/v2.jsonl) | tested |
| `task.item_checked` | task, version 1 | [crates/hive-core/golden/task.item_checked/v1.jsonl](../../crates/hive-core/golden/task.item_checked/v1.jsonl) | tested |
| `task.updated` | task, version 1 | [crates/hive-core/golden/task.updated/v1.jsonl](../../crates/hive-core/golden/task.updated/v1.jsonl) | tested |
| `template.ran` | template, version 1 | [crates/hive-core/golden/template.ran/v1.jsonl](../../crates/hive-core/golden/template.ran/v1.jsonl) | tested |
| `timer.cancelled` | timer, version 1 | [crates/hive-core/golden/timer.cancelled/v1.jsonl](../../crates/hive-core/golden/timer.cancelled/v1.jsonl) | tested |
| `timer.fired` | timer, version 1 | [crates/hive-core/golden/timer.fired/v1.jsonl](../../crates/hive-core/golden/timer.fired/v1.jsonl) | tested |
| `timer.set` | timer, version 1 | [crates/hive-core/golden/timer.set/v1.jsonl](../../crates/hive-core/golden/timer.set/v1.jsonl) | tested |
| `tool.called` | tool, version 1 | [crates/hive-core/golden/tool.called/v1.jsonl](../../crates/hive-core/golden/tool.called/v1.jsonl) | tested |
| `tool.finished` | tool, version 1 | [crates/hive-core/golden/tool.finished/v1.jsonl](../../crates/hive-core/golden/tool.finished/v1.jsonl) | tested |
| `tool.reported` | tool, version 1 | [crates/hive-core/golden/tool.reported/v1.jsonl](../../crates/hive-core/golden/tool.reported/v1.jsonl) | tested |
| `turn.ended` | turn, version 1 | [crates/hive-core/golden/turn.ended/v1.jsonl](../../crates/hive-core/golden/turn.ended/v1.jsonl) | tested |
| `turn.reported` | turn, version 1 | [crates/hive-core/golden/turn.reported/v1.jsonl](../../crates/hive-core/golden/turn.reported/v1.jsonl) | tested |
| `turn.started` | turn, version 1 | [crates/hive-core/golden/turn.started/v1.jsonl](../../crates/hive-core/golden/turn.started/v1.jsonl) | tested |
| `workflow.step_finished` | workflow, version 1 | [crates/hive-core/golden/workflow.step_finished/v1.jsonl](../../crates/hive-core/golden/workflow.step_finished/v1.jsonl) | tested |
| `workflow.step_started` | workflow, version 1 | [crates/hive-core/golden/workflow.step_started/v1.jsonl](../../crates/hive-core/golden/workflow.step_started/v1.jsonl) | tested |
| `workspace.recorded` | workspace, version 1 | [crates/hive-core/golden/workspace.recorded/v1.jsonl](../../crates/hive-core/golden/workspace.recorded/v1.jsonl) | tested |

## Routes of the API

Row `route`. Each operation of the document of the API, by the example of the mock and the first test that names its path, each parameter as any one name. From [openapi.json](../../crates/hive-api/openapi.json).

| Operation | About | Example | Test | State |
|---|---|---|---|---|
| `accounts.list` | GET `/v1/accounts` | [crates/hive-testkit/src/mock_api/examples/accounts.list.json](../../crates/hive-testkit/src/mock_api/examples/accounts.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `actor.get` | GET `/v1/actor` | [crates/hive-testkit/src/mock_api/examples/actor.get.json](../../crates/hive-testkit/src/mock_api/examples/actor.get.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `agents.get` | GET `/v1/agents/{agent}` | [crates/hive-testkit/src/mock_api/examples/agents.get.json](../../crates/hive-testkit/src/mock_api/examples/agents.get.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `agents.list` | GET `/v1/agents` | [crates/hive-testkit/src/mock_api/examples/agents.list.json](../../crates/hive-testkit/src/mock_api/examples/agents.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `agents.uses` | GET `/v1/agents/{agent}/uses` | [crates/hive-testkit/src/mock_api/examples/agents.uses.json](../../crates/hive-testkit/src/mock_api/examples/agents.uses.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `codes.make` | POST `/v1/codes` | [crates/hive-testkit/src/mock_api/examples/codes.make.json](../../crates/hive-testkit/src/mock_api/examples/codes.make.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `cost.get` | GET `/v1/cost` | [crates/hive-testkit/src/mock_api/examples/cost.get.json](../../crates/hive-testkit/src/mock_api/examples/cost.get.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `events.get` | GET `/v1/events/{event}` | [crates/hive-testkit/src/mock_api/examples/events.get.json](../../crates/hive-testkit/src/mock_api/examples/events.get.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `events.list` | GET `/v1/events` | [crates/hive-testkit/src/mock_api/examples/events.list.json](../../crates/hive-testkit/src/mock_api/examples/events.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `events.live` | GET `/v1/events/live` | [crates/hive-testkit/src/mock_api/examples/events.live.json](../../crates/hive-testkit/src/mock_api/examples/events.live.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `findings.list` | GET `/v1/findings` | [crates/hive-testkit/src/mock_api/examples/findings.list.json](../../crates/hive-testkit/src/mock_api/examples/findings.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `installation.get` | GET `/v1/installation` | [crates/hive-testkit/src/mock_api/examples/installation.get.json](../../crates/hive-testkit/src/mock_api/examples/installation.get.json) | [crates/hive-api/src/contract/document.rs](../../crates/hive-api/src/contract/document.rs) | tested |
| `nodes.list` | GET `/v1/nodes` | [crates/hive-testkit/src/mock_api/examples/nodes.list.json](../../crates/hive-testkit/src/mock_api/examples/nodes.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `open.redeem` | POST `/v1/open` | [crates/hive-testkit/src/mock_api/examples/open.redeem.json](../../crates/hive-testkit/src/mock_api/examples/open.redeem.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `placements.list` | GET `/v1/placements` | [crates/hive-testkit/src/mock_api/examples/placements.list.json](../../crates/hive-testkit/src/mock_api/examples/placements.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `projects.list` | GET `/v1/projects` | [crates/hive-testkit/src/mock_api/examples/projects.list.json](../../crates/hive-testkit/src/mock_api/examples/projects.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `router.sessions` | GET `/v1/router/sessions` | [crates/hive-testkit/src/mock_api/examples/router.sessions.json](../../crates/hive-testkit/src/mock_api/examples/router.sessions.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `runs.get` | GET `/v1/runs/{run}` | [crates/hive-testkit/src/mock_api/examples/runs.get.json](../../crates/hive-testkit/src/mock_api/examples/runs.get.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `runs.list` | GET `/v1/runs` | [crates/hive-testkit/src/mock_api/examples/runs.list.json](../../crates/hive-testkit/src/mock_api/examples/runs.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `runs.tree` | GET `/v1/runs/{run}/tree` | [crates/hive-testkit/src/mock_api/examples/runs.tree.json](../../crates/hive-testkit/src/mock_api/examples/runs.tree.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `secrets.get` | GET `/v1/secrets/{handle}` | [crates/hive-testkit/src/mock_api/examples/secrets.get.json](../../crates/hive-testkit/src/mock_api/examples/secrets.get.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `secrets.list` | GET `/v1/secrets` | [crates/hive-testkit/src/mock_api/examples/secrets.list.json](../../crates/hive-testkit/src/mock_api/examples/secrets.list.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `secrets.remove` | POST `/v1/secrets/{handle}/remove` | [crates/hive-testkit/src/mock_api/examples/secrets.remove.json](../../crates/hive-testkit/src/mock_api/examples/secrets.remove.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `secrets.rotated` | POST `/v1/secrets/{handle}/rotated` | [crates/hive-testkit/src/mock_api/examples/secrets.rotated.json](../../crates/hive-testkit/src/mock_api/examples/secrets.rotated.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `secrets.scope` | POST `/v1/secrets/{handle}/scope` | [crates/hive-testkit/src/mock_api/examples/secrets.scope.json](../../crates/hive-testkit/src/mock_api/examples/secrets.scope.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `secrets.store` | POST `/v1/secrets` | [crates/hive-testkit/src/mock_api/examples/secrets.store.json](../../crates/hive-testkit/src/mock_api/examples/secrets.store.json) | [crates/hive-api/src/contract/door.rs](../../crates/hive-api/src/contract/door.rs) | tested |
| `secrets.use` | POST `/v1/secrets/{handle}/use` | [crates/hive-testkit/src/mock_api/examples/secrets.use.json](../../crates/hive-testkit/src/mock_api/examples/secrets.use.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `sessions.get` | GET `/v1/sessions/{session}` | [crates/hive-testkit/src/mock_api/examples/sessions.get.json](../../crates/hive-testkit/src/mock_api/examples/sessions.get.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `sessions.list` | GET `/v1/sessions` | [crates/hive-testkit/src/mock_api/examples/sessions.list.json](../../crates/hive-testkit/src/mock_api/examples/sessions.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |
| `tasks.list` | GET `/v1/tasks` | [crates/hive-testkit/src/mock_api/examples/tasks.list.json](../../crates/hive-testkit/src/mock_api/examples/tasks.list.json) | [crates/hive-api/src/contract/routes.rs](../../crates/hive-api/src/contract/routes.rs) | tested |

## Commands

Row `command`. Each command of the table of commands that is in the binary, by its stored output and the first test that runs it. A command that is not in the binary waits for its block. From [architecture.md](../../docs/architecture.md).

| Command | About | Snapshot | Test | State |
|---|---|---|---|---|
| `accounts` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/accounts/mod.rs](../../crates/hive/src/cli/accounts/mod.rs) | tested |
| `answer` | phase 2, B33 | none | none | waits for B33 |
| `cache` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/cache/mod.rs](../../crates/hive/src/cli/cache/mod.rs) | tested |
| `check` | phase 1, B11 | none | [crates/hive/src/cli/check/mod.rs](../../crates/hive/src/cli/check/mod.rs) | tested |
| `completions` | phase 1, B15 | none | [crates/hive/src/cli/completions/mod.rs](../../crates/hive/src/cli/completions/mod.rs) | tested |
| `cost` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/cost/mod.rs](../../crates/hive/src/cli/cost/mod.rs) | tested |
| `daemon` | phase 1, B14 | none | [crates/hive/src/daemon/diagnostics.rs](../../crates/hive/src/daemon/diagnostics.rs) | tested |
| `db` | phase 1, B08 | none | [crates/hive/src/cli/mod.rs](../../crates/hive/src/cli/mod.rs) | tested |
| `detect` | phase 1, B20 | none | [crates/hive/src/cli/detect/mod.rs](../../crates/hive/src/cli/detect/mod.rs) | tested |
| `doctor` | phase 1, B22 | none | [crates/hive/src/doctor/report.rs](../../crates/hive/src/doctor/report.rs) | waits for B22 |
| `events` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/events/mod.rs](../../crates/hive/src/cli/events/mod.rs) | tested |
| `hook` | phase 1, B12 | none | [crates/hive/src/cli/hook/tests.rs](../../crates/hive/src/cli/hook/tests.rs) | tested |
| `import` | phase 1, B13 | none | none | waits for B13 |
| `inbox` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/inbox/mod.rs](../../crates/hive/src/cli/inbox/mod.rs) | tested |
| `node` | phase 4, B53 | none | [crates/hive/src/daemon/hub.rs](../../crates/hive/src/daemon/hub.rs) | waits for B53 |
| `nodes` | phase 4, B54 | none | [crates/hive/src/cli/status/mod.rs](../../crates/hive/src/cli/status/mod.rs) | waits for B54 |
| `open` | phase 1, B17 | none | [crates/hive/src/cli/open/mod.rs](../../crates/hive/src/cli/open/mod.rs) | tested |
| `plan` | phase 3, B45 | none | none | waits for B45 |
| `preflight` | phase 3, B45 | none | none | waits for B45 |
| `proposals` | phase 2, B37 | none | none | waits for B37 |
| `related` | phase 5, B64 | none | none | waits for B64 |
| `rotate` | phase 2, B35 | none | none | waits for B35 |
| `router` | phase 1, B19 | none | [crates/hive/src/cli/mod.rs](../../crates/hive/src/cli/mod.rs) | tested |
| `rules` | phase 1, B28 | none | [crates/hive/src/cli/rules/tests.rs](../../crates/hive/src/cli/rules/tests.rs) | tested |
| `run` | phase 3, B43 | none | [crates/hive/src/cli/status/mod.rs](../../crates/hive/src/cli/status/mod.rs) | waits for B43 |
| `runs` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/mod.rs](../../crates/hive/src/cli/mod.rs) | tested |
| `sanitize` | phase 2, B30 | none | none | waits for B30 |
| `search` | phase 5, B63 | none | none | waits for B63 |
| `secrets` | phase 2, B29 | none | none | waits for B29 |
| `sessions` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/detect/mod.rs](../../crates/hive/src/cli/detect/mod.rs) | tested |
| `setup` | phase 1, B22 | none | [crates/hive/src/daemon/command.rs](../../crates/hive/src/daemon/command.rs) | tested |
| `status` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/mod.rs](../../crates/hive/src/cli/mod.rs) | tested |
| `statusline` | phase 1, B12 | none | [crates/hive/src/cli/hook/tests.rs](../../crates/hive/src/cli/hook/tests.rs) | tested |
| `templates` | phase 3, B46 | none | none | waits for B46 |
| `tree` | phase 1, B15 | [crates/hive/fixtures/cli/cache.txt](../../crates/hive/fixtures/cli/cache.txt) | [crates/hive/src/cli/mod.rs](../../crates/hive/src/cli/mod.rs) | tested |
| `tui` | phase 1, B16 | none | [crates/hive/tests/tui/pty.rs](../../crates/hive/tests/tui/pty.rs) | tested |

## Hook events

Row `hook`. Each point that the adapter of Claude Code reads, by the first fixture that holds it and the first test that names it. From [point.rs](../../crates/hive-claude/src/hooks/point.rs).

| Point | Fixture | Test | State |
|---|---|---|---|
| `Interrupt` | [crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |
| `PermissionDenied` | none | [crates/hive-claude/src/hooks/tests.rs](../../crates/hive-claude/src/hooks/tests.rs) | tested |
| `PermissionRequest` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/point.rs](../../crates/hive-claude/src/hooks/point.rs) | tested |
| `PostCompact` | [crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl) | [crates/hive-claude/src/hooks/tests.rs](../../crates/hive-claude/src/hooks/tests.rs) | tested |
| `PostToolUse` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |
| `PostToolUseFailure` | [crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |
| `PreToolUse` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |
| `SessionEnd` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/point.rs](../../crates/hive-claude/src/hooks/point.rs) | tested |
| `SessionStart` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/tests.rs](../../crates/hive-claude/src/hooks/tests.rs) | tested |
| `Stop` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |
| `StopFailure` | none | [crates/hive-claude/src/hooks/point.rs](../../crates/hive-claude/src/hooks/point.rs) | tested |
| `SubagentStart` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/tests.rs](../../crates/hive-claude/src/hooks/tests.rs) | tested |
| `SubagentStop` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/point.rs](../../crates/hive-claude/src/hooks/point.rs) | tested |
| `UserPromptExpansion` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/tests.rs](../../crates/hive-claude/src/hooks/tests.rs) | tested |
| `UserPromptSubmit` | [crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl](../../crates/hive-claude/fixtures/hooks/first-session/hooks.jsonl) | [crates/hive-claude/src/hooks/payload.rs](../../crates/hive-claude/src/hooks/payload.rs) | tested |

## Kinds of definition file

Row `definition`. Each kind of the registry, by a sketch of the docs that loads as it and a seeded file of it that is refused with its message. A kind that is not built waits for its block. From [mod.rs](../../crates/hive-registry/src/kinds/mod.rs).

| Kind | Loads | Refused | State |
|---|---|---|---|
| `accounts` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | [crates/hive-registry/fixtures/seeded/expected.txt](../../crates/hive-registry/fixtures/seeded/expected.txt) | tested |
| `connector` | none | none | waits for B55 |
| `landscape` | none | none | waits for B54 |
| `prices` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | [crates/hive-registry/fixtures/seeded/expected.txt](../../crates/hive-registry/fixtures/seeded/expected.txt) | tested |
| `project` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | [crates/hive-registry/fixtures/seeded/expected.txt](../../crates/hive-registry/fixtures/seeded/expected.txt) | tested |
| `role` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | [crates/hive-registry/fixtures/seeded/expected.txt](../../crates/hive-registry/fixtures/seeded/expected.txt) | tested |
| `router` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | [crates/hive-registry/fixtures/seeded/expected.txt](../../crates/hive-registry/fixtures/seeded/expected.txt) | tested |
| `rules` | [crates/hive-registry/tests/sketches.txt](../../crates/hive-registry/tests/sketches.txt) | none | tested, by a line Ledger: in [crates/hive-registry/src/kinds/rules/tests.rs](../../crates/hive-registry/src/kinds/rules/tests.rs) |
| `sanitizer` | none | none | waits for B30 |
| `schedule` | none | none | waits for B47 |
| `swarm` | none | none | waits for B43 |
| `template` | none | none | waits for B46 |
| `workflow` | none | none | waits for B44 |

## Capabilities

Row `capability`. Each line of the conformance suite of the adapters, by its tests, by the reason why no test of the suite holds it, or by the block it waits for. From [suite.rs](../../crates/hive-testkit/src/suite.rs).

| Capability | About | Tests | State |
|---|---|---|---|
| `AccountHomePerProcess` |  | none | untested: B32 starts the harness under the home of the profile of a launch; the fake harness has one home, its folder |
| `AnswerPermission` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `AnswerQuestion` | 2 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `BlockingHooks` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `EventStream` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `FollowUp` | 2 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `Fork` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `Interrupt` | 2 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `McpClient` |  | none | untested: B41 holds that a launched session calls the toolbelt that its configuration names; the fake harness calls no MCP server |
| `ReadsAgentsFile` |  | none | untested: B32 confirms it in a live run of the harness; the fake harness reads no file of its workspace |
| `ReadsSkills` |  | none | untested: B32 confirms it in a live run of the harness; the fake harness reads no skill |
| `ReportsLimits` | 2 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `ReportsMoney` |  | none | untested: B13 reads the cost that a harness reports in its telemetry; the native dialect reports tokens alone |
| `Resume` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |
| `RewriteOwnToolResult` | 1 tests | [crates/hive-adapter/src/suite.rs](../../crates/hive-adapter/src/suite.rs) | tested |
| `SteerMidTurn` |  | none | untested: B32 confirms against the live harness that a turn takes a steer in its middle; the fake harness takes a follow-up only where its script waits for one |
| `SubAgentAttribution` |  | none | untested: B09 hangs what each worker did under it in the tree, for a harness that tells its workers apart; the worker of the script of the suite does nothing of its own |
| `SubAgentModel` |  | none | untested: B12 reads the model of a worker from the hooks of its harness; the worker of the script of the suite states no model of its own |
| `TakesSessionId` | 3 tests | [crates/hive-testkit/src/suite.rs](../../crates/hive-testkit/src/suite.rs) | tested |

## Tests left out on a system

Row `skipped`. Each test that a cfg of a system leaves out on some system, by its own cfg, by the cfg of its file or by the cfg of its module, or that it ignores on some system, with the reason of its doc or else of the doc of its module. This row lists and fails nothing.

| Test | About | File | State |
|---|---|---|---|
| `hive a_child_is_a_process_made_as_it_started_until_it_ends` | any(windows, target_os = "linux", target_os = "macos") | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | no reason given |
| `hive a_child_that_closes_its_outputs_and_runs_on_is_ended` | unix | [crates/hive/src/doctor/machine.rs](../../crates/hive/src/doctor/machine.rs) | no reason given |
| `hive a_daemon_in_the_background_stops_cleanly_at_the_end_of_the_session_before_it_lets_it_end` | windows | [crates/hive/tests/daemon/commands.rs](../../crates/hive/tests/daemon/commands.rs) | On Windows a daemon in the background, which has no console, learns of the end of the session of its user through its window, and lets the session end only once it stopped cleanly: `api.json` is gone, the lock of the home is free, and the next start finds a store that was closed. The test sends the window what the system sends at a logoff; the session of the person goes on. |
| `hive a_daemon_that_outlives_its_stop_stops_setup` | windows | [crates/hive/src/setup/steps.rs](../../crates/hive/src/setup/steps.rs) | no reason given |
| `hive a_fifo_named_tui_json_is_no_choice_and_nothing_waits_on_it` | unix | [crates/hive/src/cli/tui/remember.rs](../../crates/hive/src/cli/tui/remember.rs) | no reason given |
| `hive a_helper_that_measures_the_console` | windows | [crates/hive/tests/tui/pty.rs](../../crates/hive/tests/tui/pty.rs) | Not a test of its own: on Windows, the measuring helper of [`Pty::start`], which runs in the pseudo-terminal with [`MEASURE`] set to the words of the program under test. It writes the mode of the console's input, runs the program in the same console and waits for its end, writes the mode again, and ends with the program's code. Without the variable it does nothing. |
| `hive a_linked_database_is_read_through_the_journal_beside_its_target` | unix | [crates/hive/src/setup/guard.rs](../../crates/hive/src/setup/guard.rs) | no reason given |
| `hive a_missing_path_value_is_made_to_expand_and_undo_removes_it` | windows | [crates/hive/src/setup/path/mod.rs](../../crates/hive/src/setup/path/mod.rs) | no reason given |
| `hive a_name_beyond_ascii_shows_on_a_console_of_any_code_page` | windows, by mod windows | [crates/hive/tests/cli/console.rs](../../crates/hive/tests/cli/console.rs) | no reason given |
| `hive a_plain_path_value_keeps_its_type_and_undo_puts_it_back` | windows | [crates/hive/src/setup/path/mod.rs](../../crates/hive/src/setup/path/mod.rs) | no reason given |
| `hive a_record_that_is_a_link_is_refused` | unix | [crates/hive/src/setup/record.rs](../../crates/hive/src/setup/record.rs) | no reason given |
| `hive a_refused_selftest_exits_with_1` | all(test, windows), by mod tests | [crates/hive/src/selftest/job.rs](../../crates/hive/src/selftest/job.rs) | A selftest that is refused exits with 1: the job that holds it does not end it with the code 0 as `run` returns. |
| `hive a_start_file_that_is_a_link_is_written_where_it_leads_and_keeps_its_mode` | unix | [crates/hive/src/setup/path/mod.rs](../../crates/hive/src/setup/path/mod.rs) | no reason given |
| `hive a_start_file_that_is_a_link_leading_nowhere_is_left_as_it_is` | unix | [crates/hive/src/setup/path/mod.rs](../../crates/hive/src/setup/path/mod.rs) | no reason given |
| `hive a_task_that_is_not_there_is_none` | windows | [crates/hive/src/daemon/install/windows.rs](../../crates/hive/src/daemon/install/windows.rs) | The query of a task that is not there reads as no task, and asks the Task Scheduler alone: nothing is registered or removed. |
| `hive a_text_value_reads_back_as_written_with_its_type` | windows, by mod registry | [crates/hive/src/setup/registry.rs](../../crates/hive/src/setup/registry.rs) | Windows: the registry of the user, through the calls of the system, which the standard library does not give. Setup writes one value, `Path` of `HKCU\Environment`, and sends the notice of a change of the environment. `hive doctor` reads three more: `LongPathsEnabled` under `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem`, which every user may read, and the proxy of the user's Internet settings under `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`. |
| `hive an_end_of_the_session_called_off_stops_nothing` | windows, by mod session | [crates/hive/src/daemon/session.rs](../../crates/hive/src/daemon/session.rs) | An end of the session that was called off stops nothing, and a window whose guard went stops nothing either. |
| `hive an_id_that_names_no_process_is_gone` | any(windows, target_os = "linux", target_os = "macos") | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | An id that names no process is gone, as the system says it, and not a question that failed: the ids of processes on Windows are multiples of four, and Linux and macOS give none so large. |
| `hive db_check_through_a_link_leaves_the_journal_beside_its_file` | unix | [crates/hive/src/cli/db/mod.rs](../../crates/hive/src/cli/db/mod.rs) | On Linux and macOS, where the file of the store is a symbolic link, SQLite keeps the journal beside the file that the link leads to, and `hive db check` leaves that journal and that file as it found them: a connection that may write would copy the journal into the file and remove it as it closed. The folder of the link keeps its one name. |
| `hive exit_helper` | all(test, windows), by mod tests | [crates/hive/src/selftest/job.rs](../../crates/hive/src/selftest/job.rs) | A program of the test below, which runs `hive selftest` with a root that cannot be made, and exits with the code that `run` gives, as `main` does: 1 where it is 1, and 9 otherwise. A process that the job ended exits with neither. Without its variable it passes at once. |
| `hive helper` | all(test, windows), by mod tests | [crates/hive/src/selftest/job.rs](../../crates/hive/src/selftest/job.rs) | A program of the test below, which plays the selftest: it holds this process as the selftest does, starts a wait of five minutes on the loopback alone, says its id and waits for it. Without its variable it passes at once. |
| `hive nothing_that_looks_for_the_checkout_follows_a_link_of_the_repository` | unix | [crates/hive/src/cli/check/mod.rs](../../crates/hive/src/cli/check/mod.rs) | Nothing that looks for the checkout follows a link of a repository: a link at the top of a checkout, a `.hive/` that leads to a folder outside that holds a project file, a project file that leads out, and the `.hive/` of a folder below a checkout that leads out. A link out on the way to a project file makes its folder a checkout, whose walk says it, and nothing is asked of a place outside. The folder that holds them all is the person's. |
| `hive on_unix_a_file_of_the_home_is_its_owners_alone_under_every_umask` | unix | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | A umask is the process's own, so each runs in a child of the test, a run of this test alone, and no other test of the process writes under it. |
| `hive on_unix_a_link_or_a_fifo_named_api_json_is_refused_without_a_wait` | unix | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_unix_an_api_json_that_its_group_or_others_may_write_is_refused` | unix | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_windows_a_link_named_api_json_is_refused_where_the_test_may_make_one` | windows | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_windows_an_api_json_under_an_oplock_is_refused_at_once` | windows | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_windows_an_api_json_whose_dacl_lets_others_change_it_is_refused` | windows | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_windows_api_json_names_its_owner_and_system_alone_wherever_the_home_lies` | windows | [crates/hive/src/daemon/home.rs](../../crates/hive/src/daemon/home.rs) | no reason given |
| `hive on_windows_the_form_http_holds_the_key_for_its_owner_alone_and_undo_puts_the_rights_back` | windows | [crates/hive/src/setup/claude/tests.rs](../../crates/hive/src/setup/claude/tests.rs) | On Windows the settings file that holds the key admits no account but its owner and SYSTEM, whatever its folder hands down, and undo gives back the owner and the DACL that it had: its own entries, and where it was not protected, those that its folder hands down at the undo. |
| `hive on_windows_undo_says_where_the_owner_is_not_put_back` | windows | [crates/hive/src/setup/claude/tests.rs](../../crates/hive/src/setup/claude/tests.rs) | On Windows, where the owner that the record holds is one that the account may not give, undo puts the DACL back all the same and says that the owner is not. |
| `hive only_an_error_that_names_no_process_says_that_it_is_gone` | windows | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | Of the errors of a question of the system, only those that say that no process of the id runs say that it is gone, a refusal of access is a refusal, and every other is no answer (the module doc, A process). |
| `hive only_an_error_that_names_no_process_says_that_it_is_gone` | target_os = "linux" | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | Of the errors of a question of the system, only those that say that no process of the id runs say that it is gone, a refusal of access is a refusal, and every other is no answer (the module doc, A process). |
| `hive only_an_error_that_names_no_process_says_that_it_is_gone` | target_os = "macos" | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | Of the errors of a question of the system, only those that say that no process of the id runs say that it is gone, a refusal of access is a refusal, and every other is no answer (the module doc, A process). |
| `hive processes_made_one_after_the_other_bear_no_decreasing_times` | target_os = "linux" | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | Processes made one after the other bear no decreasing times: on Linux the time of a process is read on two clocks and cut to milliseconds once, so two processes made within one tick of its timer, asked about at two times, bear one time, and not one millisecond apart in either order (the module doc, A process). Each batch starts three children one after the other and asks the time of each as it starts, so that the questions fall in other milliseconds. |
| `hive the_daemon_is_the_process_that_the_home_names_where_it_runs_the_program` | windows, by mod remove | [crates/hive/src/setup/remove.rs](../../crates/hive/src/setup/remove.rs) | Windows: the removal of the installed binary by undo that runs from it. |
| `hive the_end_of_the_session_stops_the_daemon_and_waits_until_the_stop_is_done` | windows, by mod session | [crates/hive/src/daemon/session.rs](../../crates/hive/src/daemon/session.rs) | The end of the session asks the daemon to stop and lets the session end only once the stop is done, where a daemon without a console would hear nothing of it. |
| `hive the_hidden_step_runs_only_from_a_copy_in_the_temporary_folder` | windows, by mod remove | [crates/hive/src/setup/remove.rs](../../crates/hive/src/setup/remove.rs) | Windows: the removal of the installed binary by undo that runs from it. |
| `hive the_listener_of_a_start_is_bound_with_exclusiveaddruse` | windows | [crates/hive/src/daemon/kept.rs](../../crates/hive/src/daemon/kept.rs) | On Windows the listener of a start is bound with `SO_EXCLUSIVEADDRUSE` (the module doc, The port): the option reads back as set. |
| `hive the_mark_of_a_download_on_windows_warns` | windows | [crates/hive/src/doctor/checks/install.rs](../../crates/hive/src/doctor/checks/install.rs) | no reason given |
| `hive the_owner_of_a_file_is_its_users_and_a_missing_file_has_none` | unix | [crates/hive/src/setup/session.rs](../../crates/hive/src/setup/session.rs) | no reason given |
| `hive the_stamp_of_a_hook_is_the_creation_time_of_its_process` | any(windows, target_os = "linux", target_os = "macos") | [crates/hive/src/cli/hook/tests.rs](../../crates/hive/src/cli/hook/tests.rs) | The stamp of the shim's own process: the time at which the system made it, and a seed of the system's randomness, fresh for each input. That the harness makes the processes of its hooks in the order in which it fires their points rests on the recording of release 2.1.347, of the hooks as setup writes them, which shows it for each hook whose start the harness logs. |
| `hive the_stop_of_the_doer_ends_the_step_while_the_daemon_runs` | windows | [crates/hive/src/setup/steps.rs](../../crates/hive/src/setup/steps.rs) | no reason given |
| `hive the_sweep_asks_the_binary_of_a_leftover_to_uninstall_and_stop_its_daemon` | unix | [crates/hive/src/selftest/prefix.rs](../../crates/hive/src/selftest/prefix.rs) | A leftover with its own binary: the sweep asks that binary to remove the entry at logon that its marker names, then to stop its daemon, each with the leftover's home, and removes the leftover. The binary is a script of `sh` that notes its words, so the test runs where `sh` runs a script by its first line, on macOS and Linux; the sweep starts it through `process::run`, as every child, whose tests run on every system. |
| `hive the_sweep_asks_the_binary_of_a_leftover_whose_marker_does_not_read_to_uninstall` | unix | [crates/hive/src/selftest/prefix.rs](../../crates/hive/src/selftest/prefix.rs) | A leftover whose marker does not read may have named an entry at logon: the sweep asks its binary to remove one, removes the leftover only where that ended with 0, and keeps it with why otherwise, its daemon stopped either way. |
| `hive the_sweep_keeps_a_leftover_whose_entry_at_logon_was_not_removed` | unix | [crates/hive/src/selftest/prefix.rs](../../crates/hive/src/selftest/prefix.rs) | A leftover whose binary cannot remove the entry at logon that its marker names is kept, with why, and its daemon is still asked to stop; one with no binary is kept too, and so is one whose daemon did not stop. |
| `hive the_system_names_this_node` | unix | [crates/hive/src/selftest/names.rs](../../crates/hive/src/selftest/names.rs) | macOS and Linux give the name of the node from the system, where no variable holds it. |
| `hive the_system_names_this_node_on_windows` | windows | [crates/hive/src/selftest/names.rs](../../crates/hive/src/selftest/names.rs) | Windows gives the DNS name of the node, which `hostname.exe` prints and which may differ from `COMPUTERNAME` in every character, and the environment of this process holds it. The test says no name: an assertion that fails says only that the name is missing. |
| `hive the_system_refuses_a_child_that_lets_no_one_ask_and_the_watch_counts_it_gone` | windows | [crates/hive/src/daemon/watch.rs](../../crates/hive/src/daemon/watch.rs) | The watch on the system's own processes, on Windows, where a test can make the system refuse the question of a process: a child of the test that lets no one ask about it is refused, as a process of another user is, and the watch, which took it while the system answered, counts it gone. The test asks under a copy of its token without the privilege to debug ([`WithoutDebugging`]), so the system refuses it the child wherever it runs. |
| `hive the_system_says_that_a_child_that_ended_is_gone` | any(windows, target_os = "linux", target_os = "macos") | [crates/hive/src/daemon/watch.rs](../../crates/hive/src/daemon/watch.rs) | The watch on the system's own processes: a child of the test that runs is not gone, and one that ended is. |
| `hive the_users_folder_named_in_another_case_is_never_removed` | windows | [crates/hive/src/setup/steps.rs](../../crates/hive/src/setup/steps.rs) | no reason given |
| `hive the_values_that_the_doctor_reads_read` | windows, by mod registry | [crates/hive/src/setup/registry.rs](../../crates/hive/src/setup/registry.rs) | Windows: the registry of the user, through the calls of the system, which the standard library does not give. Setup writes one value, `Path` of `HKCU\Environment`, and sends the notice of a change of the environment. `hive doctor` reads three more: `LongPathsEnabled` under `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem`, which every user may read, and the proxy of the user's Internet settings under `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`. |
| `hive this_process_was_made_before_now` | any(windows, target_os = "linux", target_os = "macos") | [crates/hive/src/daemon/sources.rs](../../crates/hive/src/daemon/sources.rs) | no reason given |
| `hive undo_after_a_change_of_the_value_takes_out_only_setups_entry` | windows | [crates/hive/src/setup/path/mod.rs](../../crates/hive/src/setup/path/mod.rs) | no reason given |
| `hive undo_from_the_installed_binary_removes_it_after_it_ends` | windows | [crates/hive/tests/setup/prefix.rs](../../crates/hive/tests/setup/prefix.rs) | no reason given |
| `hive what_a_killed_selftest_started_ends_with_it` | all(test, windows), by mod tests | [crates/hive/src/selftest/job.rs](../../crates/hive/src/selftest/job.rs) | no reason given |
| `hive windows_gives_the_short_form_of_a_long_folder` | windows | [crates/hive/src/selftest/names.rs](../../crates/hive/src/selftest/names.rs) | Windows gives a short form of a folder whose name does not fit eight characters, and the selftest finds it, where the volume makes short forms at all. |
| `hive-claude a_command_line_at_the_bound_starts_on_windows_and_one_past_it_does_not` | windows | [crates/hive-claude/tests/launch.rs](../../crates/hive-claude/tests/launch.rs) | The count of a command line is the count that Windows holds to: a line of [`COMMAND_LINE_MOST`] characters starts, and a line of one more does not. The line holds a character outside the basic plane, two units of UTF-16, and a quoted word that ends in backslashes, which the quoting doubles. |
| `hive-registry a_checkout_named_by_its_short_name_knows_its_links_by_that_name` | windows | [crates/hive-registry/tests/roots.rs](../../crates/hive-registry/tests/roots.rs) | The test above on a checkout named by its short name, on Windows where the volume makes short names: a link whose text uses that name is within the checkout. Where the volume makes none, the test says so and passes over. |
| `hive-registry a_file_of_a_repository_that_leaves_its_checkout_is_refused_and_not_read` | unix | [crates/hive-registry/tests/roots.rs](../../crates/hive-registry/tests/roots.rs) | A link of a file in a repository is followed within its checkout and refused out of it, to a file of the person's or to a device alike. In the home a link is followed wherever it leads. |
| `hive-registry a_file_that_a_link_out_replaces_before_its_read_is_unreadable` | unix | [crates/hive-registry/tests/roots.rs](../../crates/hive-registry/tests/roots.rs) | A file of a repository that a link to a file outside its checkout replaces after the walk listed it is not followed there: the read goes to the place that the walk worked out and follows no link at its last name, so the file is `unreadable` for this load, and nothing of the text outside is read. |
| `hive-registry a_file_with_the_name_of_a_device_is_read_as_a_file` | windows | [crates/hive-registry/tests/roots.rs](../../crates/hive-registry/tests/roots.rs) | Windows reads a name such as `CON` as a device where a path is not written in full, and a read of the console waits for typing. The registry opens a file by its canonical path, so such a file is read as a file: here it gives the problem of its name, which no role may have. |
| `hive-registry disk_reads_a_file_named_as_a_device_as_the_file` | windows | [crates/hive-registry/src/file/mod.rs](../../crates/hive-registry/src/file/mod.rs) | A file named `CON`, made through the `\\?\` form, is read and listed as the file it is: the read asks for a file by its name in the canonical folder. The test guards that on a build of Windows that reads such a name as the console where a path is written plainly, whatever folder stands before it. Other builds, and perhaps the runner's, read `<folder>\CON` as the file by a plain path too, and there the test passes either way. |
| `hive-registry on_windows_the_open_of_a_read_here_fails_at_a_link_put_in_place_of_the_file` | windows | [crates/hive-registry/src/file/mod.rs](../../crates/hive-registry/src/file/mod.rs) | The open of a read here follows no link at its last name on Windows too: it opens the link itself (`FILE_FLAG_OPEN_REPARSE_POINT`), which is no regular file, so a link to a file outside that takes the place of the file after the name was asked what it is fails the read, and the file outside is not read. Windows makes a link to a file only in developer mode or for an administrator, as on the runner. A junction, which every node makes, cannot hold the open: it stands as a folder, and an open of a file fails at it whether it follows the junction or not. So where the node makes no link to a file, the test says so and holds nothing. |
| `hive-registry the_open_of_a_read_here_fails_at_a_link_put_in_place_of_the_file` | unix | [crates/hive-registry/src/file/mod.rs](../../crates/hive-registry/src/file/mod.rs) | The open of a read here follows no link at its last name, on its own: a link that takes the place of the file after the name was asked what it is fails the open, and the file outside that it names is not read. |
| `hive-registry what_is_no_regular_file_is_unreadable_and_never_waited_for` | unix | [crates/hive-registry/tests/roots.rs](../../crates/hive-registry/tests/roots.rs) | A pipe and a socket under names that a kind reads, which only Unix makes in a folder: each is `unreadable` at once, and a load does not wait for a writer that never comes. |
| `hive-store a_folder_on_a_share_of_this_machine_is_refused` | windows | [crates/hive-store/src/sqlite/local.rs](../../crates/hive-store/src/sqlite/local.rs) | Windows: the folder of a share of this machine, reached through the administrative share of its own drive, is refused. |
| `hive-store a_put_whose_folder_was_not_synced_leaves_no_file_without_its_row` | unix | [crates/hive-store/src/sqlite/unsynced.rs](../../crates/hive-store/src/sqlite/unsynced.rs) | D22.6 on Linux and macOS, where a put syncs the folder of its body after the move of its file onto its name. The layer fails that sync, for a put outside a group and for a put in a job of a group. Each put gives an error and writes no row, while its file is on its name. Its reference waits on the list of the bodies, so the end of its group removes the file: no file stays with no row, and no sweep is owed, so the close is clean. |
| `hive-store a_removal_in_a_group_of_a_file_held_through_the_close_goes_later` | windows | [crates/hive-store/src/sqlite/bodies.rs](../../crates/hive-store/src/sqlite/bodies.rs) | D15 on Windows, the reviewer's second case: inside a group, the file of a removal is held through the commit and the close. The removal is done, and the opening after the holder let go removes the file. |
| `hive-store a_removal_outside_a_group_of_a_held_file_is_done_and_the_file_goes_later` | windows | [crates/hive-store/src/sqlite/bodies.rs](../../crates/hive-store/src/sqlite/bodies.rs) | D15 on Windows, the reviewer's first case: outside a group, a removal of a body whose file another program holds is done, and its body reads as removed. The file waits, through the close, which leaves the store marked as not stopped cleanly, and the opening after the holder let go removes it. |
| `hive-store on_linux_the_syncers_own_handle_puts_every_page_of_the_journal_on_the_disk` | target_os = "linux" | [crates/hive-store/src/sqlite/syncer.rs](../../crates/hive-store/src/sqlite/syncer.rs) | On Linux, a sync on the syncer's own handle of the journal leaves no page of it in the cache of the system that is not on the disk, whichever handle wrote it: the commits of jobs handed as written leave such pages, which SQLite wrote on a handle of its own, and the syncer's pass puts every one of them on the disk. A home on a file system in memory, where nothing is ever on a disk, says so and holds nothing. |
| `hive-store on_unix_the_syncers_handle_stays_the_journal_as_it_starts_again_and_is_cut` | unix | [crates/hive-store/src/sqlite/unsynced.rs](../../crates/hive-store/src/sqlite/unsynced.rs) | The syncer's handle of the journal stays the file of the name of the journal while the journal starts again many times and is cut back to nothing at each start: SQLite starts the journal again in the same file and cuts that file, and removes it only as the last connection closes. A handle of a file that the name no longer named would sync nothing of the journal. |
| `hive-store statfs_says_the_temporary_folder_is_local` | target_os = "macos" | [crates/hive-store/src/sqlite/local.rs](../../crates/hive-store/src/sqlite/local.rs) | macOS: `statfs` reads the temporary folder, names its file system and says that it is local, so the folder is judged a place for the database. |
| `hive-store the_copy_of_a_backup_is_its_owners_alone_whatever_the_umask` | unix | [crates/hive-store/src/sqlite/backup.rs](../../crates/hive-store/src/sqlite/backup.rs) | D13: on Linux and macOS the copy of a backup is readable and writable by its owner alone from its making, under the umask 022 and under 000. Each copy is made by a child of this test executable started by a shell that sets the umask, through the kit's process layer. |
| `hive-store the_mounts_of_this_machine_read` | target_os = "linux" | [crates/hive-store/src/sqlite/local.rs](../../crates/hive-store/src/sqlite/local.rs) | Linux: the mounts of the machine that runs the test read, the root among them, and the temporary folder lies on a local disk. |
| `hive-testkit a_command_that_runs_on_after_its_output_ended_is_killed_within_the_wait` | unix | [crates/hive-testkit/src/fake/carry.rs](../../crates/hive-testkit/src/fake/carry.rs) | A command that closed its output and runs on is waited for within the wait of its hook alone, and is then killed: its answer is no answer, and the harness goes on. A shell that closes its standard output and then sleeps for a minute stands in for it, on the systems that have one at `/bin/sh`. |
| `hive-testkit a_command_that_runs_on_after_its_output_ended_is_killed_within_the_wait` | windows | [crates/hive-testkit/src/fake/carry.rs](../../crates/hive-testkit/src/fake/carry.rs) | The same on Windows, where no shell closes its standard output and runs on: a program that the test compiles first does it ([`CLOSES_ITS_OUTPUT`]). The compile comes before the command, so that the wait of the command holds that program alone. On one image of the runners of CI, the start of PowerShell and the compile of a type took more than the whole wait. The file that the program writes once its output ended tells that the command was killed by the bound of its end, and not by the wait for its answer. |
| `hive-testkit a_file_that_cannot_be_read_is_an_error` | unix | [crates/hive-testkit/src/canary/tests.rs](../../crates/hive-testkit/src/canary/tests.rs) | A file that cannot be read is an error. Run as root, every file reads, and the test has nothing to hold. |
| `hive-testkit a_home_that_is_held_says_that_it_was_not_removed` | windows | [crates/hive-testkit/src/runner/home.rs](../../crates/hive-testkit/src/runner/home.rs) | A home that holds a file that a process holds open, with no share of its deletion, as Windows keeps a file of a process that was ended for a while, is not removed, and the removal says which home and how long it tried; it goes once nothing holds it. |
| `hive-testkit a_junction_is_made_of_paths_with_either_separator_and_the_walk_meets_it_as_a_link` | windows | [crates/hive-testkit/src/scrub/check.rs](../../crates/hive-testkit/src/scrub/check.rs) | The fallback of `link` is held on every Windows node, and not only where the person may not make a link of the system: the walk meets a junction as a link. |
| `hive-testkit a_link_in_the_tree_is_an_error` | unix | [crates/hive-testkit/src/canary/tests.rs](../../crates/hive-testkit/src/canary/tests.rs) | A link is not followed and not passed over: it is an error. |
| `hive-testkit a_listener_that_a_child_holds_takes_no_connection_after_the_end` | target_os = "linux" | [crates/hive-testkit/src/runner/conductor.rs](../../crates/hive-testkit/src/runner/conductor.rs) | A child process that holds a handle of the conductor's listener, as a child that another thread starts does from its fork to its exec, keeps no listening after the end: the thread of accept shuts the listener down before it drops it. Without the shutdown, the test of the end above failed in 9 of 11 whole runs of the kit under WSL, by a connection that came in and was reset as the child let its copy go, and passed in 30 of 30 runs on its own. |
| `hive-testkit a_process_that_still_runs_fails_the_end_with_its_id` | unix | [crates/hive-testkit/src/fake/claude/hooks.rs](../../crates/hive-testkit/src/fake/claude/hooks.rs) | no reason given |
| `hive-testkit a_process_that_was_killed_and_not_reaped_is_gone` | unix | [crates/hive-testkit/src/fake/claude/hooks.rs](../../crates/hive-testkit/src/fake/claude/hooks.rs) | no reason given |
| `hive-testkit the_end_of_a_hook_of_the_shell_form_fails_where_pgrep_cannot_be_started` | unix | [crates/hive-testkit/src/fake/claude/played.rs](../../crates/hive-testkit/src/fake/claude/played.rs) | Where `pgrep` cannot be started, the fake cannot look for what the shell of a hook started, which may outlive the hook and take its answer: the end of the hook fails, and its line in the debug file says so and why, in the place of `cancelled`. The program runs with a path of programs that holds none; Windows ends a tree with `taskkill` of its system folder. |
| `hive-testkit the_guard_lets_go_of_the_group_once_the_end_of_hive_pty_has_ended_it` | unix | [crates/hive-testkit/tests/pty.rs](../../crates/hive-testkit/tests/pty.rs) | Holds what the end of the program does where its child leaves its group and holds the terminal, which differs between the two systems with signals. That no process of the group of the program is left is held by the tests of the end above, on every system. On Linux the terminal stays open while the child holds it, so `hive-pty` waits for the screen to the end of its bound and ends with 3, as the module doc says of such a process. The guard of the group, a child of `hive-pty`, is gone before `hive-pty` ends: it lets go of the group as soon as the end of `hive-pty` has ended it, and not at the end of `hive-pty`. macOS takes the terminal back from every process that holds it as the leader of its session ends, and the leader is the program. There the screen ends with the program, `hive-pty` waits for nothing and ends at once with the code of the program, and no screen is awaited while the guard could hold a group. |
| `hive-testkit the_status_line_in_the_shell_form_shows_its_readings_held_back_and_cancelled` | unix | [crates/hive-testkit/src/fake/claude/played.rs](../../crates/hive-testkit/src/fake/claude/played.rs) | The status line in the shell form, on Linux and macOS, where its cancel is not raced: what `hooks.rs` says the end of a tree does not hold is said of Windows alone. |
| `hive-vault a_file_is_its_owners_alone_and_one_that_others_may_read_is_refused` | unix | [crates/hive-vault/src/folder/tests.rs](../../crates/hive-vault/src/folder/tests.rs) | no reason given |
| `hive-vault a_file_that_another_user_owns_is_refused` | unix | [crates/hive-vault/src/folder/tests.rs](../../crates/hive-vault/src/folder/tests.rs) | no reason given |
| `hive-vault a_folder_that_another_may_change_is_refused` | unix | [crates/hive-vault/src/vault/tests.rs](../../crates/hive-vault/src/vault/tests.rs) | A folder of the vault, or its folder of grants, that the group or others may change is refused at the opening, and one that another user owns is refused by the rule. |
| `hive-vault a_key_file_that_another_user_may_read_is_refused_by_its_mode` | unix | [crates/hive-vault/src/backends/tests.rs](../../crates/hive-vault/src/backends/tests.rs) | no reason given |

## Lines of the checklists

Row `line`. Each line of kind `script` of the checklist of a block, by a line `Ledger: line:` in the files that hold it. This row lists and fails nothing.

| Block | Lines of kind script | Named by a line Ledger: | Not named |
|---|---|---|---|
| B01 | 2 | none | 2 |
| B02 | 3 | none | 3 |
| B03 | 2 | none | 2 |
| B04 | 2 | none | 2 |
| B05 | 2 | none | 2 |
| B06 | 3 | none | 3 |
| B07 | 1 | none | 1 |
| B08 | 2 | none | 2 |
| B09 | 3 | none | 3 |
| B10 | 5 | none | 5 |
| B11 | 4 | none | 4 |
| B12 | 4 | none | 4 |
| B13 | 3 | none | 3 |
| B14 | 4 | none | 4 |
| B15 | 3 | none | 3 |
| B16 | 2 | none | 2 |
| B17 | 3 | none | 3 |
| B18 | 3 | none | 3 |
| B19 | 2 | none | 2 |
| B20 | 2 | none | 2 |
| B21 | 2 | none | 2 |
| B22 | 2 | none | 2 |
| B23 | 3 | none | 3 |
| B24 | 2 | none | 2 |
| B25 | 2 | none | 2 |
| B26 | 2 | none | 2 |
| B27 | 3 | none | 3 |
| B28 | 4 | none | 4 |
| B29 | 3 | none | 3 |
| B30 | 4 | none | 4 |
| B31 | 3 | none | 3 |
| B32 | 3 | none | 3 |
| B33 | 3 | none | 3 |
| B34 | 3 | none | 3 |
| B35 | 4 | none | 4 |
| B36 | 3 | none | 3 |
| B37 | 3 | none | 3 |
| B38 | 2 | none | 2 |
| B39 | 2 | none | 2 |
| B40 | 2 | none | 2 |
| B41 | 3 | none | 3 |
| B42 | 3 | none | 3 |
| B43 | 4 | none | 4 |
| B44 | 3 | none | 3 |
| B45 | 4 | none | 4 |
| B46 | 3 | none | 3 |
| B47 | 4 | none | 4 |
| B48 | 3 | none | 3 |
| B49 | 3 | none | 3 |
| B50 | 2 | none | 2 |
| B51 | 2 | none | 2 |
| B52 | 1 | none | 1 |
| B53 | 3 | none | 3 |
| B54 | 4 | none | 4 |
| B55 | 3 | none | 3 |
| B56 | 2 | none | 2 |
| B57 | 2 | none | 2 |
| B58 | 2 | none | 2 |
| B59 | 3 | none | 3 |
| B60 | 3 | none | 3 |
| B61 | 3 | none | 3 |
| B63 | 4 | none | 4 |
| B64 | 3 | none | 3 |
| B65 | 3 | none | 3 |
| B66 | 3 | none | 3 |
| B67 | 3 | none | 3 |
| B68 | 1 | none | 1 |
