//! Generators of events: the data of every kind, and envelopes that fit a kind or break its rules.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use serde_json::Value;

use super::bounds::bounds_kinds;
use super::budget::budget_kinds;
use super::import::import_kinds;
use super::log::log_kinds;
use super::needs::needs_kinds;
use super::plan::plan_kinds;
use super::rule::rule_kinds;
use super::secret::secret_kinds;
use super::skill::skill_kinds;
use super::status::status_kinds;
use super::steer::steer_kinds;
use super::timer::timer_kinds;
use super::workspace::workspace_kinds;
use super::{
    account_ref, actor, agent_started, any_billing_fields, any_proposed_change_fields, body_ref,
    checker, count, dial, every, evidence, exit_status, external_id, finding, id, item, limit,
    money, name, placement, placement_decided, random_bytes, run_defined, run_ended, run_started,
    session_launched, session_reported, session_started, step_instance, timestamp, token_counts,
    visit, worker,
};
use crate::actor::Actor;
use crate::finding::{ProposalId, ProposedChange};
use crate::task::{ChecklistItemId, TaskId};

use crate::cost::{Billing, Count};
use crate::event::tool::ToolClass;
use crate::event::{
    Data, Depth, Event, EventFields, EventId, EventKey, Keying, Kind, KindName, ReadEvent,
    ReportKey, Source, Who, Why, account, agent, analysis, artifact, model_request, permission,
    route, schedule, session, task, template, tool, turn,
};
use crate::id::{AccountId, AgentId, LoopId, NodeId, RunId, SessionId, TurnId, WorkspaceId};
use crate::name::HarnessName;
use crate::needs::NeedsYouId;
use crate::spine::{AgentOutcome, TurnEndCause};
use crate::time::Duration;

/// A count of tokens in a context, as a harness reports one.
fn context() -> impl Strategy<Value = Option<Count>> {
    proptest::option::of((0..2_000_000_u64).prop_map(count))
}

/// One generator of the data of a kind, boxed, so that a union of fifty stays small on the stack,
/// with the stored name of the kind. The generators of each family's file make theirs with it.
pub(super) fn kind<K: Kind + Into<Data> + core::fmt::Debug + 'static>(
    strategy: impl Strategy<Value = K> + 'static,
) -> Generator {
    Generator {
        name: K::NAME,
        data: strategy.prop_map(Into::into).boxed(),
    }
}

/// The generator of the data of one kind, with the stored name of the kind. Its data keeps the
/// rules of its types, and its events are drawn by [`event_of`].
pub struct Generator {
    /// The stored name of the kind.
    pub name: &'static str,
    /// The data of the kind.
    pub data: BoxedStrategy<Data>,
}

/// Any id of an event, made or derived, as a report names the event it is about.
pub fn event_id() -> impl Strategy<Value = EventId> {
    prop_oneof![
        (timestamp(), random_bytes()).prop_map(|(at, random)| EventId::new(at, random)),
        (id(SessionId::new), external_id()).prop_map(|(session, harness_id)| {
            EventId::derived(&EventKey {
                session,
                kind: KindName::known("turn.started"),
                harness_id,
            })
        }),
    ]
}

/// The generators of the data of the families of the spine: agent, session, turn and placement.
fn spine_kinds() -> Vec<Generator> {
    let resumed = (
        proptest::option::of(every()),
        proptest::option::of(placement()),
    )
        .prop_map(|(rotation, placement)| session::Resumed {
            rotation,
            placement,
        });
    let compacted =
        (context(), context()).prop_map(|(context_before, context_after)| session::Compacted {
            context_before,
            context_after,
        });
    vec![
        kind(agent_started()),
        kind(agent_finished()),
        kind(session_started()),
        kind(session_launched()),
        kind(session_reported()),
        kind(
            (every(), proptest::option::of(external_id()))
                .prop_map(|(cause, harness_id)| session::Ended { cause, harness_id }),
        ),
        kind(compacted),
        kind(resumed),
        kind(
            (proptest::option::of(external_id()), super::body::body_ref())
                .prop_map(|(prompt, body)| session::Prompted { prompt, body }),
        ),
        kind(external_id().prop_map(|harness_id| session::PromptReached { harness_id })),
        kind(Just(session::Interrupted {})),
        kind(session_given()),
        kind(session_instructed()),
        kind(
            (name::<HarnessName>(), external_id()).prop_map(|(harness, harness_id)| session::Met {
                harness,
                harness_id,
            }),
        ),
        kind(
            (super::body::body_ref(), any::<bool>())
                .prop_map(|(body, complete)| session::HandedOff { body, complete }),
        ),
        kind(
            proptest::option::of(external_id()).prop_map(|harness_id| turn::Started { harness_id }),
        ),
        kind(turn_ended()),
        kind(event_id().prop_map(|about| turn::Reported {
            about,
            on: turn::ReportOn::Started {},
        })),
        kind(placement_decided()),
    ]
}

/// The end of an agent: now and then that of a worker of which nobody knows who stopped it, and never
/// that of a stopped worker that names its actor, which no writer makes.
fn agent_finished() -> impl Strategy<Value = agent::Finished> {
    prop_oneof![
        1 => worker().prop_map(agent::Finished::stopped_by_unknown),
        3 => (every(), proptest::option::of(worker()))
            .prop_map(|(outcome, worker)| {
                let worker = worker.filter(|_| outcome != AgentOutcome::Stopped);
                agent::Finished::of(outcome, worker)
            }),
    ]
}

/// The end of a turn: now and then one that says what goes on after it, each kind once and in its order.
fn turn_ended() -> impl Strategy<Value = turn::Ended> {
    let said = (
        proptest::collection::vec(every::<turn::BackgroundKind>(), 0..6),
        0..4_u64,
    )
        .prop_map(|(work, timed_prompts)| {
            turn::Ended::of(TurnEndCause::Finished {})
                .with(turn::GoesOn::counted(work, count(timed_prompts)))
        });
    prop_oneof![every().prop_map(turn::Ended::of), said]
}

