//! Generators of tasks, checklists and checks.

use core::num::NonZeroU32;

use proptest::option::of;
use proptest::prelude::*;

use crate::actor::Actor;
use crate::id::{AgentId, PersonId, RunId, WorkspaceId};
use crate::task::{
    Check, CheckFields, Checker, ChecklistItem, ChecklistItemId, Evidence, ExitStatus, TaskFields,
    TaskId,
};

use super::{actor, body_ref, duration, every, external_id, id, name, timestamp};

/// Anyone who may check an item.
pub fn checker() -> impl Strategy<Value = Checker> {
    prop_oneof![
        Just(Checker::Agent {}),
        body_ref().prop_map(|command| Checker::Script { command }),
        name().prop_map(|role| Checker::Verifier { role }),
        Just(Checker::Person {}),
    ]
}

/// Any end of a process, the exit code 0 most of the time.
pub fn exit_status() -> impl Strategy<Value = ExitStatus> {
    prop_oneof![
        3 => Just(ExitStatus::Code { code: 0 }),
        1 => any::<u32>().prop_map(|code| ExitStatus::Code { code }),
        1 => (1..=64_u32).prop_map(|n| ExitStatus::Signal {
            signal: NonZeroU32::new(n).unwrap()
        }),
    ]
}

/// The agent's evidence: a commit or none, and the workspace of the commit's repository only with
/// a commit.
fn agent_evidence() -> impl Strategy<Value = Evidence> {
    (of(external_id()), of(id(WorkspaceId::new))).prop_map(|(commit, workspace)| Evidence::Agent {
        workspace: commit.as_ref().and(workspace),
        commit,
    })
}

/// Any evidence, a script's that passed most of the time. The agent's names a workspace only with
/// its commit.
pub fn evidence() -> impl Strategy<Value = Evidence> {
    prop_oneof![
        agent_evidence(),
        (exit_status(), duration(), of(body_ref()))
            .prop_map(|(exit, took, output)| Evidence::Script { exit, took, output }),
        body_ref().prop_map(|review| Evidence::Verifier { review }),
        Just(Evidence::Person {}),
    ]
}

/// The fields of a check, whose actor may not fit its evidence, and whose agent's evidence may name
/// a workspace without a commit.
pub fn any_check_fields() -> impl Strategy<Value = CheckFields> {
    (
        timestamp(),
        of(actor()),
        evidence(),
        proptest::option::weighted(0.25, id(WorkspaceId::new)),
    )
        .prop_map(|(at, by, evidence, stray)| {
            let evidence = match (evidence, stray) {
                (Evidence::Agent { commit: None, .. }, Some(workspace)) => Evidence::Agent {
                    commit: None,
                    workspace: Some(workspace),
                },
                (evidence, _) => evidence,
            };
            CheckFields { at, by, evidence }
        })
}

/// Any check that keeps its rules: an agent's, a script's that passed, a verifier's or a person's.
pub fn check() -> impl Strategy<Value = Check> {
    let agent = || id(AgentId::new).prop_map(|agent| Some(Actor::Agent { agent }));
    let by_and_evidence = prop_oneof![
        (agent(), agent_evidence()),
        (duration(), of(body_ref())).prop_map(|(took, output)| {
            let exit = ExitStatus::Code { code: 0 };
            (None, Evidence::Script { exit, took, output })
        }),
        (agent(), body_ref()).prop_map(|(by, review)| (by, Evidence::Verifier { review })),
        id(PersonId::new).prop_map(|person| (Some(Actor::Person { person }), Evidence::Person {})),
    ];
    (timestamp(), by_and_evidence)
        .prop_map(|(at, (by, evidence))| Check::new(CheckFields { at, by, evidence }).unwrap())
}

/// Any item of a checklist, whose evidence may not fit who may check it.
fn any_item() -> impl Strategy<Value = ChecklistItem> {
    (id(ChecklistItemId::new), body_ref(), checker(), of(check())).prop_map(
        |(id, text, by, check)| ChecklistItem {
            id,
            text,
            by,
            check,
        },
    )
}

/// The fields of a task, which may list an item twice, and may lack a title whether a harness's
/// list holds the task or not.
pub fn any_task_fields() -> impl Strategy<Value = TaskFields> {
    let items = proptest::collection::vec(any_item(), 0..3).prop_flat_map(|items| {
        // Now and then an item appears twice.
        let twice = items.first().cloned();
        (Just(items), proptest::option::weighted(0.2, Just(twice))).prop_map(
            |(mut items, twice)| {
                items.extend(twice.flatten());
                items
            },
        )
    });
    let head = (
        id(TaskId::new),
        id(RunId::new),
        of(body_ref()),
        of(body_ref()),
    );
    let rest = (
        of(id(AgentId::new)),
        every(),
        of(external_id()),
        of(external_id()),
    );
    (head, rest, items).prop_map(
        |((id, run, title, description), (owner, status, ticket, harness_id), checklist)| {
            TaskFields {
                id,
                run,
                title,
                description,
                owner,
                status,
                checklist,
                ticket,
                harness_id,
            }
        },
    )
}
