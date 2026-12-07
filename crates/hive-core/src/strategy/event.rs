//! Generators of events: the data of every kind, and envelopes that fit a kind or break its rules.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngSeed, TestRunner};

use super::{
    account_ref, actor, agent_role, any_billing_fields, any_placement_fields,
    any_proposed_change_fields, any_proposed_plan_fields, any_raised_item_fields, body_ref,
    checker, count, dial, every, evidence, exit_status, external_id, finding, handle, id, limit,
    money, name, random_bytes, secret_ref, shape, shape_source, timestamp, token_counts,
};
use crate::actor::Actor;
use crate::finding::{ProposalId, ProposedChange};
use crate::needs::NeedsYouOption;
use crate::plan::ProposedPlan;
use crate::task::{ChecklistItemId, TaskId};

use crate::cost::{Billing, Count};
use crate::event::tool::ToolClass;
use crate::event::{
    Data, Depth, Event, EventFields, EventId, EventKey, Keying, Kind, KindName, ReportKey, Source,
    Who, Why, account, agent, analysis, artifact, model_request, needs, permission, placement,
    plan, route, run, schedule, secret, session, task, template, tool, turn,
};
use crate::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, TurnId, WorkspaceId};
use crate::name::HarnessName;
use crate::needs::{NeedsYouId, RaisedItem};
use crate::placement::{Placement, PlacementFields};
use crate::spine::Trigger;
use crate::time::Duration;

/// The data of any `run.started`, which may name a parent and a ticket that its trigger does not
/// fit.
pub fn run_started() -> impl Strategy<Value = run::Started> {
    let who = (
        id(ProjectId::new),
        name(),
        every::<Trigger>(),
        id(PersonId::new),
    );
    let rest = (
        proptest::option::of(id(RunId::new)),
        shape(),
        proptest::option::of(external_id()),
    );
    (who, rest).prop_map(
        |((project, name, trigger, owner), (parent, shape, ticket))| run::Started {
            project,
            name,
            trigger,
            parent,
            shape,
            ticket,
            owner,
        },
    )
}

/// The data of any `run.ended`.
pub fn run_ended() -> impl Strategy<Value = run::Ended> {
    every().prop_map(|outcome| run::Ended { outcome })
}

/// The data of any `agent.started`, which may break the rules of an agent.
pub fn agent_started() -> impl Strategy<Value = agent::Started> {
    let parent = proptest::option::of(id(AgentId::new));
    let step = proptest::option::of(name());
    let role = proptest::option::of(agent_role());
    let brief = proptest::option::of(body_ref());
    (parent, step, name(), role, every(), brief).prop_map(
        |(parent, step, name, role, hosting, brief)| agent::Started {
            parent,
            step,
            name,
            role,
            hosting,
            brief,
        },
    )
}

/// Any placement that keeps its rules.
pub fn placement() -> impl Strategy<Value = Placement> {
    any_placement_fields().prop_filter_map("a rule of the placement", |fields| {
        Placement::new(fields).ok()
    })
}

/// The data of any `session.started`.
pub fn session_started() -> impl Strategy<Value = session::Started> {
    (
        name::<HarnessName>(),
        id(WorkspaceId::new),
        proptest::option::of(external_id()),
    )
        .prop_map(|(harness, workspace, harness_id)| session::Started {
            harness,
            workspace,
            harness_id,
        })
}

/// The data of any `session.launched`, which may break its rules. A later generation names all
/// three of its facts more often than not, so that later generations are made.
pub fn session_launched() -> impl Strategy<Value = session::Launched> {
    let carry = || (every(), body_ref()).prop_map(|(how, body)| session::Carry { how, body });
    prop_oneof![
        Just((None, None, None)),
        (every(), carry(), id(SessionId::new)).prop_map(|(cause, carry, session)| (
            Some(cause),
            Some(carry),
            Some(session)
        )),
        (
            proptest::option::of(every()),
            proptest::option::of(carry()),
            proptest::option::of(id(SessionId::new)),
        ),
    ]
    .prop_map(|(rotation, carry, continues)| session::Launched {
        rotation,
        carry,
        continues,
    })
}

/// The data of any `session.reported`, whose lineage may name an earlier session twice.
pub fn session_reported() -> impl Strategy<Value = session::Reported> {
    let derivation =
        (every(), external_id()).prop_map(|(how, session)| session::Derivation { how, session });
    let dials = (
        proptest::option::of(dial()),
        proptest::option::of(dial()),
        proptest::option::of(account_ref()),
    );
    (
        event_id(),
        dials,
        proptest::option::of(proptest::collection::vec(derivation, 0..3)),
    )
        .prop_map(
            |(about, (model, effort, account), derived_from)| session::Reported {
                about,
                on: session::ReportOn::Started {
                    model,
                    effort,
                    account,
                    derived_from,
                },
            },
        )
}