/// The hash of a text of any characters.
pub fn text_hash() -> impl Strategy<Value = session::TextHash> {
    ".{0,12}".prop_map(|text| session::TextHash::of(&text))
}

/// Some accepted changes, each proposal once, with what the checkout of a session held: a report on a
/// start.
fn session_instructed() -> impl Strategy<Value = session::Instructed> {
    let stands = || {
        prop_oneof![
            Just(session::ChangeStands::Before),
            Just(session::ChangeStands::After),
            Just(session::ChangeStands::Neither),
        ]
    };
    let held = prop_oneof![
        (text_hash(), stands())
            .prop_map(|(hash, stands)| session::InstructionHeld::Text { hash, stands }),
        stands().prop_map(|stands| session::InstructionHeld::Absent { stands }),
        Just(session::InstructionHeld::Unread {}),
    ];
    let changes = proptest::collection::btree_map(id(ProposalId::new), held, 1..4);
    let changes = changes.prop_map(|changes| {
        let changes = changes.into_iter();
        changes
            .map(|(proposal, held)| session::InstructedChange { proposal, held })
            .collect()
    });
    (event_id(), changes).prop_map(|(about, changes)| session::Instructed {
        about,
        on: session::InstructedOn::Started { changes },
    })
}

/// What a session was given: a report on a start, with lists that name each thing once, or that
/// are absent.
fn session_given() -> impl Strategy<Value = session::Given> {
    let list = || {
        proptest::option::of(
            proptest::collection::btree_set(external_id(), 0..3)
                .prop_map(|set| set.into_iter().collect::<Vec<_>>()),
        )
    };
    (
        event_id(),
        list(),
        list(),
        list(),
        proptest::option::of(external_id()),
    )
        .prop_map(
            |(about, tools, servers, skills, permission_mode)| session::Given {
                about,
                on: session::GivenOn::Started {
                    tools,
                    servers,
                    skills,
                    permission_mode,
                },
            },
        )
}

/// Any tool class.
pub fn tool_class() -> impl Strategy<Value = ToolClass> {
    let plain = [
        ToolClass::Read,
        ToolClass::Write,
        ToolClass::Execute,
        ToolClass::Network,
        ToolClass::Browser,
        ToolClass::Delegate,
    ];
    prop_oneof![
        proptest::sample::select(plain.to_vec()),
        name().prop_map(ToolClass::Connector),
    ]
}

/// Any duration up to a day.
pub fn duration() -> impl Strategy<Value = Duration> {
    (0..86_400_000_u64).prop_map(|millis| Duration::from_millis(millis).unwrap())
}

/// The generators of the data of the families of the work in a turn: tool and permission.
fn work_kinds() -> Vec<Generator> {
    let harness_id = || proptest::option::of(external_id());
    let class = || proptest::option::of(tool_class());
    let finished =
        (harness_id(), external_id(), every()).prop_map(|(harness_id, tool, outcome)| {
            tool::Finished {
                harness_id,
                tool,
                outcome,
            }
        });
    let tool_reported = (
        event_id(),
        proptest::option::of(any::<u32>().prop_map(|size| count(u64::from(size)))),
        proptest::option::of(duration()),
    )
        .prop_map(|(about, result_size, duration)| tool::Reported {
            about,
            on: tool::ReportOn::Finished {
                result_size,
                duration,
            },
        });
    let permission_on = prop_oneof![
        proptest::option::of(body_ref())
            .prop_map(|asked| permission::ReportOn::Requested { asked }),
        proptest::option::of(external_id())
            .prop_map(|scope| permission::ReportOn::Decided { scope }),
    ];
    let permission_reported =
        (event_id(), permission_on).prop_map(|(about, on)| permission::Reported { about, on });
    vec![
        kind(
            (harness_id(), external_id(), class()).prop_map(|(harness_id, tool, class)| {
                tool::Called {
                    harness_id,
                    tool,
                    class,
                }
            }),
        ),
        kind(finished),
        kind(tool_reported),
        kind(
            (harness_id(), external_id(), class()).prop_map(|(harness_id, tool, class)| {
                permission::Requested {
                    harness_id,
                    tool,
                    class,
                }
            }),
        ),
        kind(
            (harness_id(), external_id(), every()).prop_map(|(harness_id, tool, verdict)| {
                permission::Decided {
                    harness_id,
                    tool,
                    verdict,
                }
            }),
        ),
        kind(permission_reported),
        kind(external_id().prop_map(|mode| permission::ModeSet { mode })),
    ]
}

/// The data of any `route.checked`, which may name no part.
pub fn route_checked() -> impl Strategy<Value = route::Checked> {
    let part = (every(), name(), every(), proptest::option::of(duration())).prop_map(
        |(kind, name, answer, round_trip)| route::RoutePart {
            kind,
            name,
            answer,
            round_trip,
        },
    );
    (
        name(),
        name(),
        proptest::collection::vec(part, 0..4),
        duration(),
    )
        .prop_map(|(landscape, to, parts, took)| route::Checked {
            landscape,
            to,
            parts,
            took,
        })
}

/// The data of any `schedule.fired`, which names the conditions that did not hold, one to three in
/// their order, exactly when it was deferred or held.
pub fn schedule_fired() -> impl Strategy<Value = schedule::Fired> {
    use schedule::{FiringCondition, FiringOutcome};
    let conditions = vec![
        FiringCondition::Node,
        FiringCondition::Account,
        FiringCondition::Budget,
    ];
    (
        timestamp(),
        every(),
        proptest::sample::subsequence(conditions, 1..=3),
    )
        .prop_map(|(due, outcome, unmet)| {
            let waits = matches!(outcome, FiringOutcome::Deferred | FiringOutcome::Held);
            schedule::Fired {
                due,
                outcome,
                unmet: if waits { unmet } else { Vec::new() },
            }
        })
}

/// The generators of the data of the row of schedule, loop and workflow, and of the route.
fn rest_kinds() -> Vec<Generator> {
    let step = (name(), every(), visit(), item()).prop_map(|(step, kind, visit, item)| {
        schedule::StepStarted {
            step,
            kind,
            visit,
            item,
        }
    });
    vec![kind(schedule_fired()), kind(step), kind(route_checked())]
}

/// A billing that keeps its rules, whose uses are now and then not reported, so that a completed
/// request is drawn in each version that this build writes.
fn billing() -> impl Strategy<Value = Billing> {
    let reported = any_billing_fields().prop_filter_map("a billing breaks a rule", |fields| {
        Billing::new(fields).ok()
    });
    (reported, proptest::bool::weighted(0.25)).prop_map(|(billing, unreported)| {
        if unreported {
            billing.with_uses_unreported()
        } else {
            billing
        }
    })
}

/// The generators of the data of the model request family. A retry is attempt 2 or later, and a
/// fallback moves to another model.
fn request_kinds() -> Vec<Generator> {
    let harness_id = || proptest::option::of(external_id());
    let maybe = || proptest::option::of(dial());
    let completed = (harness_id(), dial(), token_counts(), billing()).prop_map(
        |(harness_id, model, tokens, billing)| model_request::Completed {
            harness_id,
            model,
            tokens,
            billing,
        },
    );
    let failed = (harness_id(), external_id())
        .prop_map(|(harness_id, error)| model_request::Failed { harness_id, error });
    let retried =
        (harness_id(), 2..10_u32).prop_map(|(harness_id, attempt)| model_request::Retried {
            harness_id,
            attempt: model_request::Attempt::new(attempt).unwrap(),
        });
    let refused = external_id().prop_map(|harness_id| model_request::Refused { harness_id });
    let fell_back = (harness_id(), dial(), dial())
        .prop_filter("a fallback moves to another model", |(_, from, to)| {
            from != to
        })
        .prop_map(|(harness_id, from, to)| model_request::FellBack {
            harness_id,
            from,
            to,
        });
    let on_completed = (
        maybe(),
        maybe(),
        proptest::option::of(duration()),
        proptest::option::of(duration()),
        proptest::option::of(duration()),
        proptest::option::of(money()),
    )
        .prop_map(
            |(asked, effort, first_token, duration, thinking, harness_cost)| {
                model_request::ReportOn::Completed {
                    asked,
                    effort,
                    first_token,
                    duration,
                    thinking,
                    harness_cost,
                }
            },
        );
    let on = prop_oneof![
        on_completed,
        (maybe(), proptest::option::of(100..600_u16)).prop_map(|(asked, status)| {
            model_request::ReportOn::Failed {
                asked,
                status: status.map(|code| model_request::Status::new(code).unwrap()),
            }
        }),
        proptest::option::of(duration())
            .prop_map(|waited| model_request::ReportOn::Retried { waited }),
        proptest::option::of(external_id())
            .prop_map(|cause| model_request::ReportOn::FellBack { cause }),
    ];
    let reported = (event_id(), on).prop_map(|(about, on)| model_request::Reported { about, on });
    vec![
        kind(completed),
        kind(failed),
        kind(retried),
        kind(refused),
        kind(fell_back),
        kind(reported),
    ]
}

/// The generators of the data of the task family. A checklist names each item once, and a
/// failed script did not pass.
fn task_kinds() -> Vec<Generator> {
    let once = |list: &Vec<crate::task::ChecklistItemSpec>| {
        let mut ids = std::collections::BTreeSet::new();
        list.iter().all(|item| ids.insert(item.id))
    };
    let spec = || {
        (id(ChecklistItemId::new), body_ref(), checker())
            .prop_map(|(id, text, by)| crate::task::ChecklistItemSpec { id, text, by })
    };
    let list = move || proptest::collection::vec(spec(), 0..3).prop_filter("an item twice", once);
    // A task that Hive keeps, with its title, and now and then one mirrored from a harness's own
    // list, by the harness's id of it, with a title or none. A task with neither is drawn as well,
    // and breaks a rule. A harness numbers the tasks of its list, so the id is a whole number.
    let numbered = (1..10_000_u32).prop_map(|n| {
        crate::id::ExternalId::try_from(n.to_string()).expect("a number is an external id")
    });
    let created = (
        (
            id(TaskId::new),
            proptest::option::weighted(0.8, body_ref()),
            proptest::option::of(body_ref()),
        ),
        (
            proptest::option::of(id(AgentId::new)),
            list(),
            proptest::option::of(external_id()),
            proptest::option::weighted(0.3, numbered),
        ),
    )
        .prop_map(
            |((id, title, description), (owner, checklist, ticket, harness_id))| task::Created {
                id,
                title,
                description,
                owner,
                checklist,
                ticket,
                harness_id,
            },
        );
    let updated = (
        id(TaskId::new),
        every(),
        proptest::option::of(id(AgentId::new)),
        proptest::option::of(list()),
    )
        .prop_map(|(task, status, owner, checklist)| task::Updated {
            task,
            status,
            owner,
            checklist,
        });
    let checked = (id(TaskId::new), id(ChecklistItemId::new), evidence()).prop_map(
        |(task, item, evidence)| task::ItemChecked {
            task,
            item,
            evidence,
        },
    );
    let failed = (
        id(TaskId::new),
        id(ChecklistItemId::new),
        exit_status().prop_filter("a script that passed", |exit| !exit.passed()),
        duration(),
        proptest::option::of(body_ref()),
    )
        .prop_map(|(task, item, exit, took, output)| task::CheckFailed {
            task,
            item,
            exit,
            took,
            output,
        });
    let retitled =
        (id(TaskId::new), body_ref()).prop_map(|(task, title)| task::Retitled { task, title });
    let unchecked = (id(TaskId::new), id(ChecklistItemId::new), event_id())
        .prop_map(|(task, item, tick)| task::ItemUnchecked { task, item, tick });
    vec![
        kind(created),
        kind(updated),
        kind(checked),
        kind(failed),
        kind(retitled),
        kind(unchecked),
    ]
}