/// The data of any `placement.decided`, which may break the rules of a placement.
pub fn placement_decided() -> impl Strategy<Value = placement::Decided> {
    let chosen = any_placement_fields().prop_filter_map("a chosen placement", |fields| {
        let PlacementFields::Chosen {
            harness,
            node,
            workspace,
            tier,
            model,
            effort,
            account,
            reason,
        } = fields
        else {
            return None;
        };
        Some(placement::Chosen {
            harness,
            node,
            workspace,
            tier,
            model,
            effort,
            account,
            reason,
        })
    });
    (chosen, every()).prop_map(|(placement, level)| placement::Decided { placement, level })
}

/// A count of tokens in a context, as a harness reports one.
fn context() -> impl Strategy<Value = Option<Count>> {
    proptest::option::of((0..2_000_000_u64).prop_map(count))
}

/// One generator of the data of a kind, boxed, so that a union of fifty stays small on the stack,
/// with the stored name of the kind.
fn kind<K: Kind + Into<Data> + core::fmt::Debug + 'static>(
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
        kind(every().prop_map(|outcome| agent::Finished { outcome })),
        kind(session_started()),
        kind(session_launched()),
        kind(session_reported()),
        kind(every().prop_map(|cause| session::Ended { cause })),
        kind(compacted),
        kind(resumed),
        kind(
            proptest::option::of(external_id()).prop_map(|harness_id| turn::Started { harness_id }),
        ),
        kind(every().prop_map(|cause| turn::Ended { cause })),
        kind(event_id().prop_map(|about| turn::Reported {
            about,
            on: turn::ReportOn::Started {},
        })),
        kind(placement_decided()),
    ]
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
fn duration() -> impl Strategy<Value = Duration> {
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
            (harness_id(), every()).prop_map(|(harness_id, verdict)| permission::Decided {
                harness_id,
                verdict,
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

/// Which visit of a step it is: the first most of the time.
pub fn visit() -> impl Strategy<Value = core::num::NonZeroU32> {
    prop_oneof![3 => Just(1_u32), 1 => 2..9_u32].prop_map(|visit| visit.try_into().unwrap())
}

/// The place of an item of a `foreach` at each level, outside any of them, inside one, or two.
pub fn item() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(0..64_u32, 0..3)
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
    vec![
        kind((timestamp(), every()).prop_map(|(due, outcome)| schedule::Fired { due, outcome })),
        kind(step),
        kind(route_checked()),
    ]
}

/// A billing that keeps its rules.
fn billing() -> impl Strategy<Value = Billing> {
    any_billing_fields().prop_filter_map("a billing breaks a rule", |fields| {
        Billing::new(fields).ok()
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
        proptest::option::of(money()),
    )
        .prop_map(|(asked, effort, first_token, duration, harness_cost)| {
            model_request::ReportOn::Completed {
                asked,
                effort,
                first_token,
                duration,
                harness_cost,
            }
        });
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

/// The generators of the data of the secret family. A catch is one that its door allows.
fn secret_kinds() -> Vec<Generator> {
    let used = (handle(), every()).prop_map(|(handle, delivery)| secret::Used { handle, delivery });
    let caught = (secret_ref(), every(), every())
        .prop_map(|(secret, door, action)| secret::Caught {
            secret,
            door,
            action,
        })
        .prop_filter("the door does not allow the action", |caught| {
            caught.allowed().is_ok()
        });
    let denied = (handle(), every()).prop_map(|(handle, reason)| secret::Denied { handle, reason });
    let exposed = secret_ref().prop_map(|secret| secret::Exposed { secret });
    vec![kind(used), kind(denied), kind(caught), kind(exposed)]
}

/// The generators of the data of the needs-you family. An answer chooses or says something.
fn needs_kinds() -> Vec<Generator> {
    let raised = any_raised_item_fields()
        .prop_filter_map("a raised item breaks a rule", |fields| {
            RaisedItem::new(fields).ok()
        });
    let answered = (
        id(NeedsYouId::new),
        proptest::option::of(0..4_u32),
        proptest::option::of(body_ref()),
    )
        .prop_filter("an answer says nothing", |(_, choice, text)| {
            choice.is_some() || text.is_some()
        })
        .prop_map(|(item, choice, text)| needs::Answered { item, choice, text });
    let expired = id(NeedsYouId::new).prop_map(|item| needs::Expired { item });
    vec![kind(raised), kind(answered), kind(expired)]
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
    let created = (
        (
            id(TaskId::new),
            body_ref(),
            proptest::option::of(body_ref()),
        ),
        (
            proptest::option::of(id(AgentId::new)),
            list(),
            proptest::option::of(external_id()),
        ),
    )
        .prop_map(
            |((id, title, description), (owner, checklist, ticket))| task::Created {
                id,
                title,
                description,
                owner,
                checklist,
                ticket,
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
        proptest::option::of(body_ref()),
    )
        .prop_map(|(task, item, exit, output)| task::CheckFailed {
            task,
            item,
            exit,
            output,
        });
    vec![kind(created), kind(updated), kind(checked), kind(failed)]
}

/// The generators of the data of the plan family. A matched shape names its version where it
/// has one, and a question recommends one of its options.
fn plan_kinds() -> Vec<Generator> {
    let matched = (shape(), shape_source())
        .prop_map(|(shape, source)| plan::Matched { shape, source })
        .prop_filter("a version that does not fit the shape", |matched| {
            !matches!(&matched.source, crate::plan::ShapeSource::Matched { version }
                if version.is_some() == matches!(matched.shape, crate::spine::Shape::OneAgent {}))
        });
    let checked = any_proposed_plan_fields().prop_filter_map("a plan breaks a rule", |fields| {
        ProposedPlan::new(fields).ok()
    });
    let option = (body_ref(), body_ref()).prop_map(|(text, then)| NeedsYouOption { text, then });
    let asked = (
        (1..8_u32, every(), body_ref()),
        proptest::collection::vec(option, 1..4),
        0..4_u32,
    )
        .prop_filter("a recommendation past the options", |(_, options, at)| {
            (*at as usize) < options.len()
        })
        .prop_map(
            |((number, part, question), options, recommended)| plan::QuestionAsked {
                number: number.try_into().unwrap(),
                part,
                question,
                options,
                recommended,
            },
        );
    let answered = (
        1..8_u32,
        proptest::option::of(0..4_u32),
        proptest::option::of(body_ref()),
    )
        .prop_filter("an answer says nothing", |(_, choice, text)| {
            choice.is_some() || text.is_some()
        })
        .prop_map(|(number, choice, text)| plan::QuestionAnswered {
            number: number.try_into().unwrap(),
            choice,
            text,
        });
    let approved = any::<bool>().prop_map(|edited| plan::Approved { edited });
    vec![
        kind(matched),
        kind(checked),
        kind(asked),
        kind(answered),
        kind(approved),
        kind(Just(plan::Rejected {})),
    ]
}

/// The generators of the data of the analysis family. A rejection has no commit.
fn analysis_kinds() -> Vec<Generator> {
    let made = any_proposed_change_fields().prop_filter_map("a proposal breaks a rule", |fields| {
        ProposedChange::new(fields).ok()
    });
    let decided = (
        id(ProposalId::new),
        every(),
        proptest::option::of(external_id()),
    )
        .prop_map(|(proposal, verdict, commit)| analysis::ProposalDecided {
            proposal,
            verdict,
            commit,
        })
        .prop_filter("a rejection with a commit", |decided| {
            decided.verdict != crate::finding::ProposalVerdict::Rejected || decided.commit.is_none()
        });
    vec![kind(finding()), kind(made), kind(decided)]
}

/// The generators of the data of the loop and step ends and of the template. A step's end and an
/// iteration fit their exit, and an end names an answer only for a gate.
fn loop_kinds() -> Vec<Generator> {
    let output = (name(), body_ref()).prop_map(|(name, body)| schedule::Output { name, body });
    let outputs = proptest::collection::vec(output, 0..3).prop_map(|mut outputs| {
        outputs.sort_by(|a, b| a.name.cmp(&b.name));
        outputs.dedup_by(|a, b| a.name == b.name);
        outputs
    });
    let finished = (
        (name(), every(), visit(), item(), every()),
        (
            proptest::option::of(exit_status()),
            proptest::option::of(id(RunId::new)),
            proptest::option::of(id(NeedsYouId::new)),
            outputs,
        ),
    )
        .prop_map(
            |((step, kind, visit, item, outcome), (exit, run, answered, outputs))| {
                schedule::StepFinished {
                    step,
                    kind,
                    visit,
                    item,
                    outcome,
                    exit,
                    run,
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
                && (end.run.is_none() || end.kind == schedule::WorkflowStepKind::Swarm)
                && (end.answered.is_none() || end.kind == schedule::WorkflowStepKind::Gate)
        });
    let iteration = (
        (1..20_u32, every(), proptest::option::of(exit_status())),
        (
            proptest::option::of(body_ref()),
            proptest::option::of(every()),
        ),
    )
        .prop_map(
            |((number, condition, exit), (output, stopped))| schedule::Iteration {
                number: number.try_into().unwrap(),
                condition,
                exit,
                output,
                stopped,
            },
        )
        .prop_filter("an iteration that does not fit its condition", |it| {
            let held = it.condition == schedule::ConditionResult::Held;
            it.exit.is_none_or(|exit| exit.passed() == held) && !(held && it.stopped.is_some())
        });
    let version = (1..40_u32).prop_map(|n| serde_json::from_value(n.to_string().into()).unwrap());
    let point = "[a-z][a-z0-9_]{0,12}\\.[a-z][a-z0-9_]{0,12}"
        .prop_map(|point| template::Point::try_from(point).unwrap());
    let ran = (
        (name(), version, point),
        (every(), proptest::option::of(id(AgentId::new)), duration()),
    )
        .prop_map(
            |((template, version, point), (rung, agent, took))| template::Ran {
                template,
                version,
                point,
                rung,
                agent: if rung == template::Rung::Agent {
                    agent
                } else {
                    None
                },
                took,
            },
        );
    vec![kind(finished), kind(iteration), kind(ran)]
}

/// The generators of the data of a message between agents and of an artifact. An artifact says
/// where it is or holds a body, and names its tasks once each, in order.
fn last_kinds() -> Vec<Generator> {
    let message = (id(AgentId::new), every(), proptest::option::of(body_ref()))
        .prop_map(|(to, message, body)| agent::MessageSent { to, message, body });
    let path = "[a-z0-9_]{1,8}(/[a-z0-9_.-]{0,6}[a-z0-9_]){0,3}"
        .prop_map(|path| artifact::WorkspacePath::try_from(path).unwrap());
    let artifact_kind = prop_oneof![
        external_id().prop_map(|at| artifact::ArtifactKind::Commit { at }),
        external_id().prop_map(|at| artifact::ArtifactKind::PullRequest { at }),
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
    let mut kinds = vec![kind(run_started()), kind(run_ended())];
    kinds.extend(spine_kinds());
    kinds.extend(work_kinds());
    kinds.extend(rest_kinds());
    kinds.extend(request_kinds());
    kinds.push(kind(limit()));
    let profile = (name(), proptest::option::of(account_ref()))
        .prop_map(|(harness, account)| account::ProfileChanged { harness, account });
    kinds.push(kind(profile));
    kinds.extend(secret_kinds());
    kinds.extend(needs_kinds());
    kinds.extend(task_kinds());
    kinds.extend(plan_kinds());
    kinds.extend(analysis_kinds());
    kinds.extend(loop_kinds());
    kinds.extend(last_kinds());
    kinds
}

/// The kinds that only Hive writes, by their stored names, as their doc comments and the pages
/// say: the one place that names them. Such a kind has no key, and its events name the source
/// `hive`. This is no check on a source when an event is made, since a source is an open name.
pub const ONLY_HIVE: [&str; 26] = [
    "session.launched",
    "placement.decided",
    "schedule.fired",
    "workflow.step_started",
    "route.checked",
    "secret.used",
    "secret.denied",
    "secret.caught",
    "secret.exposed",
    "needs_you.answered",
    "needs_you.expired",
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
];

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
    /// Who may write the kind of this data.
    pub fn of(data: &Data) -> Self {
        if ONLY_HIVE.contains(&data.name()) {
            Self::Hive
        } else if data.keying() == Keying::Unkeyed {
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
/// there exactly when the kind admits one, and the id is derived as the kind's keying says: from
/// the key where the data names one, and from the event a report is about. Otherwise each of them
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
        let (least, most) = data.depth();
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
            if let (Some(session), Some(harness_id)) = (event.session, event.data.key()) {
                event.id = EventId::derived(&EventKey {
                    session,
                    kind,
                    harness_id: harness_id.clone(),
                });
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

/// The text of an event that a reader keeps unread, with the part that keeps it unread: an event
/// of any kind that keeps every rule ([`event_of`] over [`data`]), changed in one place. Its kind is
/// renamed to one that this build does not know, in a family `later_...` that no kind of this
/// build has ([`Why::Kind`]); or its version is raised past the one that this build writes
/// ([`Why::Version`]); or its data gains a field `later_...` that the kind does not know
/// ([`Why::Data`]). The text is compact JSON. A store keeps such a text byte for byte, and
/// `ReadEvent::from_text` keeps it unread for that part and writes it back as it came.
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
            Why::Version => {
                let later = value.as_u64().expect("a number");
                text["version"] = (u64::from(event.data.version().get()) + later).into();
            }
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