/// The generators of the data of the analysis family. A rejection has no commit, and a workspace
/// comes only with a commit.
fn analysis_kinds() -> Vec<Generator> {
    let made = any_proposed_change_fields().prop_filter_map("a proposal breaks a rule", |fields| {
        ProposedChange::new(fields).ok()
    });
    let decided = (
        id(ProposalId::new),
        every(),
        proptest::option::of(external_id()),
        proptest::option::of(id(WorkspaceId::new)),
    )
        .prop_map(
            |(proposal, verdict, commit, workspace)| analysis::ProposalDecided {
                proposal,
                verdict,
                workspace: commit.as_ref().and(workspace),
                commit,
            },
        )
        .prop_filter("a rejection with a commit", |decided| {
            decided.verdict != crate::finding::ProposalVerdict::Rejected || decided.commit.is_none()
        });
    vec![kind(finding()), kind(made), kind(decided)]
}

/// Any outputs of a step or of a use of a template: none to two, sorted by name, each name once.
fn outputs() -> impl Strategy<Value = Vec<schedule::Output>> {
    let output = (name(), body_ref()).prop_map(|(name, body)| schedule::Output { name, body });
    proptest::collection::vec(output, 0..3).prop_map(|mut outputs| {
        outputs.sort_by(|a, b| a.name.cmp(&b.name));
        outputs.dedup_by(|a, b| a.name == b.name);
        outputs
    })
}

/// Any check of the condition of a loop, of each kind, a script's half of the time, so that its
/// exit is often at either edge of a code.
pub fn condition_check() -> impl Strategy<Value = schedule::ConditionCheck> {
    use schedule::ConditionCheck;
    prop_oneof![
        3 => (
            exit_status(),
            duration(),
            proptest::option::of(body_ref())
        )
            .prop_map(|(exit, took, output)| ConditionCheck::Script { exit, took, output }),
        1 => id(TaskId::new).prop_map(|task| ConditionCheck::Checklist { task }),
        1 => (id(AgentId::new), body_ref())
            .prop_map(|(agent, review)| ConditionCheck::Verifier { agent, review }),
        1 => id(NeedsYouId::new).prop_map(|item| ConditionCheck::Person { item }),
    ]
}

/// Any place where a template acted: a point, or a step instance of a run's workflow.
pub fn template_position() -> impl Strategy<Value = template::Position> {
    let point = "[a-z][a-z0-9_]{0,12}\\.[a-z][a-z0-9_]{0,12}"
        .prop_map(|point| template::Point::try_from(point).unwrap());
    prop_oneof![
        point.prop_map(|point| template::Position::Point { point }),
        step_instance().prop_map(|step| template::Position::Step { step }),
    ]
}

/// The data of any `template.ran`. Only the agent rung names an agent, and only an answered use
/// at a point gives outputs.
pub fn template_ran() -> impl Strategy<Value = template::Ran> {
    let version = (1..40_u32).prop_map(|n| serde_json::from_value(n.to_string().into()).unwrap());
    (
        (name(), version, template_position(), every()),
        (
            every(),
            proptest::option::of(id(AgentId::new)),
            outputs(),
            duration(),
        ),
    )
        .prop_map(
            |((template, version, at, outcome), (rung, agent, outputs, took))| {
                let gives = outcome == template::UseOutcome::Answered
                    && matches!(at, template::Position::Point { .. });
                template::Ran {
                    template,
                    version,
                    at,
                    outcome,
                    rung,
                    agent: if rung == template::Rung::Agent {
                        agent
                    } else {
                        None
                    },
                    outputs: if gives { outputs } else { Vec::new() },
                    took,
                }
            },
        )
}

/// The generators of the data of the loop and step ends and of the template. A step's end and an
/// iteration fit their exit, an end names an output only for a script and an answer only for a
/// gate that was not stopped, and an iteration names its going of the loop.
fn loop_kinds() -> Vec<Generator> {
    let finished = (
        (name(), every(), visit(), item(), every()),
        (
            proptest::option::of(exit_status()),
            proptest::option::of(body_ref()),
            proptest::option::of(id(NeedsYouId::new)),
            outputs(),
        ),
    )
        .prop_map(
            |((step, kind, visit, item, outcome), (exit, output, answered, outputs))| {
                schedule::StepFinished {
                    step,
                    kind,
                    visit,
                    item,
                    outcome,
                    exit,
                    output,
                    answered,
                    outputs,
                }
            },
        )
        .prop_filter("an end that does not fit its kind", |end| {
            let script = end.kind == schedule::WorkflowStepKind::Script;
            let passed = end.outcome == schedule::StepOutcome::Passed;
            end.exit
                .is_none_or(|exit| script && exit.passed() == passed)
                && (end.output.is_none() || script)
                && (end.answered.is_none()
                    || (end.kind == schedule::WorkflowStepKind::Gate
                        && end.outcome != schedule::StepOutcome::Stopped))
        });
    let iteration = (
        (id(LoopId::new), 1..20_u32, every(), condition_check()),
        (
            proptest::option::of(body_ref()),
            proptest::option::of(every()),
        ),
    )
        .prop_map(|((going, number, condition, checked), (diff, stopped))| {
            // A script decides the condition by its exit, and a condition that held stops the
            // loop by no stop rule.
            let condition = match checked {
                schedule::ConditionCheck::Script { exit, .. } if exit.passed() => {
                    schedule::ConditionResult::Held
                }
                schedule::ConditionCheck::Script { .. } => schedule::ConditionResult::NotHeld,
                _ => condition,
            };
            let held = condition == schedule::ConditionResult::Held;
            schedule::Iteration {
                r#loop: going,
                number: number.try_into().unwrap(),
                condition,
                checked,
                diff,
                stopped: if held { None } else { stopped },
            }
        });
    let confirmed = body_ref().prop_map(|templates| template::Confirmed { templates });
    vec![
        kind(finished),
        kind(iteration),
        kind(template_ran()),
        kind(confirmed),
    ]
}

/// The generators of the data of a message between agents and of an artifact. An artifact says
/// where it is or holds a body, and names its tasks once each, in order.
fn last_kinds() -> Vec<Generator> {
    let message = (id(AgentId::new), every(), proptest::option::of(body_ref()))
        .prop_map(|(to, message, body)| agent::MessageSent { to, message, body });
    let path = "[a-z0-9_]{1,8}(/[a-z0-9_.-]{0,6}[a-z0-9_]){0,3}"
        .prop_map(|path| artifact::WorkspacePath::try_from(path).unwrap());
    let artifact_kind = prop_oneof![
        (external_id(), proptest::option::of(id(WorkspaceId::new)))
            .prop_map(|(at, workspace)| artifact::ArtifactKind::Commit { at, workspace }),
        (external_id(), proptest::option::of(id(WorkspaceId::new)))
            .prop_map(|(at, workspace)| artifact::ArtifactKind::PullRequest { at, workspace }),
        proptest::option::of((id(WorkspaceId::new), path)).prop_map(|place| {
            let (workspace, path) = place.unzip();
            artifact::ArtifactKind::File { workspace, path }
        }),
        (name(), proptest::option::of(external_id()))
            .prop_map(|(name, at)| artifact::ArtifactKind::Reported { name, at }),
    ];
    let tasks = proptest::collection::btree_set(id(TaskId::new), 0..3)
        .prop_map(|tasks| tasks.into_iter().collect());
    let produced = (artifact_kind, proptest::option::of(body_ref()), tasks)
        .prop_map(|(kind, body, tasks)| artifact::Produced { kind, body, tasks })
        .prop_filter(
            "an artifact that says not where it is",
            |produced| match &produced.kind {
                artifact::ArtifactKind::Commit { .. }
                | artifact::ArtifactKind::PullRequest { .. } => true,
                artifact::ArtifactKind::File { path, .. } => {
                    path.is_some() || produced.body.is_some()
                }
                artifact::ArtifactKind::Reported { at, .. } => {
                    at.is_some() || produced.body.is_some()
                }
            },
        );
    vec![kind(message), kind(produced)]
}

/// The data of any kind of [`Data::KINDS`], each kind as likely as the next. The data keeps the
/// rules of its types, and may break a rule of its kind where the generator of the kind says so;
/// [`event_of`] keeps only the events that keep every rule.
pub fn data() -> BoxedStrategy<Data> {
    let kinds = generators().into_iter().map(|generator| generator.data);
    proptest::strategy::Union::new(kinds).boxed()
}

/// One event of each kind, in the order of [`Data::KINDS`], the same on every run: the one place
/// that lists every kind with a value that a test can write out.
///
/// Each is drawn from the generator of its kind by a runner of its own, seeded by the stored name
/// of the kind, so an example changes only where the generator of its own kind changes, and never
/// because a kind was added or moved in the list.
pub fn examples() -> Vec<Event> {
    let mut examples: Vec<(usize, Event)> = generators()
        .into_iter()
        .map(|generator| {
            let place = Data::KINDS.iter().position(|name| *name == generator.name);
            let event = event_of(generator.data)
                .new_tree(&mut runner_of(generator.name))
                .expect("every kind has an event that keeps every rule")
                .current();
            (place.expect("a generator of a kind in the list"), event)
        })
        .collect();
    examples.sort_by_key(|(place, _)| *place);
    examples.into_iter().map(|(_, event)| event).collect()
}

/// A runner seeded by a name: the FNV-1a hash of its bytes, with every other setting of
/// [`config`](super::config).
pub fn runner_of(name: &str) -> TestRunner {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    TestRunner::new(Config {
        rng_seed: RngSeed::Fixed(seed),
        ..super::config()
    })
}

/// The generators of the data of every kind of [`Data::KINDS`], one each, by the stored name of
/// the kind, in an order of their families. A test that wants every kind in its run draws from each
/// with [`event_of`] and a runner of its own, [`runner_of`] the name.
pub fn generators() -> Vec<Generator> {
    let mut kinds = vec![kind(run_started()), kind(run_ended()), kind(run_defined())];
    kinds.extend(spine_kinds());
    kinds.extend(work_kinds());
    kinds.extend(rest_kinds());
    kinds.extend(request_kinds());
    kinds.push(kind(limit()));
    // A profile moves from one account to another, signed out being one of them.
    let profile = (
        name(),
        proptest::option::of(account_ref()),
        proptest::option::of(account_ref()),
    )
        .prop_filter("a profile that keeps its account", |(_, was, account)| {
            was != account
        })
        .prop_map(|(harness, was, account)| account::ProfileChanged {
            harness,
            was,
            account,
        });
    kinds.push(kind(profile));
    // Only a skip has an end, and a new order is another order of the same accounts.
    let skip = (
        id(AccountId::new),
        proptest::option::of(proptest::option::of(timestamp())),
    )
        .prop_map(|(account, skip)| account::SkipSet {
            account,
            skipped: skip.is_some(),
            until: skip.flatten(),
        });
    kinds.push(kind(skip));
    let order = proptest::collection::btree_set(id(AccountId::new), 2..=4)
        .prop_map(|accounts| accounts.into_iter().collect::<Vec<_>>())
        .prop_flat_map(|before| (Just(before.clone()).prop_shuffle(), Just(before)))
        .prop_filter("an order that is the one before", |(order, before)| {
            order != before
        })
        .prop_map(|(order, before)| account::Reordered { order, before });
    kinds.push(kind(order));
    kinds.extend(secret_kinds());
    kinds.extend(rule_kinds());
    kinds.extend(bounds_kinds());
    kinds.extend(needs_kinds());
    kinds.extend(task_kinds());
    kinds.extend(plan_kinds());
    kinds.extend(analysis_kinds());
    kinds.extend(loop_kinds());
    kinds.extend(last_kinds());
    kinds.extend(workspace_kinds());
    kinds.extend(status_kinds());
    kinds.extend(skill_kinds());
    kinds.extend(import_kinds());
    kinds.extend(timer_kinds());
    kinds.extend(budget_kinds());
    kinds.extend(steer_kinds());
    kinds.extend(log_kinds());
    kinds
}

/// The kinds keyed by their occurrence that Hive writes as well, for what it did itself, with no
/// id of a harness and a made id: the start and the end of an agent that it started, and an end of
/// a session that it caused.
pub const ALSO_HIVE: [&str; 3] = ["agent.started", "agent.finished", "session.ended"];

/// The kinds that only Hive writes, by their stored names, as their doc comments and the pages
/// say: the one place that names them. Such a kind has no key, but for [`HIVE_KEYED`] and for Hive's
/// report of the accepted changes that a session started with, and its events name the source `hive`.
/// This is no check on a source when an event is made, since a source is an open name: the
/// record of a workspace, the progress of an import, the events of a timer, the record of the
/// definitions of a run, that report of the accepted changes, the confirmation and the lapse of
/// standing rules, the confirmation of the templates, the turn of the setting steer, the yes to lost
/// events, and the bounds of a run with what they do to its workers alone hold their source in their
/// own checks.
pub const ONLY_HIVE: [&str; 68] = [
    "session.instructed",
    "session.launched",
    "placement.decided",
    "schedule.fired",
    "workflow.step_started",
    "route.checked",
    "secret.used",
    "secret.denied",
    "secret.caught",
    "secret.exposed",
    "rule.decided",
    "secret.stored",
    "secret.rotated",
    "secret.scoped",
    "secret.removed",
    "needs_you.answered",
    "needs_you.expired",
    "needs_you.withdrawn",
    "needs_you.deferred",
    "task.check_failed",
    "plan.matched",
    "plan.checked",
    "plan.question_asked",
    "plan.question_answered",
    "plan.approved",
    "plan.rejected",
    "analysis.finding_recorded",
    "analysis.proposal_made",
    "analysis.proposal_decided",
    "loop.iteration",
    "workflow.step_finished",
    "template.ran",
    "agent.message_sent",
    "artifact.produced",
    "workspace.recorded",
    "import.progressed",
    "timer.set",
    "timer.fired",
    "timer.cancelled",
    "session.prompted",
    "session.interrupted",
    "run.defined",
    "session.met",
    "session.handed_off",
    "budget.set",
    "budget.reached",
    "budget.refused",
    "needs_you.rules_confirmed",
    "needs_you.rules_lapsed",
    "steer.switched",
    "secret.passed",
    "secret.allowed",
    "task.retitled",
    "task.item_unchecked",
    "template.confirmed",
    "secret.searched",
    "secret.allowance_ended",
    "secret.file_allowed",
    "log.loss_accepted",
    "run.bounded",
    "run.paused",
    "run.resumed",
    "run.stopping",
    "agent.worker_allowed",
    "agent.worker_refused",
    "agent.worker_messaged",
    "agent.review_started",
    "agent.review_finished",
];

/// The kinds of [`ONLY_HIVE`] that are keyed by their occurrence: a call of a harness that Hive let
/// through. The call is the harness's and has its id, and the answer is Hive's.
pub const HIVE_KEYED: [&str; 2] = ["agent.worker_allowed", "agent.worker_messaged"];

/// The named sources of a harness: every named source but Hive.
pub const HARNESS_SOURCES: [Source; 5] = [
    Source::LaunchStream,
    Source::Hook,
    Source::Telemetry,
    Source::StatusLine,
    Source::TranscriptImport,
];

/// Who may write a kind, by which its source is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writer {
    /// Hive alone.
    Hive,
    /// A source of a harness, never Hive: a kind keyed by its occurrence, and a source's report.
    Harness,
    /// Any source.
    Any,
}

impl Writer {
    /// Who may write the kind of this data: any source for a kind with no key, and for one of
    /// [`ALSO_HIVE`] that names no id of a harness.
    pub fn of(data: &Data) -> Self {
        if ONLY_HIVE.contains(&data.name()) {
            Self::Hive
        } else if data.keying() == Keying::Unkeyed
            || (ALSO_HIVE.contains(&data.name()) && data.key().is_none())
        {
            Self::Any
        } else {
            Self::Harness
        }
    }

    /// Whether a source may write the kind.
    pub fn admits(self, source: &Source) -> bool {
        match self {
            Self::Hive => *source == Source::Hive,
            Self::Harness => *source != Source::Hive,
            Self::Any => true,
        }
    }
}

/// Any source: one that this build names, or now and then one that a later build may name.
pub fn source() -> impl Strategy<Value = Source> {
    let named = [
        "launch_stream",
        "hook",
        "telemetry",
        "status_line",
        "transcript_import",
        "hive",
    ];
    prop_oneof![
        8 => proptest::sample::select(named.to_vec()).prop_map(str::to_owned),
        1 => "[a-z][a-z0-9_]{0,20}",
    ]
    .prop_map(|name| Source::try_from(name).unwrap())
}

/// The ids of the tree, the actor and the rest of an envelope, from which [`fields`] picks.
type Parts = (
    (RunId, AgentId, SessionId, TurnId),
    (crate::time::Timestamp, NodeId, [u8; 10]),
    Option<Actor>,
    usize,
);

fn parts() -> impl Strategy<Value = Parts> {
    let ids = (
        id(RunId::new),
        id(AgentId::new),
        id(SessionId::new),
        id(TurnId::new),
    );
    (
        ids,
        (timestamp(), id(NodeId::new), random_bytes()),
        proptest::option::of(actor()),
        0..5_usize,
    )
}

/// The fields of an event of this data. The source is one that may write the kind ([`Writer`]):
/// Hive for a kind that only Hive writes, and a source of a harness in the place of a drawn Hive
/// for a keyed kind and a report. Where `fit` holds, the ids reach the kind's depth, the actor is
/// there exactly when the kind admits one, an agent that acts is now and then the envelope's own
/// or the parent of an agent that starts, and the id is derived as the kind's keying says: from
/// the key where the data names one, and from the event a report is about. A task mirrored from a
/// harness's own list sits in a session then, under the id derived from it. Otherwise each of them
/// is left as drawn, so the fields often break a rule.
fn fields(data: Data, source: Source, parts: Parts, fit: bool) -> EventFields {
    let ((run, agent, session, turn), (at, node, random), mut actor, drawn) = parts;
    let source = match Writer::of(&data) {
        Writer::Hive => Source::Hive,
        Writer::Harness if source == Source::Hive => {
            HARNESS_SOURCES[usize::from(random[2]) % HARNESS_SOURCES.len()].clone()
        }
        Writer::Harness | Writer::Any => source,
    };
    let depth = if fit {
        let (mut least, most) = data.depth();
        if let Data::TaskCreated(task::Created {
            harness_id: Some(_),
            ..
        }) = &data
        {
            least = Depth::Session;
        }
        let span = most as usize - least as usize + 1;
        least as usize + drawn % span
    } else {
        drawn
    };
    if fit {
        match data.who() {
            Who::Needed if actor.is_none() => actor = Some(Actor::Agent { agent }),
            Who::Absent => actor = None,
            _ => {}
        }
        // A drawn agent is never the envelope's own, nor the parent that started an agent, so an
        // agent that acts is made one of them now and then, by a byte that is drawn already.
        if let Some(Actor::Agent { agent: by }) = &mut actor {
            match random[3] % 3 {
                0 => *by = agent,
                1 => {
                    if let Data::AgentStarted(started) = &data
                        && let Some(parent) = started.parent
                    {
                        *by = parent;
                    }
                }
                _ => {}
            }
        }
    }
    let mut event = EventFields {
        id: EventId::new(at, random),
        at,
        node,
        source,
        run: (depth >= Depth::Run as usize).then_some(run),
        agent: (depth >= Depth::Agent as usize).then_some(agent),
        session: (depth >= Depth::Session as usize).then_some(session),
        turn: (depth >= Depth::Turn as usize).then_some(turn),
        actor,
        data,
    };
    if fit
        && let Data::SessionStarted(start) = &event.data
        && let Some(harness_id) = &start.harness_id
    {
        let node = (random[1] % 2 == 0).then_some(node);
        event.session = Some(SessionId::derived(&start.harness, node, harness_id));
    }
    // A session that Hive met is the one derived from its harness and the harness's id.
    if fit && let Data::SessionMet(met) = &event.data {
        let node = (random[1] % 2 == 0).then_some(node);
        event.session = Some(SessionId::derived(&met.harness, node, &met.harness_id));
    }
    // The start or the end of a worker is about the agent derived from it.
    if fit
        && let Data::AgentStarted(agent::Started {
            worker: Some(worker),
            ..
        })
        | Data::AgentFinished(agent::Finished {
            worker: Some(worker),
            ..
        }) = &event.data
    {
        event.agent = Some(AgentId::worker(worker.session, &worker.harness_id));
    }
    // A mirrored task has the id derived from its session and the harness's id of it.
    if fit
        && let Some(session) = event.session
        && let Data::TaskCreated(task::Created {
            id,
            harness_id: Some(harness_id),
            ..
        }) = &mut event.data
    {
        *id = TaskId::derived(session, harness_id);
    }
    if fit || random[0] % 2 == 0 {
        derive_id(&mut event);
    }
    event
}

/// Gives the event the id that its kind's keying derives, where it derives one.
fn derive_id(event: &mut EventFields) {
    let kind = KindName::known(event.data.name());
    match event.data.keying() {
        Keying::Unkeyed => {}
        Keying::Occurrence => {
            if let Some(key) = event.key() {
                event.id = EventId::derived(&key);
            }
        }
        Keying::Report => {
            if let Some(about) = event.data.about() {
                event.id = EventId::reported(&ReportKey {
                    about,
                    kind,
                    source: event.source.clone(),
                });
            }
        }
    }
}

/// The fields of an event of any kind, which often break a rule of the envelope or of the kind:
/// the ids of the tree at any depth, an actor or none whatever the kind says, and now and then an
/// id that the kind's keying does not give. [`Event::new`] refuses such fields.
pub fn any_event_fields() -> impl Strategy<Value = EventFields> {
    (data(), source(), parts()).prop_map(|(data, source, parts)| fields(data, source, parts, false))
}

/// Any event of the kinds of this generator of data, which keeps every rule: [`Event::new`] takes
/// its fields. Its ids reach the depth of its kind, it names an actor exactly where the kind
/// admits one, its id is the one that the kind's keying gives, and its source is one that may
/// write the kind ([`Writer`]). Data that breaks a rule of its kind is drawn again.
pub fn event_of(data: impl Strategy<Value = Data>) -> impl Strategy<Value = Event> {
    (data, source(), parts()).prop_filter_map("a rule of the kind", |(data, source, parts)| {
        Event::new(fields(data, source, parts, true)).ok()
    })
}

/// The text of an event of the kinds of this generator of data that keeps every rule
/// ([`event_of`]), changed in one place of its data, so that it often breaks a rule of its kind,
/// which the generators of the kinds keep. The place is any value inside the data, and the change
/// one that fits the value: a number set to 0, 1, 2 or 1000; a list with its first item twice, its
/// items in the other order, only its first item, or none; a text set to another text of the
/// object or the list it sits in, or to an id of the envelope; or any value set to `null` or to the
/// value of the same place in other data of the kind. Where the changed text still reads, its id
/// is made again and derived as the kind's keying says from what the text now holds, so that
/// [`Event::new`] holds it to the rules that only a writer holds and not to the id of the text
/// before the change. A reader keeps the text unread where it breaks a rule that reading holds.
pub fn changed_text(data: impl Strategy<Value = Data> + Clone) -> impl Strategy<Value = String> {
    let events = (event_of(data.clone()), data);
    (events, any::<u32>(), any::<u32>(), random_bytes()).prop_map(
        |((event, other), place, change, random)| {
            let mut text = serde_json::to_value(&event).expect("an event is written as JSON");
            let other = serde_json::to_value(&other).expect("data is written as JSON");
            let mut places = Vec::new();
            pointers(&text["data"], String::new(), &mut places);
            if let Some(at) = places.get(place as usize % places.len().max(1)) {
                let ids: Vec<Value> = ["run", "agent", "session", "turn"]
                    .iter()
                    .map(|name| text[*name].clone())
                    .filter(|id| !id.is_null())
                    .collect();
                let data = &mut text["data"];
                let value = changed(data, at, &other, &ids, change);
                *data.pointer_mut(at).expect("a place of the data") = value;
            }
            let text = text.to_string();
            match text.parse::<ReadEvent>() {
                Ok(ReadEvent::Read(event)) => {
                    let mut fields = event.into_fields();
                    fields.id = EventId::new(fields.at, random);
                    derive_id(&mut fields);
                    serde_json::to_string(&fields).expect("fields are written as JSON")
                }
                _ => text,
            }
        },
    )
}

/// Every place inside a value, by its JSON pointer, the value itself left out.
fn pointers(value: &Value, at: String, places: &mut Vec<String>) {
    let inner: Vec<(String, &Value)> = match value {
        Value::Object(fields) => fields
            .iter()
            .map(|(name, inner)| (format!("{at}/{name}"), inner))
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, inner)| (format!("{at}/{index}"), inner))
            .collect(),
        _ => Vec::new(),
    };
    for (place, inner) in inner {
        places.push(place.clone());
        pointers(inner, place, places);
    }
}

/// The value of a place of the data after one change of [`changed_text`], chosen by `change`.
fn changed(data: &Value, at: &str, other: &Value, ids: &[Value], change: u32) -> Value {
    let value = data.pointer(at).expect("a place of the data").clone();
    let changes: &[u8] = match value {
        Value::Number(_) => &[0, 1, 2, 3, 8, 9],
        Value::Array(_) => &[4, 5, 6, 7, 8, 9],
        Value::String(_) => &[10, 11, 8, 9],
        _ => &[8, 9],
    };
    match (changes[change as usize % changes.len()], value) {
        (0, _) => Value::from(0),
        (1, _) => Value::from(1),
        (2, _) => Value::from(2),
        (3, _) => Value::from(1000),
        (4, Value::Array(mut items)) if !items.is_empty() => {
            items.insert(0, items[0].clone());
            Value::Array(items)
        }
        (5, Value::Array(mut items)) => {
            items.reverse();
            Value::Array(items)
        }
        (6, Value::Array(mut items)) => {
            items.truncate(1);
            Value::Array(items)
        }
        (7, _) => Value::Array(Vec::new()),
        (8, _) => Value::Null,
        (9, _) => other.pointer(at).cloned().unwrap_or(Value::Null),
        (10, Value::String(text)) => {
            let which = (change / 8) as usize;
            let (parent, _) = at.rsplit_once('/').expect("a place inside the data");
            let parent = data.pointer(parent).expect("the object or list of a place");
            let texts: Vec<&Value> = match parent {
                Value::Object(fields) => fields.values().filter(|text| text.is_string()).collect(),
                Value::Array(items) => items.iter().filter(|text| text.is_string()).collect(),
                _ => Vec::new(),
            };
            texts
                .get(which % texts.len().max(1))
                .map_or(Value::String(text), |text| (*text).clone())
        }
        (11, Value::String(_)) if !ids.is_empty() => ids[(change / 8) as usize % ids.len()].clone(),
        (_, value) => value,
    }
}

/// The text of an event that a reader keeps unread, with the part that keeps it unread: an event
/// of any kind that keeps every rule ([`event_of`] over [`data`]), changed in one place. Its kind is
/// renamed to one that this build does not know, in a family `later_...` that no kind of this
/// build has ([`Why::Kind`]); or its version is raised past the latest version of its kind, which
/// is not always the version that the event is written in ([`Why::Version`]); or its data gains a
/// field `later_...` that the kind does not know ([`Why::Data`]). The text is compact JSON. A store
/// keeps such a text byte for byte, and `ReadEvent::from_text` keeps it unread for that part and
/// writes it back as it came.
pub fn unread_text() -> impl Strategy<Value = (String, Why)> {
    let kind = "later_[a-z0-9_]{0,8}\\.[a-z][a-z0-9_]{0,12}"
        .prop_filter("a kind of this build", |kind| {
            !Data::KINDS.contains(&kind.as_str())
        });
    let change = prop_oneof![
        kind.prop_map(|kind| (Why::Kind, serde_json::Value::from(kind))),
        (1..1000_u32).prop_map(|later| (Why::Version, serde_json::Value::from(later))),
        "later_[a-z0-9_]{0,12}".prop_map(|name| (Why::Data, serde_json::Value::from(name))),
    ];
    (event_of(data()), change).prop_map(|(event, (why, value))| {
        let mut text = serde_json::to_value(&event).expect("an event is written as JSON");
        match why {
            Why::Kind => text["kind"] = value,
            Why::Version => raise_version(&mut text, value.as_u64().expect("a number")),
            _ => {
                let name = value.as_str().expect("a name").to_owned();
                text["data"]
                    .as_object_mut()
                    .expect("the data of every kind is a JSON object")
                    .insert(name, serde_json::Value::from(1));
            }
        }
        (text.to_string(), why)
    })
}

/// Raises the version of the text of an event `later` past the latest version of its kind, to one
/// that this build does not know, so that a reader keeps the text unread for its version
/// ([`Why::Version`]). The raise counts from the latest version and not from the version of the
/// text: a kind that goes on writing an older version ([`Kind::OLDEST`]) writes most of its events
/// in it, as `model_request.completed` writes its first where the uses are reported, and a raise
/// from there reaches a version that this build reads.
pub(crate) fn raise_version(text: &mut Value, later: u64) {
    let kind = text["kind"].as_str().expect("the stored name of a kind");
    let latest = Data::current(kind).expect("a kind of this build");
    text["version"] = (u64::from(latest.get()) + later).into();
}
